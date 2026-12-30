use super::*;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("super-timeline-feeds-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const URL: &str = "https://example.com/feed";
const FIRST_DATE: &str = "Sat, 12 Dec 2026 00:00:00 +0800";
const SECOND_DATE: &str = "Tue, 22 Dec 2026 00:00:00 +0800";

#[test]
fn subscription_addresses_reject_invalid_ports_and_preserve_valid_ports() {
    assert_eq!(http_url("http://example.org:abc/x"), None);
    assert_eq!(http_url("https://example.org:99999/x"), None);
    assert_eq!(http_url("https://example.org:0/x"), None);
    assert_eq!(
        http_url("http://[::1]:8080/x").as_deref(),
        Some("http://[::1]:8080/x")
    );
}

fn subscription(dir: &Path, topics: Value) -> String {
    call(
        dir,
        "feed_subscribe",
        &json!({"url": URL, "topics": topics}),
    )
    .unwrap()["subscription_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn rss(date: &str, title: &str) -> FetchedFeed {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" ?>
        <rss version="2.0"><channel><title>本地示例</title><link>https://example.com/</link><description>描述</description>
        <item><guid>episode-1</guid><title>{title}</title><link>https://example.com/one</link><pubDate>{date}</pubDate><category>动漫</category></item>
        <item><title>流言一则</title><link>https://example.com/rumor</link><category>动漫</category></item>
        <item><title>播客录音</title><link>https://example.com/podcast</link><category>音频</category></item>
        <item><title>零标识</title><description>没有链接或 ID</description></item>
        </channel></rss>"#
    );
    parse_feed(URL, xml.as_bytes()).unwrap()
}

fn cache(dir: &Path, id: &str, feed: FetchedFeed) -> (usize, usize) {
    let _lock = lock_store(dir).unwrap();
    let mut store = load(dir).unwrap();
    store.subscriptions.get_mut(id).unwrap().title = feed.title;
    let changes = merge(
        store.items.entry(id.into()).or_default(),
        feed.entries,
        Utc::now(),
    );
    save_json(&dir.join(STORE_FILE), &store).unwrap();
    changes
}

#[test]
fn repeat_refresh_updates_in_place_and_offline_search_applies_topics() {
    let dir = TestDir::new();
    let id = subscription(&dir.0, json!({"include":[" 动漫 "], "exclude":["流言"]}));
    assert_eq!(cache(&dir.0, &id, rss(FIRST_DATE, "动画首播")), (3, 0));
    assert_eq!(cache(&dir.0, &id, rss(FIRST_DATE, "动画首播")), (0, 0));
    assert_eq!(cache(&dir.0, &id, rss(SECOND_DATE, "动画延期")), (0, 1));
    let result = call(
        &dir.0,
        "feed_search",
        &json!({"query":"动画", "subscription_id":id}),
    )
    .unwrap();
    assert_eq!(result["total"], 1);
    let first = &result["items"][0];
    assert_eq!(first["external_id"], "episode-1");
    assert_eq!(first["published_at"], "2026-12-21T16:00:00Z");
    assert_eq!(first["revision"], 2);
    assert_eq!(call(&dir.0, "feed_search", &json!({})).unwrap()["total"], 1);

    let second = call(
        &dir.0,
        "feed_subscribe",
        &json!({"url":"https://EXAMPLE.COM:443/feed#ref"}),
    )
    .unwrap();
    assert_eq!(second["subscription_id"], id);
    assert_eq!(second["subscription"]["topics"]["include"][0], "动漫");
    let other = call(
        &dir.0,
        "feed_subscribe",
        &json!({"url":"https://example.com/other"}),
    )
    .unwrap();
    let other_id = other["subscription_id"].as_str().unwrap();
    assert_ne!(id, other_id);
    assert_eq!(cache(&dir.0, other_id, rss(FIRST_DATE, "动画首播")), (3, 0));
    assert_eq!(
        call(&dir.0, "feed_search", &json!({"query":"动画"})).unwrap()["total"],
        2
    );

    call(&dir.0, "feed_unsubscribe", &json!({"subscription_id": id})).unwrap();
    assert_eq!(
        call(&dir.0, "feed_refresh", &json!({"subscription_id": id})).unwrap()["status"],
        "cancelled"
    );
    let cached = call(&dir.0, "feed_search", &json!({"subscription_id": id})).unwrap();
    assert_eq!(cached["items"][0]["subscription_active"], false);
    assert_eq!(cached["items"][0]["revision"], 2);
}

#[test]
fn missing_external_id_uses_the_link_even_after_a_title_update() {
    let doc = |title| {
        format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <title>Sample</title><id>a-feed</id><entry><title>{title}</title><link href="/one" />
        <updated>2026-12-12T12:00:00+08:00</updated></entry></feed>"#
        )
    };
    let first = parse_feed(URL, doc("先发").as_bytes()).unwrap();
    let second = parse_feed(URL, doc("更正").as_bytes()).unwrap();
    let mut items = BTreeMap::new();
    assert_eq!(merge(&mut items, first.entries, Utc::now()), (1, 0));
    assert_eq!(merge(&mut items, second.entries, Utc::now()), (0, 1));
    let item = &items["link:https://example.com/one"];
    assert_eq!(item.entry.title.as_deref(), Some("更正"));
    assert_eq!(
        item.entry.updated_at.unwrap().to_rfc3339(),
        "2026-12-12T04:00:00+00:00"
    );
}

