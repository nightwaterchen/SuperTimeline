//! Local planning service shared by the one-shot agent CLI and optional MCP adapters.
mod agent;
pub use agent::{AGENT_SKILL, agent_call, agent_prompt};
mod feeds;
mod inference;
mod planning;
mod session;
mod source;
pub use inference::ModelConfig;

/// Shared by both MCP servers, source_update and the desktop connection prompt.
pub const COVER_GUIDE: &str = "配图时先按事项标题、上级和备注核实具体作品、地点或活动，区分同名、版本、季集和场次。优先查官网、商店、出版社、主办方或有拍摄地点的实景原图页。打开原图核对画面。日常、工作或对象和出处不确定时留空，禁用生成图、通用图、站点标志和搜索缩略图。仅对已保存且获准配图的事项，先用 get_plan 核对 task_id，再用 source_update 原样传回事项 title、来源名 source_title、出处页 source_url、原图直链 cover_url 和已下载可解码且不超过 2 MiB 的本地文件 cover_path。核对回执与原题和事项 ID 一致，不改时间，不覆盖无关来源。";

pub fn load_model_config(dir: &Path) -> ModelConfig {
    inference::load_config(Some(&dir.join("assistant")))
}

pub fn save_model_config(dir: &Path, cfg: &ModelConfig) -> Result<(), String> {
    let root = setup(dir)?;
    inference::save_config(&root, cfg)
}

use crate::{
    model::{Plan, Snapshot},
    storage::{DirectoryRepository, Preferences, Workspace},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

type R<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> String {
    chrono::Local::now().to_rfc3339()
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}
fn valid_id(id: &str) -> R<Uuid> {
    Uuid::parse_str(id).map_err(|_| "无效的会话或草案编号".into())
}
fn required<'a>(a: &'a Value, key: &str) -> R<&'a str> {
    a[key]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("请提供 {key}"))
}
fn save_json(path: &Path, data: &impl Serialize) -> R<()> {
    crate::storage::save_sidecar(path, &serde_json::to_vec_pretty(data).map_err(err)?).map_err(err)
}
fn read_json<T: DeserializeOwned>(path: &Path) -> R<T> {
    serde_json::from_slice(
        &fs::read(path).map_err(|e| format!("读取 {} 失败，{e}", path.display()))?,
    )
    .map_err(err)
}

fn setup(dir: &Path) -> R<PathBuf> {
    if !dir.is_absolute() {
        return Err("请使用绝对数据目录".into());
    }
    let root = dir.join("assistant");
    for name in ["sessions", "drafts"] {
        fs::create_dir_all(root.join(name)).map_err(err)?
    }
    Ok(root)
}
fn current(dir: &Path) -> R<Workspace> {
    match fs::read(dir.join("workspace.json")) {
        Ok(bytes) => Workspace::decode(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Workspace::default()),
        Err(e) => Err(err(e)),
    }
}
fn verify_plan(dir: &Path, id: &str) -> R<()> {
    if !current(dir)?.snapshot.timelines.iter().any(|v| v.id == id) {
        return Err("未找到关联计划".into());
    }
    Ok(())
}
fn fingerprint(snapshot: &Snapshot, prefs: &Preferences) -> R<String> {
    Ok(
        Sha256::digest(serde_json::to_vec(&(snapshot, prefs)).map_err(err)?)
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect(),
    )
}

#[derive(Deserialize, Serialize)]
struct Draft {
    draft_id: String,
    session_id: Option<String>,
    created_at: String,
    base: String,
    before: Option<Plan>,
    after: Plan,
    preview: Value,
    status: String,
}
impl Draft {
    fn brief(&self) -> Value {
        json!({"draft_id":self.draft_id,"status":self.status,"session_id":self.session_id,
        "created_at":self.created_at,"preview":self.preview})
    }
    fn path(root: &Path, id: &str) -> R<PathBuf> {
        Ok(root.join("drafts").join(format!("{}.json", valid_id(id)?)))
    }
    fn save(&self, root: &Path) -> R<()> {
        save_json(&Self::path(root, &self.draft_id)?, self)
    }
    fn apply(&self, snapshot: &Snapshot, prefs: &Preferences, undo: bool) -> R<Snapshot> {
        let mut result = snapshot.clone();
        let pos = result.timelines.iter().position(|p| p.id == self.after.id);
        if undo {
            let i = pos.ok_or("原计划已不存在，无法撤销")?;
            if serde_json::to_value(&result.timelines[i]).map_err(err)?
                != serde_json::to_value(&self.after).map_err(err)?
            {
                return Err("计划已被修改，无法覆盖后续编辑".into());
            }
            if let Some(old) = &self.before {
                result.timelines[i] = old.clone()
            } else {
                result.timelines.remove(i);
            }
        } else {
            if self.base != fingerprint(snapshot, prefs)? {
                return Err("预览后日程或设置已经改变，请重新生成草案".into());
            }
            if let Some(i) = pos {
                result.timelines[i] = self.after.clone()
            } else {
                result.timelines.push(self.after.clone())
            }
        }
        Snapshot::decode(&serde_json::to_string(&result).map_err(err)?)
    }
}

