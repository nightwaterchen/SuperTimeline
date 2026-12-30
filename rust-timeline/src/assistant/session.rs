use super::*;
use std::fs::File;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct Message {
    id: String,
    role: String,
    text: String,
    #[serde(default)]
    at: Option<String>,
}
#[derive(Serialize, Deserialize, Default)]
struct Session {
    session_id: String,
    source: String,
    external_id: Option<String>,
    #[serde(default)]
    continued_from: Option<String>,
    coverage: String,
    plan_ids: Vec<String>,
    updated_at: String,
    messages: Vec<Message>,
    summary: String,
    model_summary: String,
    summarized_through: usize,
    activity: Vec<Value>,
}

fn clipped(text: &str, n: usize) -> String {
    let mut it = text.chars();
    let mut result: String = it.by_ref().take(n).collect();
    if it.next().is_some() {
        result.push('…')
    }
    result
}

impl Session {
    fn new(source: &str, external_id: Option<String>) -> Self {
        Self {
            session_id: uid(),
            source: source.into(),
            coverage: if external_id.is_some() {
                "partial"
            } else {
                "local"
            }
            .into(),
            external_id,
            ..Self::default()
        }
    }
    fn link(&mut self, plan: &str) {
        if !self.plan_ids.iter().any(|v| v == plan) {
            self.plan_ids.push(plan.into())
        }
    }
    fn push(&mut self, role: &str, text: &str) {
        self.messages.push(Message {
            id: uid(),
            role: role.into(),
            text: text.into(),
            at: Some(now()),
        });
    }
    // Only user wording is a requirement. An assistant's last suggestion stays labelled as such.
    fn digest(&self) -> String {
        let mut lines = vec![];
        if !self.model_summary.is_empty() {
            lines.push(self.model_summary.clone());
        }
        let tail = &self.messages[self.summarized_through..];
        let users: Vec<_> = tail.iter().filter(|m| m.role == "user").collect();
        if let Some(m) = users.first() {
            lines.push(format!("本段诉求 · {}", clipped(m.text.trim(), 280)));
        }
        let mut decisions = Vec::new();
        for m in users.iter().skip(1) {
            for phrase in m.text.split_inclusive(['。', '！', '？', '\n']) {
                if [
                    "确定", "改成", "保留", "取消", "每", "优先", "必须", "不要", "不许", "同意",
                    "不能", "只", "改到", "挪", "决定", "限制", "最多", "至少", "暂缓", "偏好",
                ]
                .iter()
                .any(|k| phrase.contains(k))
                {
                    let v = clipped(phrase.trim(), 140);
                    if !decisions.contains(&v) {
                        decisions.push(v)
                    }
                }
            }
        }
        if !decisions.is_empty() {
            lines.push(format!(
                "限制与调整原话 · {}",
                decisions[decisions.len().saturating_sub(8)..].join(" / ")
            ));
        }
        if users.len() > 1 {
            lines.push(format!(
                "最近请求 · {}",
                clipped(users.last().unwrap().text.trim(), 280)
            ))
        }
        if let Some(m) = tail.iter().rev().find(|m| m.role == "assistant") {
            lines.push(format!("最近答复 · {}", clipped(m.text.trim(), 320)));
        }
        if let Some(a) = self
            .activity
            .iter()
            .rev()
            .find(|a| a.get("action").is_some())
        {
            lines.push(format!(
                "最近操作 · {}，草案 {}",
                match a["action"].as_str() {
                    Some("confirmed") => "已确认",
                    Some("undone") => "已撤销",
                    Some("rejected") => "已拒绝",
                    _ => "待确认",
                },
                a["draft_id"].as_str().unwrap_or_default()
            ));
        }
        lines.join("\n")
    }
    fn save(&mut self, root: &Path) -> R<()> {
        self.updated_at = now();
        self.summary = self.digest();
        save_json(&session_file(root, &self.session_id)?, self)
    }
    fn brief(&self) -> Value {
        json!({"session_id":self.session_id,"source":self.source,"external_id":self.external_id,
            "coverage":self.coverage,"plan_ids":self.plan_ids,"updated_at":self.updated_at,
            "message_count":self.messages.len(),"summary":self.summary,"continued_from":self.continued_from,
            "model_summarized_through":self.summarized_through})
    }
}

fn session_file(root: &Path, id: &str) -> R<PathBuf> {
    Ok(root
        .join("sessions")
        .join(format!("{}.json", valid_id(id)?)))
}
fn load(root: &Path, id: &str) -> R<Session> {
    read_json(&session_file(root, id)?)
}