#[test]
fn release_delay_flags_associated_tasks_without_writing_the_workspace() {
    let dir = TestDir::new();
    let workspace = json!({"snapshot":{"version":6,"timelines":[{"id":"plan","title":"片单","color":"coral","tasks":[
        {"id":"one","title":"周末第一场","grain":"day","start":"2026-12-19","end":"2026-12-19"},
        {"id":"two","title":"周末第二场","grain":"day","start":"2026-12-19","end":"2026-12-19"},
        {"id":"three","title":"已经完成","completed":true,"grain":"day","start":"2026-12-19","end":"2026-12-19"}
    ]}]},"preferences":{}});
    let path = dir.0.join("workspace.json");
    save_json(&path, &workspace).unwrap();
    let original = fs::read(&path).unwrap();
    let id = subscription(&dir.0, json!({}));
    cache(&dir.0, &id, rss(FIRST_DATE, "动画首播"));
    for (task, availability) in [("one", true), ("two", false), ("three", true)] {
        call(&dir.0, "feed_link_item", &json!({
            "subscription_id":id, "external_id":"episode-1", "task_id":task, "publication_is_availability":availability
        })).unwrap();
    }
    assert_eq!(
        call(&dir.0, "feed_impacts", &json!({})).unwrap()["total"],
        0
    );
    cache(&dir.0, &id, rss(SECOND_DATE, "动画延期"));
    let impacts = call(&dir.0, "feed_impacts", &json!({})).unwrap();
    assert_eq!(impacts["total"], 2);
    assert_eq!(impacts["impacts"][0]["link"]["task_id"], "one");
    assert_eq!(impacts["impacts"][0]["reason"], "availability_after_plan");
    assert_eq!(impacts["impacts"][1]["reason"], "source_updated");
    assert_eq!(impacts["impacts"][1]["earliest_available_at"], Value::Null);
    call(
        &dir.0,
        "feed_acknowledge",
        &json!({"subscription_id":id,"external_id":"episode-1","task_id":"two","revision":1}),
    )
    .unwrap();
    assert_eq!(
        call(&dir.0, "feed_impacts", &json!({"task_id":"two"})).unwrap()["total"],
        1
    );
    call(
        &dir.0,
        "feed_acknowledge",
        &json!({"subscription_id":id,"external_id":"episode-1","task_id":"two","revision":2}),
    )
    .unwrap();
    assert_eq!(
        call(&dir.0, "feed_impacts", &json!({})).unwrap()["total"],
        1
    );
    let linked = fs::read(&path).unwrap();
    assert_ne!(linked, original);
    let linked: Value = serde_json::from_slice(&linked).unwrap();
    assert_eq!(
        linked["snapshot"]["timelines"][0]["tasks"][0]["cover"]["kind"],
        "feed"
    );

    let mut moved = workspace;
    moved["snapshot"]["timelines"][0]["tasks"][0]["start"] = json!("2026-12-26");
    moved["snapshot"]["timelines"][0]["tasks"][0]["end"] = json!("2026-12-26");
    save_json(&path, &moved).unwrap();
    let first = call(&dir.0, "feed_impacts", &json!({"task_id":"one"})).unwrap();
    assert_eq!(first["impacts"][0]["reason"], "source_updated");
    call(
        &dir.0,
        "feed_unlink_item",
        &json!({"subscription_id":id,"external_id":"episode-1","task_id":"one"}),
    )
    .unwrap();
    assert_eq!(
        call(&dir.0, "feed_impacts", &json!({})).unwrap()["total"],
        0
    );
}

#[test]
fn due_uses_last_attempt_and_never_refreshes_cancelled_subscriptions() {
    let dir = TestDir::new();
    let id = subscription(&dir.0, json!({}));
    let mut store = load(&dir.0).unwrap();
    let source = store.subscriptions.get_mut(&id).unwrap();
    let now = Utc::now();
    assert!(source.due(now));
    source.last_attempt_at = Some(now);
    source.last_error = Some("断网".into());
    assert!(!source.due(now + chrono::Duration::minutes(59)));
    assert!(source.due(now + chrono::Duration::minutes(60)));
    source.active = false;
    assert!(!source.due(now + chrono::Duration::minutes(61)));
}