fn decide(dir: &Path, root: &Path, name: &str, id: &str, session_id: Option<&str>) -> R<Value> {
    let guard = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(root.join("drafts.lock"))
        .map_err(err)?;
    guard.lock().map_err(err)?;
    let mut draft: Draft = read_json(&Draft::path(root, id)?)?;
    if session_id.is_some() && draft.session_id.as_deref() != session_id {
        return Err("该草案不属于指定会话，请核对原草案".into());
    }
    let undo = name == "undo";
    if draft.status != if undo { "confirmed" } else { "pending" } {
        return Err("此草案状态已变化，无法重复操作".into());
    }
    if name == "reject" {
        draft.status = "rejected".into();
    } else {
        let repo = DirectoryRepository::open(dir.to_owned())?;
        let mut workspace = repo.load()?.unwrap_or_default();
        workspace.snapshot = draft.apply(&workspace.snapshot, &workspace.preferences, undo)?;
        repo.save(&workspace)?;
        draft.status = if undo { "undone" } else { "confirmed" }.into();
    }
    draft.save(root)?;
    if let Some(s) = &draft.session_id {
        session::record(
            root,
            s,
            Some(&draft.after.id),
            json!({"at":now(),"action":draft.status,"draft_id":id}),
        )?;
    }
    Ok(draft.brief())
}

fn model_tools() -> Vec<Value> {
    planning::tools()
}
pub fn mcp_tools() -> Vec<Value> {
    let mut tools = model_tools();
    for tool in &mut tools {
        if tool["name"] == "propose_changes" {
            let s = &mut tool["inputSchema"];
            s["properties"]["session_id"] = json!({"type":"string","description":"先使用 session_sync 保存获授权的可见原文，传返回的编号。"});
            if let Some(v) = s["required"].as_array_mut() {
                v.push(json!("session_id"))
            } else {
                s["required"] = json!(["session_id"])
            }
        }
    }
    tools.extend(session::external_tools());
    tools.push(source::tool());
    tools
}

/// Full MCP toolset exposed to connected Harness hosts via `super-timeline.exe mcp`.
/// RSS / hot-search subscription and filtering stay in the Harness. The app only
/// accepts the resulting source update and renders it on an existing timeline item.
pub fn mcp_all_tools() -> Vec<Value> {
    let mut tools = mcp_tools();
    tools.extend([
        json!({
            "name": "draft_list",
            "description": "列出本地待确认或已处理的规划草案，可按 session_id 过滤。",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "session_id": {"type": "string"}
                }
            }
        }),
        json!({
            "name": "confirm",
            "description": "在征得用户确认后，将指定待确认草案写入本地时间线工作区。",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["draft_id"],
                "properties": {
                    "draft_id": {"type": "string"}
                }
            }
        }),
        json!({
            "name": "reject",
            "description": "拒绝并作废指定待确认草案。",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["draft_id"],
                "properties": {
                    "draft_id": {"type": "string"}
                }
            }
        }),
        json!({
            "name": "undo",
            "description": "撤销指定已确认草案对工作区的更改。",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["draft_id"],
                "properties": {
                    "draft_id": {"type": "string"}
                }
            }
        }),
    ]);
    tools
}

