use super::compat::{integer, normalize_snapshot, read_json, repair};
use super::{DirectoryRepository, MigrationRecord, MigrationRepair, Preferences, Workspace};
use super::{install_new_file, write_and_replace};
use crate::domain::rest_day::{RegionMode, RestDaySettings, RestDayYearData};
use serde::Serialize;
use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SNAPSHOT_KEY: &str = "super_timeline.snapshot.v1";
const DARK_MODE_KEY: &str = "super_timeline.dark_mode.v1";
const BACKGROUND_KEY: &str = "super_timeline.background.v2";
const LIGHT_BACKGROUND_KEY: &str = "super_timeline.light_background.v1";
const DARK_BACKGROUND_KEY: &str = "super_timeline.dark_background.v1";
const REST_SETTINGS_KEY: &str = "super_timeline.rest_day.settings.v2";
const LEGACY_REST_SETTINGS_KEY: &str = "super_timeline.rest_day.settings.v1";
const REST_CACHE_KEY: &str = "super_timeline.rest_day.cache.v1";
const LEGACY_PREFERENCE_KEYS: [&str; 8] = [
    SNAPSHOT_KEY,
    DARK_MODE_KEY,
    BACKGROUND_KEY,
    LIGHT_BACKGROUND_KEY,
    DARK_BACKGROUND_KEY,
    REST_SETTINGS_KEY,
    LEGACY_REST_SETTINGS_KEY,
    REST_CACHE_KEY,
];

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationCounts {
    pub schedules: usize,
    pub plans: usize,
    pub tasks: usize,
    pub fixed_items: usize,
    pub imports: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPreview {
    pub source: PathBuf,
    pub target: PathBuf,
    pub source_version: Option<u32>,
    pub counts: MigrationCounts,
    pub repairs: Vec<MigrationRepair>,
    pub preferences_found: bool,
    #[serde(skip)]
    bytes: Vec<u8>,
    #[serde(skip)]
    workspace: Workspace,
}

impl MigrationPreview {
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }
}

impl DirectoryRepository {
    pub fn preview_migration(&self, source: &Path) -> Result<MigrationPreview, String> {
        let source = source
            .canonicalize()
            .map_err(|error| format!("无法找到迁移来源 {}：{error}", source.display()))?;
        let bytes = read_source(&source)?;
        let mut repairs = Vec::new();
        let raw = read_json(&bytes)
            .map_err(|error| format!("无法解析迁移来源 {}：{error}", source.display()))?;
        let (snapshot_json, preferences, preferences_found) = split_source(raw, &mut repairs)?;
        let counts = count_items(&snapshot_json);
        let (snapshot, source_version) = normalize_snapshot(snapshot_json, &mut repairs)?;
        Ok(MigrationPreview {
            source,
            target: self.path().to_owned(),
            source_version,
            counts,
            repairs,
            preferences_found,
            bytes,
            workspace: Workspace {
                snapshot,
                preferences,
                ..Workspace::default()
            },
        })
    }

    pub fn commit_migration(&self, preview: MigrationPreview) -> Result<Workspace, String> {
        let _write = self.write_gate.lock().map_err(|_| "数据仓库写入线程异常")?;
        if preview.target != self.path() {
            return Err("迁移目标已变更，请重新预览".into());
        }
        if let Some(existing) = self.load()? {
            if existing.migration.as_ref().is_some_and(|migration| {
                migration.source == preview.source
                    && fs::read(&migration.backup).is_ok_and(|bytes| bytes == preview.bytes)
            }) {
                return Ok(existing);
            }
            return Err(format!(
                "迁移目标 {} 已有数据，请另选一个新目录",
                self.path().display()
            ));
        }
        if read_source(&preview.source)? != preview.bytes {
            return Err("迁移源文件在预览后发生变化，请重新预览".into());
        }
        let backup = save_original(self.path().parent().unwrap(), &preview.bytes)?;
        let mut workspace = preview.workspace;
        workspace.migration = Some(MigrationRecord {
            source: preview.source,
            backup,
        });
        self.save_locked(&workspace, install_new_file)?;
        self.load()?
            .ok_or_else(|| format!("保存后未找到 {}，请核对迁移备份", self.path().display()))
    }
}