fn all(root: &Path) -> R<Vec<Session>> {
    let mut out = vec![];
    for e in fs::read_dir(root.join("sessions")).map_err(err)? {
        let path = e.map_err(err)?.path();
        if path.extension().is_some_and(|v| v == "json") {
            out.push(read_json::<Session>(&path)?);
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

fn lock(root: &Path) -> R<File> {
    let f = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(root.join("sessions.lock"))
        .map_err(err)?;
    f.lock().map_err(err)?;
    Ok(f)
}

pub(super) fn record(root: &Path, id: &str, plan: Option<&str>, activity: Value) -> R<()> {
    let _guard = lock(root)?;
    let mut s = load(root, id)?;
    if let Some(plan) = plan {
        s.link(plan)
    }
    s.activity.push(activity);
    s.save(root)
}

pub(super) fn existing(root: &Path, id: &str, external: bool) -> R<()> {
    let s = load(root, id)?;
    if external && s.external_id.is_none() {
        return Err("请先同步本次外部会话".into());
    }
    Ok(())
}

pub(super) fn sync(dir: &Path, root: &Path, args: &Value) -> R<Value> {
    let source = required(args, "source")?;
    let external_id = required(args, "external_id")?;
    let incoming: Vec<Message> = serde_json::from_value(args["messages"].clone()).map_err(err)?;
    let coverage = args["coverage"].as_str().unwrap_or("partial");
    if !matches!(coverage, "partial" | "full" | "delta") {
        return Err("覆盖范围应为 partial、full 或 delta".into());
    }
    let _guard = lock(root)?;
    let mut s = all(root)?
        .into_iter()
        .find(|s| s.source == source && s.external_id.as_deref() == Some(external_id))
        .unwrap_or_else(|| Session::new(source, Some(external_id.into())));
    if let Some(p) = args["plan_id"].as_str() {
        verify_plan(dir, p)?;
        s.link(p);
    }
    let mut seen = std::collections::HashMap::new();
    for m in &s.messages {
        seen.insert(m.id.clone(), m.clone());
    }
    let mut batch = vec![];
    let mut added = 0;
    for m in incoming {
        if m.id.trim().is_empty()
            || m.text.trim().is_empty()
            || !matches!(m.role.as_str(), "user" | "assistant")
        {
            return Err("同步仅接收带稳定编号的用户与助手可见非空原文".into());
        }
        if let Some(old) = seen.get(&m.id) {
            if old.role != m.role || old.text != m.text {
                return Err(format!("消息 {} 与已存原文不同，请用新编号保留修订", m.id));
            }
            if coverage == "full" {
                if batch.iter().any(|x: &Message| x.id == m.id) {
                    return Err("全量会话消息编号重复".into());
                }
                batch.push(old.clone());
            }
        } else {
            added += 1;
            seen.insert(m.id.clone(), m.clone());
            batch.push(m);
        }
    }
    if coverage == "full" {
        if batch.len() != seen.len() || batch.is_empty() {
            return Err("全量补录必须包含此前同步的所有原文".into());
        }
        if !s.messages.iter().zip(&batch).all(|(a, b)| a.id == b.id) {
            s.model_summary.clear();
            s.summarized_through = 0;
        }
        s.messages = batch;
        s.coverage = "full".into();
    } else {
        s.messages.extend(batch);
        if coverage == "partial" && added > 0 {
            s.coverage = "partial".into()
        }
    }
    s.save(root)?;
    let mut result = s.brief();
    result["added"] = json!(added);
    Ok(result)
}

pub(super) fn run(dir: &Path, root: &Path, name: &str, args: &Value) -> R<Value> {
    if name == "session_sync" {
        return sync(dir, root, args);
    }
    if name == "session_list" {
        let plan = args["plan_id"].as_str();
        return Ok(json!(
            all(root)?
                .iter()
                .filter(|s| plan.is_none_or(|p| s.plan_ids.iter().any(|v| v == p)))
                .map(Session::brief)
                .collect::<Vec<_>>()
        ));
    }
    let id = args["session_id"].as_str();
    if name == "chat" {
        let question = required(args, "text")?;
        let mut s = {
            let _guard = lock(root)?;
            let mut s = if let Some(id) = id {
                load(root, id)?
            } else {
                Session::new("超级时间线", None)
            };
            if s.external_id.is_some() {
                // Keep the host transcript intact so that a later full import can still match it.
                let mut continuation = Session::new("超级时间线", None);
                continuation.continued_from = Some(s.session_id);
                continuation.plan_ids = s.plan_ids;
                s = continuation;
            }
            if let Some(p) = args["plan_id"].as_str() {
                verify_plan(dir, p)?;
                s.link(p)
            }
            s.push("user", question);
            s.save(root)?;
            s
        };
        let recent = &s.messages[s.messages.len().saturating_sub(9)..s.messages.len() - 1];
        let origin = s
            .continued_from
            .as_deref()
            .map(|id| load(root, id))
            .transpose()?;
        let prior = origin.as_ref().map(|v| {
            json!({"摘要":v.summary,"同步范围":v.coverage,
             "近期可见原文":&v.messages[v.messages.len().saturating_sub(6)..]})
        });
        let other: Vec<_> = all(root)?
            .into_iter()
            .filter(|v| {
                v.session_id != s.session_id
                    && s.continued_from.as_ref() != Some(&v.session_id)
                    && v.plan_ids.iter().any(|p| s.plan_ids.contains(p))
            })
            .take(3)
            .map(|v| clipped(&v.summary, 1400))
            .collect();
        let context = json!({"本机日期":chrono::Local::now().date_naive(),"关联计划":s.plan_ids,"相关会话摘要":other,
            "接续的外部会话":prior,"本会话背景":s.summary,"近期原文":recent,"本轮用户输入":question});
        let mut drafts = vec![];
        let answer = inference::chat_in(
            Some(root),
            &context.to_string(),
            &model_tools(),
            |tool, params| {
                let result = invoke_tool(dir, root, tool, params, Some(&s.session_id))?;
                if tool == "propose_changes" {
                    drafts.push(result.clone())
                }
                Ok(result)
            },
        );
        let _guard = lock(root)?;
        let last = s.messages.last().unwrap().id.clone();
        s = load(root, &s.session_id)?;
        if s.messages.last().is_none_or(|v| v.id != last) {
            return Err("本会话有新消息，请重新发送".into());
        }
        let answer = match answer {
            Ok(text) => text,
            Err(e) => {
                return Err(format!(
                    "{e}。原文已保留，会话 {}，已生成 {} 份草案",
                    s.session_id,
                    drafts.len()
                ));
            }
        };
        s.push("assistant", &answer);
        s.save(root)?;
        return Ok(
            json!({"session_id":s.session_id,"answer":answer,"drafts":drafts,"summary":s.summary}),
        );
    }
    let id = required(args, "session_id")?;
    let mut s = load(root, id)?;
    match name {
        "session_read" => serde_json::to_value(s).map_err(err),
        "session_resume" => Ok(s.brief()),
        "session_summarize" => {
            if s.messages.is_empty() {
                return Err("没有可供总结的原文".into());
            }
            if s.summarized_through == s.messages.len() {
                return Ok(s.brief());
            }
            let mut summary = s.model_summary.clone();
            for batch in s.messages[s.summarized_through..].chunks(24) {
                summary = inference::summarize_in(
                    Some(root),
                    &json!({"既有摘要":summary,"新增原文":batch}).to_string(),
                )?;
            }
            let _guard = lock(root)?;
            let fresh = load(root, id)?;
            if fresh.updated_at != s.updated_at {
                return Err("原文已更新，请重新总结".into());
            }
            s.model_summary = summary;
            s.summarized_through = s.messages.len();
            s.save(root)?;
            Ok(s.brief())
        }
        _ => Err("未知会话操作".into()),
    }
}

pub(super) fn external_tools() -> Vec<Value> {
    vec![
        json!({"name":"session_sync","description":"用户授权后按原顺序同步外部会话可见原文。首次全量 full、增量 delta，拿不到全量时用 partial。保留同一 source、external_id 和稳定消息 id。不要传隐藏推理或密钥。",
        "inputSchema":{"type":"object","properties":{"source":{"type":"string"},"external_id":{"type":"string"},"coverage":{"type":"string","enum":["full","partial","delta"]},"plan_id":{"type":"string"},"messages":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"role":{"type":"string","enum":["user","assistant"]},"text":{"type":"string"},"at":{"type":"string"}},"required":["id","role","text"],"additionalProperties":false}}},"required":["source","external_id","coverage","messages"],"additionalProperties":false}}),
        json!({"name":"session_resume","description":"通过既有会话编号取回摘要及关联计划，核对同步范围。","inputSchema":{"type":"object","properties":{"session_id":{"type":"string"}},"required":["session_id"],"additionalProperties":false}}),
    ]
}