pub fn mcp_call(dir: &Path, name: &str, args: Value) -> R<Value> {
    if name == "source_update" {
        return source::apply(dir, &args);
    }
    if name.starts_with("feed_") || matches!(name, "draft_list" | "confirm" | "reject" | "undo") {
        return local(dir, name, args);
    }
    external(dir, name, args)
}
fn invoke_tool(dir: &Path, root: &Path, name: &str, args: &Value, sid: Option<&str>) -> R<Value> {
    if !model_tools().iter().any(|t| t["name"] == name) {
        return Err("模型没有此操作权限".into());
    }
    if name.starts_with("feed_") {
        return feeds::call(dir, name, args);
    }
    let w = current(dir)?;
    if name != "propose_changes" {
        let value = planning::query(&w.snapshot, &w.preferences, name, args)?;
        if let Some(id) = sid {
            session::record(
                root,
                id,
                value["plan_id"].as_str().or(args["plan_id"].as_str()),
                json!({"at":now(),"tool":name,"plan_id":args["plan_id"]}),
            )?;
        }
        return Ok(value);
    }
    if let Some(id) = sid {
        session::existing(root, id, false)?
    }
    let (next, preview) = planning::propose(&w.snapshot, &w.preferences, args)?;
    let plan_id = required(&preview, "plan_id")?;
    let after = next
        .timelines
        .into_iter()
        .find(|p| p.id == plan_id)
        .ok_or("草案未找到变更计划")?;
    let draft = Draft {
        draft_id: uid(),
        session_id: sid.map(str::to_owned),
        created_at: now(),
        base: fingerprint(&w.snapshot, &w.preferences)?,
        before: w
            .snapshot
            .timelines
            .iter()
            .find(|p| p.id == plan_id)
            .cloned(),
        after,
        preview,
        status: "pending".into(),
    };
    draft.save(root)?;
    if let Some(id) = sid {
        session::record(
            root,
            id,
            Some(&draft.after.id),
            json!({"at":now(),"tool":name,"action":"pending","draft_id":draft.draft_id}),
        )?;
    }
    Ok(draft.brief())
}

/// External callers get the narrower tool set. In particular, no commit, subscription or inference.
pub fn external(dir: &Path, name: &str, mut args: Value) -> R<Value> {
    let root = setup(dir)?;
    if !mcp_tools().iter().any(|t| t["name"] == name) {
        return Err("MCP 未开放此操作".into());
    }
    if name == "source_update" {
        return source::apply(dir, &args);
    }
    if name == "session_sync" || name == "session_resume" {
        return session::run(dir, &root, name, &args);
    }
    let id = if name == "propose_changes" {
        let id = required(&args, "session_id")?.to_owned();
        session::existing(&root, &id, true)?;
        args.as_object_mut().unwrap().remove("session_id");
        Some(id)
    } else {
        None
    };
    invoke_tool(dir, &root, name, &args, id.as_deref())
}

fn draft_list(root: &Path, args: &Value) -> R<Value> {
    let mut out = vec![];
    let drafts = root.join("drafts");
    if drafts.try_exists().map_err(err)? {
        for e in fs::read_dir(drafts).map_err(err)? {
            let path = e.map_err(err)?.path();
            if path.extension().is_some_and(|v| v == "json") {
                let draft: Draft = read_json(&path)?;
                if args["session_id"]
                    .as_str()
                    .is_none_or(|id| draft.session_id.as_deref() == Some(id))
                {
                    out.push(draft.brief())
                }
            }
        }
        out.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str()));
    }
    Ok(Value::Array(out))
}

pub fn local(dir: &Path, name: &str, mut args: Value) -> R<Value> {
    let root = setup(dir)?;
    match name {
        "tools" => Ok(json!({"tools":mcp_tools(),"legacy_subscriptions":feeds::commands()})),
        "chat" | "session_read" | "session_resume" | "session_summarize" | "session_list"
        | "session_sync" => session::run(dir, &root, name, &args),
        "confirm" | "reject" | "undo" => {
            decide(dir, &root, name, required(&args, "draft_id")?, None)
        }
        "source_update" => source::apply(dir, &args),
        "draft_list" => draft_list(&root, &args),
        n if n.starts_with("feed_") => feeds::call(dir, n, &args),
        _ => {
            let sid = args.as_object_mut().and_then(|o| o.remove("session_id"));
            invoke_tool(
                dir,
                &root,
                name,
                &args,
                sid.as_ref().and_then(Value::as_str),
            )
        }
    }
}
#[cfg(test)]
mod tests;
