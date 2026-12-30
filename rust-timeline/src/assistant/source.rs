use crate::{model, storage::DirectoryRepository};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_COVER_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceUpdate {
    task_id: String,
    title: String,
    source_title: Option<String>,
    source_url: String,
    cover_url: Option<String>,
    cover_path: Option<String>,
    kind: Option<String>,
    published_at: Option<String>,
}

pub fn tool() -> Value {
    json!({
        "name": "source_update",
        "description": format!("为已有事项写入来源和封面，会替换标题和来源。订阅消息由 Harness 自行筛选，软件只保存结果。{}", super::COVER_GUIDE),
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "required": ["task_id", "title", "source_url"],
            "properties": {
                "task_id": {"type": "string", "description": "已保存的日程事项 ID"},
                "title": {"type": "string", "description": "仅配图时必须照抄原事项标题。更新订阅消息时才传入新标题"},
                "source_title": {"type": "string", "description": "官网、出版社、摄影者或媒体名称"},
                "source_url": {"type": "string", "description": "可核对图片的出处页或消息原文地址"},
                "cover_url": {"type": "string", "description": "Harness 取得的封面地址，仅作来源记录"},
                "cover_path": {"type": "string", "description": "Harness 已下载到本机的封面文件。提供后软件只复制本地文件，不联网下载"},
                "kind": {"type": "string", "description": "来源类别，例如 rss、hot-search 或 media"},
                "published_at": {"type": "string", "description": "来源发布时间，按 Harness 能取得的原始字符串保存"}
            }
        }
    })
}

pub fn apply(dir: &Path, args: &Value) -> Result<Value, String> {
    let args: SourceUpdate = serde_json::from_value(args.clone())
        .map_err(|error| format!("信息源写回参数无效：{error}"))?;
    let task_id = args.task_id.trim();
    let title = args.title.trim();
    let source_url = args.source_url.trim();
    if task_id.is_empty() || title.is_empty() {
        return Err("task_id 和 title 不能为空".into());
    }
    if !valid_http_url(source_url) {
        return Err("source_url 必须是 HTTP 或 HTTPS 地址".into());
    }
    if let Some(url) = args.cover_url.as_deref()
        && !url.trim().is_empty()
        && !valid_http_url(url.trim())
    {
        return Err("cover_url 必须是 HTTP 或 HTTPS 地址".into());
    }

    let repo = DirectoryRepository::open(dir.to_owned())?;
    let mut workspace = repo.load()?.ok_or("请先保存时间线事项")?;
    let task = workspace
        .snapshot
        .timelines
        .iter_mut()
        .find_map(|plan| model::find_mut(&mut plan.tasks, task_id))
        .ok_or("时间线事项不存在")?;
    let previous_title = task.title.clone();
    task.title = title.to_owned();

    let source_title = args
        .source_title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(source_url)
        .to_owned();
    let kind = args
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("source")
        .to_owned();
    let mut cover = json!({
        "title": title,
        "kind": kind,
        "sourceTitle": source_title,
        "sourceUrl": source_url,
    });
    if let Some(url) = args
        .cover_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        cover["url"] = Value::String(url.to_owned());
    }
    if let Some(path) = args
        .cover_path
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let stored = copy_cover(dir, Path::new(path))?;
        cover["path"] = Value::String(stored.display().to_string());
    }
    task.extra.insert("cover".into(), cover.clone());
    task.extra.insert(
        "source".into(),
        json!({
            "title": title,
            "sourceTitle": source_title,
            "sourceUrl": source_url,
            "kind": kind,
            "publishedAt": args.published_at,
            "managedBy": "harness",
        }),
    );
    repo.save(&workspace)?;
    Ok(json!({
        "updated": true,
        "managed_by": "harness",
        "task_id": task_id,
        "previous_title": previous_title,
        "title": title,
        "source_title": source_title,
        "source_url": source_url,
        "cover": cover,
    }))
}

fn valid_http_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && !value.contains(char::is_whitespace)
}

fn copy_cover(dir: &Path, input: &Path) -> Result<PathBuf, String> {
    if !input.is_absolute() {
        return Err("cover_path 必须是本机绝对路径".into());
    }
    let metadata =
        fs::metadata(input).map_err(|error| format!("无法读取 Harness 封面：{error}"))?;
    if !metadata.is_file() {
        return Err("cover_path 不是文件".into());
    }
    if metadata.len() > MAX_COVER_BYTES {
        return Err("Harness 封面超过 2 MiB".into());
    }
    let bytes = fs::read(input).map_err(|error| format!("无法读取 Harness 封面：{error}"))?;
    let hash = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let extension = input
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|value| matches!(value.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .unwrap_or_else(|| "jpg".into());
    let relative = PathBuf::from("feeds")
        .join("covers")
        .join(format!("harness-{hash}.{extension}"));
    let target = dir.join(&relative);
    if !target.is_file() {
        fs::create_dir_all(target.parent().unwrap_or(dir))
            .map_err(|error| format!("无法创建封面目录：{error}"))?;
        fs::write(&target, bytes).map_err(|error| format!("无法保存 Harness 封面：{error}"))?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::{
        model::{Grain, Range, Snapshot, Task},
        storage::{DirectoryRepository, Workspace},
    };
    use chrono::NaiveDate;
    use serde_json::json;
    use std::{
        collections::BTreeMap,
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn harness_source_update_writes_title_cover_and_source() {
        let dir = std::env::temp_dir().join(format!(
            "super-timeline-source-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let task = Task {
            id: "task-1".into(),
            title: "旧标题".into(),
            range: Range {
                grain: Grain::Time,
                start: Some(NaiveDate::from_ymd_opt(2026, 9, 24).unwrap()),
                end: Some(NaiveDate::from_ymd_opt(2026, 9, 24).unwrap()),
                start_time: Some("13:00".into()),
                end_time: Some("14:00".into()),
                ..Range::default()
            },
            completed: false,
            color: None,
            notes: String::new(),
            children: Vec::new(),
            extra: BTreeMap::new(),
        };
        let mut snapshot = Snapshot::default();
        snapshot.timelines.push(crate::model::Plan {
            id: "plan-1".into(),
            title: "测试".into(),
            color: "sky".into(),
            position: 0,
            category: "self".into(),
            tasks: vec![task],
            extra: BTreeMap::new(),
        });
        DirectoryRepository::open(dir.clone())
            .unwrap()
            .save(&Workspace {
                snapshot,
                ..Workspace::default()
            })
            .unwrap();
        let result = apply(
            &dir,
            &json!({
                "task_id":"task-1", "title":"真实消息", "source_title":"BBC World",
                "source_url":"https://feeds.bbci.co.uk/news/world/rss.xml/item",
                "cover_url":"https://example.com/cover.jpg", "kind":"rss"
            }),
        )
        .unwrap();
        assert_eq!(result["managed_by"], "harness");
        let loaded = DirectoryRepository::open(dir.clone())
            .unwrap()
            .load()
            .unwrap()
            .unwrap();
        let task = &loaded.snapshot.timelines[0].tasks[0];
        assert_eq!(task.title, "真实消息");
        assert_eq!(task.extra["cover"]["sourceTitle"], "BBC World");
        assert_eq!(task.extra["source"]["managedBy"], "harness");
        let _ = fs::remove_dir_all(dir);
    }
}