fn read_source(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("无法读取迁移来源 {}：{error}", path.display()))
}

fn save_original(root: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let mut suffix = 0_u64;
    loop {
        let path = if suffix == 0 {
            root.join("legacy-original.json")
        } else {
            root.join(format!("legacy-original-{suffix}.json"))
        };
        match fs::symlink_metadata(&path) {
            Ok(info)
                if info.is_file() && fs::read(&path).is_ok_and(|existing| existing == bytes) =>
            {
                return Ok(path);
            }
            Ok(_) => suffix += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                write_and_replace(&path, bytes, install_new_file)
                    .map_err(|error| format!("无法保存迁移原文备份 {}：{error}", path.display()))?;
                return Ok(path);
            }
            Err(error) => return Err(format!("无法检查原文备份 {}：{error}", path.display())),
        }
    }
}

fn split_source(
    raw: Value,
    repairs: &mut Vec<MigrationRepair>,
) -> Result<(Value, Preferences, bool), String> {
    let source = raw.as_object().ok_or("迁移文件应包含 JSON 对象")?;
    let Some(wrapped) = preference(source, SNAPSHOT_KEY) else {
        return Ok((raw, Preferences::default(), false));
    };
    let snapshot = wrapped
        .as_str()
        .ok_or("SharedPreferences 快照字段应为 JSON 文本")?;
    let snapshot = read_json(snapshot.as_bytes())
        .map_err(|error| format!("无法解析 SharedPreferences 快照：{error}"))?;
    if source.contains_key(SNAPSHOT_KEY)
        && source
            .get("flutter.super_timeline.snapshot.v1")
            .is_some_and(|legacy| legacy != wrapped)
    {
        repair(
            repairs,
            SNAPSHOT_KEY,
            "采用当前 Async 快照，旧前缀快照保留在原文备份",
        );
    }
    let preferences = read_preferences(source, repairs);
    let found = LEGACY_PREFERENCE_KEYS[1..]
        .iter()
        .any(|key| preference(source, key).is_some());
    Ok((snapshot, preferences, found))
}

fn preference<'a>(source: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    source
        .get(key)
        .or_else(|| source.get(&format!("flutter.{key}")))
}

fn read_preferences(
    source: &Map<String, Value>,
    repairs: &mut Vec<MigrationRepair>,
) -> Preferences {
    let unknown: Map<String, Value> = source
        .iter()
        .filter_map(|(key, value)| {
            let normalized = key.strip_prefix("flutter.").unwrap_or(key);
            if LEGACY_PREFERENCE_KEYS.contains(&normalized) {
                return None;
            }
            Some((key.clone(), value.clone()))
        })
        .collect();
    let mut result = Preferences::default();
    if !unknown.is_empty() {
        // Keep old application preference keys distinct from typed Rust keys.
        result
            .extra
            .insert("legacyPreferences".into(), Value::Object(unknown));
    }
    if let Some(dark) = preference(source, DARK_MODE_KEY) {
        if let Some(dark) = dark.as_bool() {
            result.dark = dark;
        } else {
            repair(repairs, DARK_MODE_KEY, "明暗模式字段无效，使用默认明亮模式");
        }
    }
    if let Some(index) = preference(source, BACKGROUND_KEY).and_then(integer) {
        result.background_index = index.clamp(0, 9) as u8;
        if index != i64::from(result.background_index) {
            repair(repairs, BACKGROUND_KEY, "背景索引修正到 0–9 范围");
        }
    } else {
        let light = preference(source, LIGHT_BACKGROUND_KEY);
        let dark = preference(source, DARK_BACKGROUND_KEY);
        if light.is_some() || dark.is_some() {
            result.background_index = merged_background_index(light, dark);
            repair(repairs, BACKGROUND_KEY, "合并旧版的亮色和暗色背景索引");
        }
    }
    read_rest_preferences(source, &mut result, repairs);
    result
}

fn merged_background_index(light: Option<&Value>, dark: Option<&Value>) -> u8 {
    const DARK_BACKGROUND_MAP: [u8; 8] = [1, 2, 3, 4, 8, 6, 7, 5];
    if let Some(index) = light
        .and_then(integer)
        .filter(|index| (0..=8).contains(index))
    {
        return (index + 1) as u8;
    }
    dark.and_then(integer)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| DARK_BACKGROUND_MAP.get(index).copied())
        .unwrap_or(1)
}

