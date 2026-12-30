use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};
use super_timeline_rust::assistant::{
    AGENT_SKILL, COVER_GUIDE, agent_call, agent_prompt, external, local, mcp_tools,
};

struct Adapter(PathBuf);
impl ServerHandler for Adapter {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
        .with_server_info(Implementation::new("super-timeline",env!("CARGO_PKG_VERSION")))
        .with_instructions(format!("访问用户授权的超级时间线。经用户授权后以 session_sync 按原顺序同步可见的用户及助手原文，含后续答复。无法取得全量时标明 partial，禁止虚构原话。沿用同一会话编号。propose_changes 只能提案，用户在本地确认后才会写入。{COVER_GUIDE}"))
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = serde_json::from_value(Value::Array(mcp_tools()))
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(ListToolsResult::with_all_items(tools))
    }
    async fn call_tool(
        &self,
        params: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let dir = self.0.clone();
        let result = tokio::task::spawn_blocking(move || {
            external(
                &dir,
                &params.name,
                Value::Object(params.arguments.unwrap_or_default()),
            )
        })
        .await
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(match result {
            Ok(v) => CallToolResult::structured(if v.is_object() { v } else { json!({"items":v}) }),
            Err(e) => CallToolResult::structured_error(json!({"error":e})),
        }
        .into())
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1).peekable();
    let dir = if args.peek().is_some_and(|v| v == "--data-dir") {
        args.next();
        PathBuf::from(args.next().ok_or("缺少目录")?)
    } else {
        super_timeline_rust::platform::default_data_dir()?
    };
    if !dir.is_absolute() {
        return Err("必须使用绝对路径".into());
    }
    let cmd = args.next().unwrap_or_else(|| "interactive".into());
    if cmd == "mcp" {
        return tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(async {
                let service = Adapter(dir)
                    .serve(rmcp::transport::stdio())
                    .await
                    .map_err(|e| e.to_string())?;
                service.waiting().await.map_err(|e| e.to_string())?;
                Ok(())
            });
    }
    if cmd == "interactive" {
        let mut sid = args.next();
        println!(
            "超级时间线 · 输入问题开始对话。/列表  /继续 会话编号  /新建  /摘要  /草案  /确认 编号  /拒绝 编号  /撤销 编号  /退出"
        );
        let mut lines = io::stdin().lock().lines();
        loop {
            print!("> ");
            io::stdout().flush().map_err(|e| e.to_string())?;
            let Some(Ok(line)) = lines.next() else { break };
            let (op, tail) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            let (name, params) = match op {
                "" => continue,
                "/退出" => break,
                "/新建" => {
                    sid = None;
                    continue;
                }
                "/列表" => ("session_list", json!({})),
                "/继续" => ("session_resume", json!({"session_id":tail.trim()})),
                "/摘要" => ("session_summarize", json!({"session_id":sid})),
                "/草案" => ("draft_list", json!({"session_id":sid})),
                "/确认" | "/拒绝" | "/撤销" => (
                    match op {
                        "/确认" => "confirm",
                        "/拒绝" => "reject",
                        _ => "undo",
                    },
                    json!({"draft_id":tail.trim()}),
                ),
                v if v.starts_with('/') => {
                    eprintln!("未知命令");
                    continue;
                }
                _ => ("chat", json!({"session_id":sid,"text":line})),
            };
            match local(&dir, name, params) {
                Ok(value) => {
                    if matches!(name, "chat" | "session_resume") {
                        sid = value["session_id"].as_str().map(str::to_owned)
                    }
                    if name == "chat" {
                        println!("{}", value["answer"].as_str().unwrap_or_default());
                        if value["drafts"].as_array().is_some_and(|v| !v.is_empty()) {
                            println!("{:#}", value["drafts"])
                        }
                    } else {
                        println!("{value:#}")
                    }
                }
                Err(e) => eprintln!("{e}"),
            }
        }
        return Ok(());
    }
    if matches!(cmd.as_str(), "--help" | "help") {
        println!(
            "timeline-assistant [--data-dir 绝对路径] agent [prompt | skill | tools | 命令 [JSON 参数或 - 从标准输入读取]]\n智能体用 agent prompt 复制提示词，agent skill 查看规则，agent tools 查看可用操作。\n本机交互模式用 interactive，兼容 MCP 服务需显式指定 mcp。原有本机命令和 tools 仍可使用。"
        );
        return Ok(());
    }
    let agent = cmd == "agent";
    let cmd = if agent {
        let name = args.next().unwrap_or_else(|| "tools".into());
        match name.as_str() {
            "skill" => {
                print!("{AGENT_SKILL}");
                return Ok(());
            }
            "prompt" => {
                println!(
                    "{}",
                    agent_prompt(&env::current_exe().map_err(|e| e.to_string())?, Some(&dir))
                );
                return Ok(());
            }
            _ => name,
        }
    } else {
        cmd
    };
    let mut raw = args.next().unwrap_or_else(|| "{}".into());
    if agent && args.next().is_some() {
        return Err("参数过多，请将 JSON 通过标准输入传给命令末尾的 -".into());
    }
    if raw == "-" {
        raw.clear();
        io::stdin()
            .read_to_string(&mut raw)
            .map_err(|e| e.to_string())?;
    }
    let dispatch = if agent { agent_call } else { local };
    let value = dispatch(
        &dir,
        &cmd,
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?,
    )?;
    println!("{value:#}");
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
