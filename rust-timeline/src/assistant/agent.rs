use super::*;

pub const AGENT_SKILL: &str = include_str!("../../skills/super-timeline/SKILL.md");

/// Quote literal Windows paths for PowerShell, including apostrophes and dollar signs.
pub fn agent_prompt(exe: &Path, workspace: Option<&Path>) -> String {
    let Some(dir) = workspace else {
        return "临时预览没有可连接的工作区。请在正式工作区或独立演示中复制提示词。".into();
    };
    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "''"));
    let backend = quote(&exe.with_file_name("timeline-assistant.exe"));
    let data = quote(dir);
    format!(
        "请用本机「超级时间线」的 Skill 帮我管理以下工作区。先在 PowerShell 7 运行这几行，读取并遵守随程序提供的规则。\n\
         $exe = {backend}\n\
         $timeline = @('--data-dir', {data}, 'agent')\n\
         & $exe @timeline skill\n\
         保留这两个变量，用 & $exe @timeline tools 核对工作区。若路径不符或命令失败，请停下并告诉我原因，不要换工作区。\n\
         只用上述命令行入口，不启用 MCP，不直接改文件。同步对话原文和更新来源都要先征得我授权。改计划先展示草案，等我明确确认这份草案后再写入。不要自动处理旧草案。\n\
         请按我给出的具体任务操作。如果我只发了这段提示词，核对后只需告诉我已就绪，问我想安排什么。"
    )
}

fn needs_confirmation(name: &str) -> bool {
    matches!(
        name,
        "confirm" | "reject" | "undo" | "source_update" | "session_sync"
    )
}

fn tools() -> Vec<Value> {
    let mut tools = mcp_all_tools();
    for tool in &mut tools {
        let name = tool["name"].as_str().unwrap_or_default();
        let decision = matches!(name, "confirm" | "reject" | "undo");
        let sync = name == "session_sync";
        if needs_confirmation(name) {
            let schema = &mut tool["inputSchema"];
            if decision {
                schema["properties"]["session_id"] =
                    json!({"type":"string","description":"草案所属的外部会话编号"});
                schema["required"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("session_id"));
            } else if sync {
                schema["properties"]["messages"]["minItems"] = json!(1);
            }
            schema["properties"]["user_confirmed"] = json!({"type":"boolean","const":true,"description":"仅在用户明确授权本次具体操作后传 true"});
            schema["required"]
                .as_array_mut()
                .unwrap()
                .push(json!("user_confirmed"));
        }
    }
    tools
}

/// This is a restricted, one-shot entry point. Never fall back to the local
/// console (which also offers direct writes, model calls and subscriptions).
pub fn agent_call(dir: &Path, name: &str, mut args: Value) -> R<Value> {
    if !dir.is_absolute() {
        return Err("请使用绝对数据目录".into());
    }
    let params = args.as_object_mut().ok_or("命令参数应为 JSON 对象")?;
    if name == "tools" {
        return Ok(json!({"workspace":dir, "version":env!("CARGO_PKG_VERSION"), "tools":tools()}));
    }
    let root = dir.join("assistant");
    if needs_confirmation(name) && params.remove("user_confirmed") != Some(Value::Bool(true)) {
        return Err("请先取得用户对本次具体操作的明确确认".into());
    }
    match name {
        "get_plan" => planning::query_plan(&current(dir)?.snapshot, &args, true),
        "get_progress" | "find_free_slots" => invoke_tool(dir, &root, name, &args, None),
        "draft_list" => draft_list(&root, &args),
        "session_resume" => session::run(dir, &root, name, &args),
        "session_sync" => {
            if args["messages"].as_array().is_none_or(Vec::is_empty) {
                return Err("请提供已获授权的可见会话原文".into());
            }
            required(&args, "coverage")?;
            external(dir, name, args)
        }
        "propose_changes" => external(dir, name, args),
        "confirm" | "reject" | "undo" => {
            let sid = required(&args, "session_id")?;
            let id = required(&args, "draft_id")?;
            session::existing(&root, sid, true)?;
            decide(dir, &root, name, id, Some(sid))
        }
        "source_update" => source::apply(dir, &args),
        _ => Err(format!(
            "智能体入口不支持「{name}」，可用 agent tools 查看命令"
        )),
    }
}
