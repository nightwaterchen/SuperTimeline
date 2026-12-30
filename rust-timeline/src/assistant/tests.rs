use super::*;

struct Sample(PathBuf);
impl Sample {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("timeline-test-{}", uid())))
    }
    fn call(&self, n: &str, a: Value) -> Value {
        local(&self.0, n, a).unwrap()
    }
}
impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn sync_args() -> Value {
    json!({"source":"测试对话","external_id":"weekly-01","coverage":"partial",
    "messages":[{"id":"2","role":"assistant","text":"周六合适吗？"},{"id":"3","role":"user","text":"每周一部，只排周六。"}]})
}

#[test]
fn agent_prompt_uses_the_selected_workspace_and_escapes_literal_paths() {
    let exe = Path::new("test's $bin/super-timeline.exe");
    let data = Path::new("演示 $dir's");
    let prompt = agent_prompt(exe, Some(data));
    assert!(prompt.contains("test''s $bin"));
    assert!(prompt.contains("timeline-assistant.exe'"));
    assert!(prompt.contains("@('--data-dir', '演示 $dir''s', 'agent')"));
    assert!(prompt.contains("& $exe @timeline skill"));
    assert!(!agent_prompt(exe, None).contains("$exe"));
}

#[test]
fn agent_queries_and_denied_commands_do_not_create_a_workspace() {
    let dir = Sample::new();
    for name in ["tools", "get_plan", "draft_list"] {
        agent_call(&dir.0, name, json!({})).unwrap();
    }
    for name in [
        "chat",
        "mcp",
        "feed_refresh",
        "session_read",
        "confirm",
        "source_update",
        "session_sync",
    ] {
        assert!(agent_call(&dir.0, name, sync_args()).is_err());
    }
    assert!(!dir.0.exists());
}

#[test]
fn mcp_source_surface_leaves_subscription_to_harness() {
    let names: Vec<_> = mcp_all_tools()
        .into_iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect();
    assert!(names.iter().any(|name| name == "source_update"));
    assert!(!names.iter().any(|name| name == "feed_subscribe"));
    assert!(!names.iter().any(|name| name == "feed_refresh"));
}

#[test]
fn external_backfill_is_ordered_verbatim_and_idempotent() {
    let dir = Sample::new();
    let synced = external(&dir.0, "session_sync", sync_args()).unwrap();
    assert_eq!(synced["coverage"], "partial");
    let mut full = sync_args();
    full["coverage"] = json!("full");
    full["messages"].as_array_mut().unwrap().insert(
        0,
        json!({"id":"1","role":"user","text":"  我的片单\n先排四周 "}),
    );
    let result = external(&dir.0, "session_sync", full.clone()).unwrap();
    assert_eq!(result["session_id"], synced["session_id"]);
    assert_eq!(result["added"], 1);
    assert_eq!(
        external(&dir.0, "session_sync", full.clone()).unwrap()["added"],
        0
    );
    let key = json!({"session_id":result["session_id"]});
    let brief = external(&dir.0, "session_resume", key.clone()).unwrap();
    assert_eq!(brief["coverage"], "full");
    assert!(brief["summary"].as_str().unwrap().contains("只排周六"));
    full["messages"][0]["text"] = json!("意外覆盖");
    assert!(external(&dir.0, "session_sync", full).is_err());
    let s = dir.call("session_read", key);
    assert_eq!(s["messages"][0]["text"], "  我的片单\n先排四周 ");
    assert_eq!(s["messages"].as_array().unwrap().len(), 3);
    for tool in ["confirm", "undo", "feed_subscribe", "session_read", "chat"] {
        assert!(external(&dir.0, tool, json!({})).is_err());
    }
}

#[test]
fn eight_weeks_survive_reopen_stale_preview_and_undo() {
    let dir = Sample::new();
    let sid = dir.call("session_sync", sync_args())["session_id"].clone();
    let mut operations = vec![];
    for i in 0..8 {
        let d = chrono::NaiveDate::from_ymd_opt(2027, 1, 2).unwrap() + chrono::Duration::weeks(i);
        operations.push(json!({"op":"add_session","title":format!("第{}周",i+1),"start":format!("{d}T19:00"),"end":format!("{d}T21:00")}));
    }
    let input = json!({"new_plan":{"name":"每周观影","max_sessions_per_week":1},"session_id":sid,"operations":operations});
    let proposal = external(&dir.0, "propose_changes", input.clone()).unwrap();
    let stale = external(&dir.0, "propose_changes", input).unwrap();
    assert!(!dir.0.join("workspace.json").exists());
    let did = json!({"draft_id":proposal["draft_id"]});
    dir.call("confirm", did.clone());
    assert!(local(&dir.0, "confirm", did.clone()).is_err());
    let error = local(&dir.0, "confirm", json!({"draft_id":stale["draft_id"]})).unwrap_err();
    assert!(error.contains("预览后"));
    let plan = json!({"plan_id":proposal["preview"]["plan_id"]});
    assert_eq!(dir.call("session_list", plan.clone())[0]["session_id"], sid);
    let before = dir.call("get_progress", plan.clone());
    assert_eq!(before["counts"]["unrecorded"], 8);
    let task = &before["sessions"][2]["task_id"];
    let mut change = json!({"plan_id":plan["plan_id"],"session_id":sid,"operations":[{"op":"reschedule","task_id":task,"start":"2027-01-24T19:00","end":"2027-01-24T21:00"}]});
    assert!(external(&dir.0, "propose_changes", change.clone()).is_err());
    change["operations"][0]["start"] = json!("2027-02-27T19:00");
    change["operations"][0]["end"] = json!("2027-02-27T21:00");
    let d = external(&dir.0, "propose_changes", change).unwrap();
    let key = json!({"draft_id":d["draft_id"]});
    dir.call("confirm", key.clone());
    assert_eq!(
        dir.call("get_progress", plan.clone())["counts"]["rescheduled"],
        1
    );
    assert!(local(&dir.0, "undo", did.clone()).is_err());
    dir.call("undo", key);
    assert_eq!(dir.call("get_progress", plan), before);
    dir.call("undo", did);
    assert_eq!(dir.call("get_plan", json!({}))["plans"], json!([]));
}

#[test]
fn locked_workspace_keeps_the_proposal_pending_for_retry() {
    let dir = Sample::new();
    let proposal = dir.call("propose_changes", json!({"new_plan":{"name":"观影"}}));
    let key = json!({"draft_id":proposal["draft_id"]});
    let repo = DirectoryRepository::open(dir.0.clone()).unwrap();
    assert!(local(&dir.0, "confirm", key.clone()).is_err());
    assert!(repo.load().unwrap().is_none());
    assert_eq!(dir.call("draft_list", json!({}))[0]["status"], "pending");
    drop(repo);
    assert_eq!(dir.call("confirm", key)["status"], "confirmed");
    assert_eq!(current(&dir.0).unwrap().snapshot.timelines[0].title, "观影");
}