fn read_rest_preferences(
    source: &Map<String, Value>,
    result: &mut Preferences,
    repairs: &mut Vec<MigrationRepair>,
) {
    let current = json_preference(source, REST_SETTINGS_KEY, repairs).and_then(|raw| {
        match serde_json::from_value::<RestDaySettings>(raw) {
            Ok(mut settings) => {
                if settings.region_mode == RegionMode::Auto {
                    settings.manual_region_code = None;
                }
                let schema = RestDaySettings::default().schema_version;
                if settings.schema_version != schema {
                    settings.schema_version = schema;
                    repair(
                        repairs,
                        REST_SETTINGS_KEY,
                        format!("休息日设置写为当前 schema {schema}"),
                    );
                }
                Some(settings)
            }
            Err(error) => {
                repair(
                    repairs,
                    REST_SETTINGS_KEY,
                    format!("无法解释当前休息日设置：{error}"),
                );
                None
            }
        }
    });
    if let Some(settings) = current {
        result.rest_day_settings = settings;
    } else if let Some(raw) = json_preference(source, LEGACY_REST_SETTINGS_KEY, repairs) {
        match RestDaySettings::from_legacy_json(raw) {
            Ok(settings) => {
                result.rest_day_settings = settings;
                repair(
                    repairs,
                    LEGACY_REST_SETTINGS_KEY,
                    "旧休息日设置转换为每周休息与单日调整",
                );
            }
            Err(error) => repair(
                repairs,
                LEGACY_REST_SETTINGS_KEY,
                format!("无法解释旧休息日设置：{error}"),
            ),
        }
    }

    if let Some(raw) = json_preference(source, REST_CACHE_KEY, repairs) {
        let entries = raw
            .as_object()
            .expect("JSON preference helper checks the shape");
        for (old_key, value) in entries {
            let path = format!("{REST_CACHE_KEY}.{old_key}");
            match serde_json::from_value::<RestDayYearData>(value.clone()) {
                Ok(data) if data.year != 0 => {
                    let key = format!("{}:{}", data.region_code, data.year);
                    if result.holiday_cache.insert(key.clone(), data).is_some() {
                        repair(
                            repairs,
                            &path,
                            format!("覆盖同地区和年份的缓存 {key}，原记录保留在备份"),
                        );
                    }
                }
                Ok(_) => repair(repairs, &path, "节假日缓存年份无效，保留在原文备份"),
                Err(error) => repair(repairs, &path, format!("无法解释节假日缓存：{error}")),
            }
        }
    }
}

fn json_preference(
    source: &Map<String, Value>,
    key: &str,
    repairs: &mut Vec<MigrationRepair>,
) -> Option<Value> {
    let raw = preference(source, key)?;
    let result = raw
        .as_str()
        .filter(|value| !value.is_empty())
        .map(|text| read_json(text.as_bytes()));
    match result {
        Some(Ok(value)) if value.is_object() => Some(value),
        Some(Err(error)) => {
            repair(repairs, key, format!("偏好 JSON 无效：{error}"));
            None
        }
        _ => {
            repair(repairs, key, "偏好应包含 JSON 对象");
            None
        }
    }
}

fn count_items(value: &Value) -> MigrationCounts {
    fn length(value: &Value, key: &str) -> usize {
        value.get(key).and_then(Value::as_array).map_or(0, Vec::len)
    }
    fn task_count(value: &Value, key: &str) -> usize {
        let Some(tasks) = value.get(key).and_then(Value::as_array) else {
            return 0;
        };
        tasks.len()
            + tasks
                .iter()
                .map(|task| task_count(task, "children"))
                .sum::<usize>()
    }
    let tasks = value
        .get("timelines")
        .and_then(Value::as_array)
        .map_or(0, |plans| {
            plans.iter().map(|plan| task_count(plan, "tasks")).sum()
        });
    MigrationCounts {
        schedules: length(value, "schedules"),
        plans: length(value, "timelines"),
        tasks,
        fixed_items: length(value, "fixedItems"),
        imports: length(value, "timelineImports"),
    }
}
