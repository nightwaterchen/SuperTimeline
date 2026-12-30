use super::*;
use chrono::{Local, NaiveDateTime};
use egui::{RichText, Stroke, TextEdit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use super_timeline_rust::assistant;

const SESSION_META: &str = "assistantSession";
const MCP_SERVER_KEY: &str = "super-timeline";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct TaskSessionMeta {
    original: Option<model::Range>,
    locked: bool,
    completion: Option<TaskCompletionMeta>,
    skipped_at: Option<String>,
    skip_reason: Option<String>,
    history: Vec<Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct TaskCompletionMeta {
    recorded_at: String,
    actual_start: Option<NaiveDateTime>,
    actual_end: Option<NaiveDateTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReviewStatus {
    Unrecorded,
    Completed,
    Skipped,
}

pub(super) struct TaskReviewForm {
    pub open: bool,
    pub status: ReviewStatus,
    pub actual_start: String,
    pub actual_end: String,
    pub skip_reason: String,
    pub links: Vec<Value>,
    pub impacts: Vec<Value>,
    pub notice: String,
}

impl TaskReviewForm {
    pub fn from_task(task: &Task, dir: Option<&Path>) -> Self {
        let meta: TaskSessionMeta = task
            .extra
            .get(SESSION_META)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let status = if task.completed || meta.completion.is_some() {
            ReviewStatus::Completed
        } else if meta.skipped_at.is_some() {
            ReviewStatus::Skipped
        } else {
            ReviewStatus::Unrecorded
        };
        let (actual_start, actual_end) = meta
            .completion
            .as_ref()
            .map(|c| {
                (
                    c.actual_start
                        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default(),
                    c.actual_end
                        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let skip_reason = meta.skip_reason.unwrap_or_default();
        let mut links = Vec::new();
        let mut impacts = Vec::new();
        if let Some(root) = dir
            && !task.id.is_empty()
        {
            if let Ok(v) = assistant::local(root, "feed_links", json!({"task_id": task.id}))
                && let Some(arr) = v["links"].as_array()
            {
                links = arr.clone();
            }
            if let Ok(v) = assistant::local(root, "feed_impacts", json!({"task_id": task.id}))
                && let Some(arr) = v["impacts"].as_array()
            {
                impacts = arr.clone();
            }
        }
        let open = status != ReviewStatus::Unrecorded || !links.is_empty() || !impacts.is_empty();
        Self {
            open,
            status,
            actual_start,
            actual_end,
            skip_reason,
            links,
            impacts,
            notice: String::new(),
        }
    }

    pub fn sync_completed_checkbox(&mut self, completed: bool) {
        if completed && self.status != ReviewStatus::Completed {
            self.status = ReviewStatus::Completed;
        } else if !completed && self.status == ReviewStatus::Completed {
            self.status = ReviewStatus::Unrecorded;
        }
    }

    pub fn show_impact_banner(&self, ui: &mut Ui, t: Theme) {
        let warn_fg = if t.dark {
            style::rgb(0xff9687)
        } else {
            style::rgb(0xaa3125)
        };
        for imp in &self.impacts {
            let reason = imp["reason"].as_str().unwrap_or_default();
            let ext = imp["external_title"]
                .as_str()
                .or_else(|| imp["source_title"].as_str())
                .unwrap_or("关联订阅条目");
            let msg = if reason == "availability_after_plan" {
                let earliest = imp["earliest_available_at"].as_str().unwrap_or("延后");
                format!(
                    "⚠ 首播/发行延期冲突：「{ext}」最早可用时间 {earliest} 晚于当前计划，建议改期。"
                )
            } else {
                format!("提示：关联来源「{ext}」内容已更新，请核对。")
            };
            egui::Frame::new()
                .fill(t.panel)
                .corner_radius(6)
                .inner_margin(8)
                .stroke(Stroke::new(1.0_f32, warn_fg))
                .show(ui, |ui| {
                    ui.colored_label(warn_fg, msg);
                });
            ui.add_space(4.0);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, task: &mut Task, dir: Option<&Path>, t: Theme) -> bool {
        let mut feeds_changed = false;
        let toggle_label = if self.open {
            "收起结果和来源 ↑"
        } else {
            "记录结果和来源 ↓"
        };
        if widgets::pill_chip(ui, t, toggle_label, self.open, None, t.cats[0]).clicked() {
            self.open = !self.open;
        }
        if !self.open {
            return false;
        }
        ui.add_space(6.0);
        widgets::section_card(ui, t, "", None, |ui| {
            ui.label(RichText::new("结果").size(12.0).color(t.muted));
            ui.add_space(3.0);
            if widgets::segmented_bar(
                ui,
                t,
                &mut self.status,
                &[
                    (ReviewStatus::Unrecorded, "未记录"),
                    (ReviewStatus::Completed, "已完成"),
                    (ReviewStatus::Skipped, "跳过了"),
                ],
                true,
                "task-review-status",
            ) {
                task.completed = self.status == ReviewStatus::Completed;
            }
            ui.add_space(6.0);
            match self.status {
                ReviewStatus::Unrecorded => {
                    ui.small("还没记录。做完了选「已完成」，决定不做选「跳过了」。");
                }
                ReviewStatus::Completed => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("实际开始").size(12.0).color(t.muted));
                        ui.add(
                            TextEdit::singleline(&mut self.actual_start)
                                .margin(egui::Margin::symmetric(8, 5))
                                .desired_width(136.0)
                                .hint_text("2026-09-24 14:00"),
                        );
                        ui.label(RichText::new("实际结束").size(12.0).color(t.muted));
                        ui.add(
                            TextEdit::singleline(&mut self.actual_end)
                                .margin(egui::Margin::symmetric(8, 5))
                                .desired_width(136.0)
                                .hint_text("2026-09-24 14:00"),
                        );
                    });
                    if let (Ok(st), Ok(en)) =
                        (parse_dt(&self.actual_start), parse_dt(&self.actual_end))
                        && let (Some(s), Some(e)) = (st, en)
                        && e > s
                    {
                        let mins = (e - s).num_minutes();
                        ui.small(format!(
                            "实际耗时：{} 小时 {:02} 分（共 {} 分钟）",
                            mins / 60,
                            mins % 60,
                            mins
                        ));
                    } else {
                        ui.small("填上实际开始和结束，会算出用了多久；不填也可以。");
                    }
                }
                ReviewStatus::Skipped => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("跳过原因").size(12.0).color(t.muted));
                        ui.add(
                            TextEdit::singleline(&mut self.skip_reason)
                                .margin(egui::Margin::symmetric(8, 5))
                                .desired_width(f32::INFINITY)
                                .hint_text("例如：首播顺延 / 临时出差"),
                        );
                    });
                }
            }
            if !self.links.is_empty() {
                widgets::card_divider(ui, t);
                ui.label(RichText::new("关联的来源").size(13.0).color(t.ink));
                ui.add_space(4.0);
                let mut action_cmd: Option<(&str, Value)> = None;
                for link in &self.links {
                    let sub_id = link["subscription_id"].as_str().unwrap_or_default();
                    let ext_id = link["external_id"].as_str().unwrap_or_default();
                    let title = link["external_title"]
                        .as_str()
                        .or_else(|| link["source_title"].as_str())
                        .unwrap_or(ext_id);
                    let ack_rev = link["acknowledged_revision"].as_u64().unwrap_or(1);
                    let cur_rev = link["current_revision"].as_u64().unwrap_or(ack_rev);
                    let avail = link["publication_is_availability"]
                        .as_bool()
                        .unwrap_or(false);
                    ui.horizontal_wrapped(|ui| {
                        ui.small(format!(
                            "• {title}（v{cur_rev}{}）",
                            if avail { " · 依赖发行时间" } else { "" }
                        ));
                        if cur_rev > ack_rev
                            && widgets::action_button(
                                ui,
                                t,
                                "标记已阅",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                        {
                            action_cmd = Some((
                                "feed_acknowledge",
                                json!({
                                    "subscription_id": sub_id,
                                    "external_id": ext_id,
                                    "task_id": task.id,
                                    "revision": cur_rev,
                                }),
                            ));
                        }
                        if widgets::action_button(
                            ui,
                            t,
                            "解除关联",
                            widgets::ButtonTone::Ghost,
                            true,
                        )
                        .clicked()
                        {
                            action_cmd = Some((
                                "feed_unlink_item",
                                json!({
                                    "subscription_id": sub_id,
                                    "external_id": ext_id,
                                    "task_id": task.id,
                                }),
                            ));
                        }
                    });
                }
                if let (Some(root), Some((cmd, args))) = (dir, action_cmd) {
                    match assistant::local(root, cmd, args) {
                        Ok(value) => {
                            if cmd == "feed_link_item"
                                && let Some(cover) = value.get("cover").cloned()
                            {
                                task.extra.insert("cover".into(), cover);
                            }
                            feeds_changed = true;
                            self.links =
                                assistant::local(root, "feed_links", json!({"task_id": task.id}))
                                    .ok()
                                    .and_then(|v| v["links"].as_array().cloned())
                                    .unwrap_or_default();
                            self.impacts =
                                assistant::local(root, "feed_impacts", json!({"task_id": task.id}))
                                    .ok()
                                    .and_then(|v| v["impacts"].as_array().cloned())
                                    .unwrap_or_default();
                        }
                        Err(e) => self.notice = e,
                    }
                }
            }
            if !self.notice.is_empty() {
                ui.small(&self.notice);
            }
            if let Some(cover) = task.extra.get("cover") {
                let title = cover["title"].as_str().unwrap_or(&task.title);
                let source = cover["sourceTitle"].as_str().unwrap_or("应用生成");
                widgets::card_divider(ui, t);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("封面").size(13.0).color(t.ink));
                    ui.small(format!("{title} · {source}"));
                });
            }
        });
        feeds_changed
    }

    pub fn apply_to_task(&self, task: &mut Task) -> Result<(), String> {
        let start = parse_dt(&self.actual_start)?;
        let end = parse_dt(&self.actual_end)?;
        if end.is_some() && !start.zip(end).is_some_and(|(s, e)| s < e) {
            return Err("实际结束时间需要晚于实际开始时间（且须同时填写实际开始时间）".into());
        }
        let mut meta: TaskSessionMeta = task
            .extra
            .get(SESSION_META)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let recorded = Local::now().to_rfc3339();
        match self.status {
            ReviewStatus::Unrecorded => {
                task.completed = false;
                meta.completion = None;
                meta.skipped_at = None;
                meta.skip_reason = None;
                if meta.original.is_none() && !meta.locked && meta.history.is_empty() {
                    task.extra.remove(SESSION_META);
                    return Ok(());
                }
            }
            ReviewStatus::Completed => {
                task.completed = true;
                let prev_recorded = meta
                    .completion
                    .as_ref()
                    .map(|c| c.recorded_at.clone())
                    .unwrap_or(recorded);
                meta.completion = Some(TaskCompletionMeta {
                    recorded_at: prev_recorded,
                    actual_start: start,
                    actual_end: end,
                });
                meta.skipped_at = None;
                meta.skip_reason = None;
            }
            ReviewStatus::Skipped => {
                task.completed = false;
                meta.completion = None;
                if meta.skipped_at.is_none() {
                    meta.skipped_at = Some(recorded);
                }
                let reason = self.skip_reason.trim();
                meta.skip_reason = (!reason.is_empty()).then(|| reason.to_owned());
            }
        }
        task.extra.insert(
            SESSION_META.into(),
            serde_json::to_value(meta).map_err(|e| e.to_string())?,
        );
        Ok(())
    }
}

fn parse_dt(raw: &str) -> Result<Option<NaiveDateTime>, String> {
    let trimmed = raw.trim().replace('：', ":");
    if trimmed.is_empty() {
        return Ok(None);
    }
    for fmt in ["%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&trimmed, fmt) {
            return Ok(Some(dt));
        }
    }
    Err("实际起止时间请按 2026-09-24 14:00 格式填写".into())
}

pub(super) fn is_task_skipped(task: &Task) -> bool {
    !task.completed
        && task
            .extra
            .get(SESSION_META)
            .and_then(|v| v.get("skipped_at"))
            .is_some_and(|s| !s.is_null())
}

pub(super) fn read_feed_alerts(dir: Option<&Path>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(root) = dir else {
        return map;
    };
    if !root.join("feeds.json").is_file() {
        return map;
    }
    if let Ok(val) = assistant::local(root, "feed_impacts", json!({}))
        && let Some(arr) = val["impacts"].as_array()
    {
        for item in arr {
            if let (Some(tid), Some(reason)) =
                (item["link"]["task_id"].as_str(), item["reason"].as_str())
            {
                let replace = map
                    .get(tid)
                    .is_none_or(|old| old != "availability_after_plan");
                if replace {
                    map.insert(tid.to_owned(), reason.to_owned());
                }
            }
        }
    }
    map
}

// ============================================================================
// Unified Single-File Harness MCP Connector
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfigFormat {
    JsonMcpServers,
    CodexToml,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HarnessStatus {
    Connected,
    Outdated,
    Detected,
}

#[derive(Clone)]
struct HarnessTarget {
    name: &'static str,
    config_path: PathBuf,
    format: ConfigFormat,
    status: HarnessStatus,
}

impl HarnessTarget {
    fn stacked(&self, width: f32) -> bool {
        width < 360. && self.status != HarnessStatus::Detected
    }
}

pub(super) struct PromptPopup {
    title: String,
    prompt: String,
    copied: bool,
}

impl PromptPopup {
    pub fn for_new_plan(app: &Desktop, name: &str) -> Option<Self> {
        let workspace = app.store.root()?;
        let mut prompt = assistant::agent_prompt(&desktop_exe_path(), Some(workspace));
        prompt.push_str("\n\n这次请帮我新增一个时间线大类。");
        let name = name.trim();
        if name.is_empty() {
            prompt.push_str("先问我大类名称、目标和想安排的事项。");
        } else {
            prompt.push_str(&format!(
                "大类名称是 {}。先问我目标和想安排的事项。",
                json!(name)
            ));
        }
        prompt.push_str("信息齐全后，调用 propose_changes，在 new_plan 里填写新大类，用 operations 安排事项。先展示草案，等我确认后再创建，不要重复创建同名大类。");
        Some(Self {
            title: "新增大类提示词".into(),
            prompt,
            copied: false,
        })
    }
}

fn desktop_exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("super-timeline.exe"))
}

pub(super) struct AssistantPanel {
    exe_path: PathBuf,
    data_dir: Option<PathBuf>,
    targets: Vec<HarnessTarget>,
    mcp_open: bool,
    copied: bool,
    prompt_popup: Option<PromptPopup>,
    error: String,
}

impl AssistantPanel {
    pub fn open(app: &Desktop, _target_task: Option<String>) -> Self {
        let exe_path = desktop_exe_path();
        let data_dir = app.store.root().map(Path::to_path_buf);
        Self {
            exe_path,
            data_dir,
            targets: Vec::new(),
            mcp_open: false,
            copied: false,
            prompt_popup: None,
            error: String::new(),
        }
    }

    pub fn open_prompt_preview(&mut self) {
        self.prompt_popup = Some(PromptPopup {
            title: "智能体提示词".into(),
            prompt: self.agent_prompt(),
            copied: false,
        });
    }

    fn agent_prompt(&self) -> String {
        assistant::agent_prompt(&self.exe_path, self.data_dir.as_deref())
    }

    pub fn has_prompt_popup(&self) -> bool {
        self.prompt_popup.is_some()
    }

    fn open_popup_for(&mut self, target: &HarnessTarget) {
        let cmd = self.mcp_command_line();
        self.prompt_popup = Some(PromptPopup {
            title: format!("{} 提示词", target.name),
            prompt: build_post_connect_prompt(target.name, &target.config_path, &cmd),
            copied: false,
        });
    }

    fn mcp_args(&self) -> Vec<String> {
        let mut args = vec!["mcp".to_owned()];
        if let Some(dir) = &self.data_dir {
            args.push("--data-dir".to_owned());
            args.push(dir.display().to_string());
        }
        args
    }

    fn mcp_command_line(&self) -> String {
        let mut parts = vec![format_cli_arg(&self.exe_path.display().to_string())];
        parts.extend(self.mcp_args().into_iter().map(|a| format_cli_arg(&a)));
        parts.join(" ")
    }

    fn refresh_targets(&mut self) {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from);
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let codex = std::env::var_os("CODEX_HOME").map(PathBuf::from);
        self.detect_targets(home.as_deref(), appdata.as_deref(), codex.as_deref());
    }

    fn detect_targets(
        &mut self,
        home: Option<&Path>,
        appdata: Option<&Path>,
        codex: Option<&Path>,
    ) {
        let expected_cmd = self.exe_path.display().to_string();
        let expected_args = self.mcp_args();
        self.targets.clear();
        let mut add = |name, dir: PathBuf, config_path: PathBuf, format| {
            if dir.is_dir() || config_path.is_file() {
                let status = inspect_harness(&config_path, format, &expected_cmd, &expected_args);
                self.targets.push(HarnessTarget {
                    name,
                    config_path,
                    format,
                    status,
                });
            }
        };
        if let Some(home) = home {
            // The parent of .claude.json is the user's home, not evidence of Claude Code.
            add(
                "Claude Code",
                home.join(".claude"),
                home.join(".claude.json"),
                ConfigFormat::JsonMcpServers,
            );
        }
        if let Some(dir) = codex
            .map(Path::to_owned)
            .or_else(|| home.map(|p| p.join(".codex")))
        {
            add(
                "Codex",
                dir.clone(),
                dir.join("config.toml"),
                ConfigFormat::CodexToml,
            );
        }
        if let Some(home) = home {
            let cursor = home.join(".cursor");
            add(
                "Cursor",
                cursor.clone(),
                cursor.join("mcp.json"),
                ConfigFormat::JsonMcpServers,
            );
            let ag = home.join(".gemini").join("antigravity");
            add(
                "Antigravity",
                ag.clone(),
                ag.join("mcp_config.json"),
                ConfigFormat::JsonMcpServers,
            );
        }
        if let Some(appdata) = appdata {
            let dir = appdata.join("Claude");
            add(
                "Claude Desktop",
                dir.clone(),
                dir.join("claude_desktop_config.json"),
                ConfigFormat::JsonMcpServers,
            );
        }
    }

    pub fn height(&self, width: f32) -> f32 {
        let base = if width < 340. { 256. } else { 226. };
        if !self.mcp_open {
            return base;
        }
        let extra = self.targets.iter().filter(|t| t.stacked(width)).count();
        base + self.targets.len().max(1) as f32 * 56. + extra as f32 * 27.
    }

    pub fn show(&mut self, ui: &mut Ui, t: Theme) {
        if self.data_dir.is_none() {
            ui.colored_label(t.muted, self.agent_prompt());
            return;
        }
        ui.colored_label(
            t.muted,
            "把提示词发给能运行本机命令的智能体，即可使用当前工作区。",
        );
        ui.horizontal_wrapped(|ui| {
            let label = if self.copied {
                "提示词已复制"
            } else {
                "复制提示词"
            };
            if widgets::action_button(ui, t, label, widgets::ButtonTone::Primary, true).clicked() {
                ui.ctx().copy_text(self.agent_prompt());
                self.copied = true;
            }
            if widgets::action_button(ui, t, "预览提示词", widgets::ButtonTone::Secondary, true)
                .clicked()
            {
                self.open_prompt_preview();
            }
        });
        let toggle = widgets::action_button(
            ui,
            t,
            if self.mcp_open {
                "收起 MCP 连接器"
            } else {
                "MCP 连接器"
            },
            widgets::ButtonTone::Ghost,
            true,
        );
        if toggle.clicked() {
            self.mcp_open = !self.mcp_open;
            if self.mcp_open {
                self.refresh_targets();
            }
        }
        if !self.mcp_open {
            return;
        }
        if self.targets.is_empty() {
            ui.colored_label(t.muted, "未检测到智能体");
            return;
        }
        let mut pending_op = None;
        let mut open_prompt_idx = None;
        let width = ui.available_width();
        ui.spacing_mut().item_spacing.y = 6.;
        if !self.error.is_empty() {
            ui.colored_label(widgets::danger_color(t), &self.error);
        }
        for (idx, target) in self.targets.iter().enumerate() {
            egui::Frame::new()
                .fill(widgets::card_bg(t))
                .corner_radius(9)
                .inner_margin(egui::Margin::symmetric(12, 9))
                .stroke(Stroke::new(1_f32, widgets::soft_border(t)))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let heading = |ui: &mut Ui| {
                        ui.label(RichText::new(target.name).size(14.).strong().color(t.ink));
                        if target.status == HarnessStatus::Connected {
                            widgets::status_pill(ui, "已连接", widgets::success_color(t), t.dark);
                        }
                    };
                    let mut buttons = |ui: &mut Ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = match target.status {
                                HarnessStatus::Detected => "连接",
                                HarnessStatus::Outdated => "更新路径",
                                HarnessStatus::Connected => "提示词",
                            };
                            if widgets::action_button(
                                ui,
                                t,
                                label,
                                widgets::ButtonTone::Secondary,
                                target.status == HarnessStatus::Connected
                                    || self.data_dir.is_some(),
                            )
                            .clicked()
                            {
                                if target.status == HarnessStatus::Connected {
                                    open_prompt_idx = Some(idx);
                                } else {
                                    pending_op = Some((idx, true));
                                }
                            }
                            if target.status != HarnessStatus::Detected
                                && widgets::action_button(
                                    ui,
                                    t,
                                    "断开",
                                    widgets::ButtonTone::Ghost,
                                    true,
                                )
                                .clicked()
                            {
                                pending_op = Some((idx, false));
                            }
                        });
                    };
                    if target.stacked(width) {
                        ui.horizontal(heading);
                        ui.horizontal(buttons);
                    } else {
                        ui.horizontal(|ui| {
                            heading(ui);
                            buttons(ui);
                        });
                    }
                });
        }

        if let Some(idx) = open_prompt_idx
            && let Some(target) = self.targets.get(idx).cloned()
        {
            self.open_popup_for(&target);
        }

        if let Some((idx, connect)) = pending_op
            && let Some(target) = self.targets.get(idx).cloned()
        {
            let res = if connect {
                install_harness(
                    &target.config_path,
                    target.format,
                    &self.exe_path.display().to_string(),
                    &self.mcp_args(),
                )
            } else {
                uninstall_harness(&target.config_path, target.format)
            };
            match res {
                Ok(()) => {
                    self.error.clear();
                    self.refresh_targets();
                }
                Err(e) => {
                    self.error = format!("操作 {} 失败：{e}", target.name);
                }
            }
        }
    }

    pub fn show_prompt_popup(&mut self, ctx: &egui::Context, t: Theme) {
        if let Some(popup) = &mut self.prompt_popup
            && popup.show(ctx, t)
        {
            self.prompt_popup = None;
        }
    }
}

impl PromptPopup {
    /// Returns true when the preview is dismissed.
    pub fn show(&mut self, ctx: &egui::Context, t: Theme) -> bool {
        let mut close = false;
        let w = (ctx.content_rect().width() - 64.).clamp(220., 500.);
        let id = egui::Id::new(("assistant-prompt-popup", &self.title));
        let modal = egui::Modal::new(id)
            .frame(
                egui::Frame::new()
                    .inner_margin(18)
                    .fill(t.paper)
                    .corner_radius(10)
                    .stroke(Stroke::new(1.0_f32, t.hair)),
            )
            .show(ctx, |ui| {
                ui.set_width(w);
                ui.heading(&self.title);
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(widgets::well_bg(t))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0_f32, widgets::soft_border(t)))
                    .show(ui, |ui| {
                        let mut preview = self.prompt.clone();
                        egui::ScrollArea::vertical()
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .max_height((ctx.content_rect().height() - 160.).clamp(70., 320.))
                            .show(ui, |ui| {
                                ui.add(
                                    TextEdit::multiline(&mut preview)
                                        .frame(false)
                                        .font(FontId::proportional(12.0))
                                        .desired_rows(6)
                                        .desired_width(f32::INFINITY)
                                        .interactive(false),
                                );
                            });
                    });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let copy_label = if self.copied {
                            "已复制"
                        } else {
                            "复制提示词"
                        };
                        if widgets::action_button(
                            ui,
                            t,
                            copy_label,
                            widgets::ButtonTone::Primary,
                            true,
                        )
                        .clicked()
                        {
                            ctx.copy_text(self.prompt.clone());
                            self.copied = true;
                        }
                        if widgets::action_button(
                            ui,
                            t,
                            "关闭",
                            widgets::ButtonTone::Secondary,
                            true,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
            });
        close || modal.should_close()
    }
}

fn inspect_harness(
    path: &Path,
    format: ConfigFormat,
    expected_cmd: &str,
    expected_args: &[String],
) -> HarnessStatus {
    let Ok(raw) = fs::read_to_string(path) else {
        return HarnessStatus::Detected;
    };
    match format {
        ConfigFormat::JsonMcpServers => {
            let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
                return HarnessStatus::Detected;
            };
            let Some(entry) = doc.get("mcpServers").and_then(|m| m.get(MCP_SERVER_KEY)) else {
                return HarnessStatus::Detected;
            };
            let cmd_ok = entry["command"].as_str() == Some(expected_cmd);
            let args_ok = entry["args"].as_array().is_some_and(|arr| {
                arr.len() == expected_args.len()
                    && arr
                        .iter()
                        .zip(expected_args)
                        .all(|(a, b)| a.as_str() == Some(b.as_str()))
            });
            if cmd_ok && args_ok {
                HarnessStatus::Connected
            } else {
                HarnessStatus::Outdated
            }
        }
        ConfigFormat::CodexToml => {
            let section_header = format!("[mcp_servers.{MCP_SERVER_KEY}]");
            let quoted_header = format!("[mcp_servers.\"{MCP_SERVER_KEY}\"]");
            let mut in_section = false;
            let mut found = false;
            let mut cmd_matches = false;
            let mut disabled = false;
            let escaped_cmd = toml_quote(expected_cmd);
            for line in raw.lines() {
                let trimmed = line.trim();
                if let Some(header) = codex_table_header(trimmed) {
                    in_section = header == section_header || header == quoted_header;
                    if in_section {
                        found = true;
                    }
                    continue;
                }
                if in_section && let Some((key, value)) = trimmed.split_once('=') {
                    match key.trim() {
                        "command" => cmd_matches = value.trim_start().starts_with(&escaped_cmd),
                        "enabled" => {
                            disabled = value.split('#').next().unwrap_or("").trim() == "false"
                        }
                        _ => {}
                    }
                }
            }
            if !found || disabled {
                HarnessStatus::Detected
            } else if cmd_matches {
                HarnessStatus::Connected
            } else {
                HarnessStatus::Outdated
            }
        }
    }
}

fn install_harness(
    path: &Path,
    format: ConfigFormat,
    command: &str,
    args: &[String],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    match format {
        ConfigFormat::JsonMcpServers => {
            let mut doc = if path.is_file() {
                let raw = fs::read_to_string(path).map_err(|e| format!("读取配置失败：{e}"))?;
                if raw.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str::<Value>(&raw)
                        .map_err(|e| format!("现有 JSON 配置格式无法解析：{e}"))?
                }
            } else {
                json!({})
            };
            let root = doc
                .as_object_mut()
                .ok_or_else(|| "配置文件顶层不是 JSON 对象".to_owned())?;
            let servers = root
                .entry("mcpServers".to_owned())
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or_else(|| "mcpServers 字段不是对象".to_owned())?;
            servers.insert(
                MCP_SERVER_KEY.to_owned(),
                json!({
                    "command": command,
                    "args": args,
                }),
            );
            let encoded =
                serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化失败：{e}"))?;
            fs::write(path, encoded).map_err(|e| format!("写入配置失败：{e}"))
        }
        ConfigFormat::CodexToml => {
            let raw = if path.is_file() {
                fs::read_to_string(path).map_err(|e| format!("读取配置失败：{e}"))?
            } else {
                String::new()
            };
            let cleaned = remove_codex_section(&raw);
            let args_toml = args
                .iter()
                .map(|a| toml_quote(a))
                .collect::<Vec<_>>()
                .join(", ");
            let block = format!(
                "[mcp_servers.{MCP_SERVER_KEY}]\ncommand = {}\nargs = [{args_toml}]\n",
                toml_quote(command)
            );
            let mut out = cleaned;
            if !out.is_empty() && !out.ends_with("\n\n") {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push('\n');
            }
            out.push_str(&block);
            fs::write(path, out).map_err(|e| format!("写入 Codex 配置失败：{e}"))
        }
    }
}

fn uninstall_harness(path: &Path, format: ConfigFormat) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("读取配置失败：{e}"))?;
    match format {
        ConfigFormat::JsonMcpServers => {
            let mut doc = serde_json::from_str::<Value>(&raw)
                .map_err(|e| format!("现有 JSON 配置格式无法解析：{e}"))?;
            if let Some(servers) = doc.get_mut("mcpServers").and_then(Value::as_object_mut) {
                servers.remove(MCP_SERVER_KEY);
            }
            let encoded =
                serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化失败：{e}"))?;
            fs::write(path, encoded).map_err(|e| format!("写入配置失败：{e}"))
        }
        ConfigFormat::CodexToml => {
            let out = remove_codex_section(&raw);
            fs::write(path, out).map_err(|e| format!("写入 Codex 配置失败：{e}"))
        }
    }
}

fn toml_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn codex_table_header(line: &str) -> Option<&str> {
    if !line.starts_with('[') {
        return None;
    }
    let header = line.split('#').next()?.trim_end();
    header.ends_with(']').then_some(header)
}

fn remove_codex_section(raw: &str) -> String {
    let section_header = format!("[mcp_servers.{MCP_SERVER_KEY}]");
    let quoted_header = format!("[mcp_servers.\"{MCP_SERVER_KEY}\"]");
    let mut out = String::new();
    let mut skip = false;
    for line in raw.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(header) = codex_table_header(trimmed) {
            skip = header == section_header || header == quoted_header;
            if skip {
                continue;
            }
        }
        if !skip {
            out.push_str(line);
        }
    }
    out
}

fn format_cli_arg(s: &str) -> String {
    if s.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

fn build_post_connect_prompt(name: &str, path: &Path, command_line: &str) -> String {
    format!(
        "我已将本机「超级时间线」MCP 服务（{MCP_SERVER_KEY}）写入 {name} 配置（{}，启动命令： {command_line}）。请先检查当前会话是否已加载 {MCP_SERVER_KEY} 工具；若尚未生效，请帮我核对配置并引导我重启 {name}，在新任务中完成连接检查。\n连通后请调用 get_plan 与 draft_list 汇报当前计划概览；后续新增或调整计划一律先通过 session_sync 与 propose_changes 生成草案，经我确认后再调用 confirm 写入。\n{}\n就绪后告诉我，可以开始规划了。",
        path.display(),
        assistant::COVER_GUIDE
    )
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    #[test]
    fn connector_only_lists_agents_with_their_own_config_or_directory() {
        let parent = std::env::temp_dir().join(format!("mcp-agents-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&parent).unwrap();
        let app = super::super::tests::app(Page::Timeline);
        let mut panel = AssistantPanel::open(&app, None);
        panel.detect_targets(Some(&parent), Some(&parent), None);
        assert!(panel.targets.is_empty());
        fs::create_dir(parent.join(".cursor")).unwrap();
        let codex = parent.join("custom-codex");
        fs::create_dir(&codex).unwrap();
        let config = codex.join("config.toml");
        install_harness(
            &config,
            ConfigFormat::CodexToml,
            &panel.exe_path.display().to_string(),
            &panel.mcp_args(),
        )
        .unwrap();
        panel.detect_targets(Some(&parent), Some(&parent), Some(&codex));
        assert_eq!(
            panel.targets.iter().map(|t| t.name).collect::<Vec<_>>(),
            ["Codex", "Cursor"]
        );
        assert!(panel.targets[0].status == HarnessStatus::Connected);
        assert!(panel.targets[1].status == HarnessStatus::Detected);
        fs::write(parent.join(".claude.json"), "{}").unwrap();
        panel.detect_targets(Some(&parent), Some(&parent), None);
        assert_eq!(
            panel.targets.iter().map(|t| t.name).collect::<Vec<_>>(),
            ["Claude Code", "Cursor"]
        );
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn new_plan_prompt_keeps_workspace_and_requires_confirmation() {
        let mut app = super::super::tests::app(Page::Timeline);
        assert!(PromptPopup::for_new_plan(&app, "").is_none());
        let dir =
            std::env::temp_dir().join(format!("timeline-plan-prompt-{}", uuid::Uuid::new_v4()));
        app.store = data::Store::open(Some(dir.clone())).unwrap().0;
        let base = assistant::agent_prompt(&desktop_exe_path(), Some(&dir));

        let blank = PromptPopup::for_new_plan(&app, "  ").unwrap();
        assert!(blank.prompt.starts_with(&base));
        assert!(blank.prompt.contains("先问我大类名称"));
        assert!(!blank.copied);

        let named = PromptPopup::for_new_plan(&app, "  学习「分镜」  ").unwrap();
        assert!(named.prompt.starts_with(&base));
        assert!(named.prompt.contains(r#"大类名称是 "学习「分镜」""#));
        assert!(named.prompt.contains("new_plan"));
        assert!(named.prompt.contains("等我确认"));
        assert!(!named.copied);
        assert!(!dir.join("workspace.json").exists());
        fs::remove_file(dir.join("workspace.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn default_prompt_preserves_disabled_connector_until_explicit_install() {
        let dir = std::env::temp_dir().join(format!("timeline-agent-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        let app = super::super::tests::app(Page::Timeline);
        let mut panel = AssistantPanel::open(&app, None);
        assert!(!panel.mcp_open);
        assert!(panel.data_dir.is_none());
        let command = panel.exe_path.display().to_string();
        let args = panel.mcp_args();
        let other = "[mcp_servers.other]\r\ncommand = \"other-server\"\r\nenabled = false\r\n";
        let disabled = format!(
            "{other}\r\n[mcp_servers.\"super-timeline\"] # 可选连接\r\ncommand = {}\r\nargs = [\"mcp\"]\r\nenabled = false # 手动启用前保持关闭\r\n",
            toml_quote(&command),
        );
        fs::write(&config, &disabled).unwrap();
        panel.detect_targets(None, None, Some(&dir));
        assert!(panel.targets[0].status == HarnessStatus::Detected);
        let prompt = panel.agent_prompt();
        panel.open_prompt_preview();
        assert_eq!(panel.prompt_popup.as_ref().unwrap().prompt, prompt);
        assert_eq!(fs::read_to_string(&config).unwrap(), disabled);

        install_harness(&config, ConfigFormat::CodexToml, &command, &args).unwrap();
        panel.detect_targets(None, None, Some(&dir));
        assert!(panel.targets[0].status == HarnessStatus::Connected);
        let enabled = fs::read_to_string(&config).unwrap();
        assert!(enabled.starts_with(other));
        assert!(!enabled.contains("手动启用前保持关闭"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cli_arg_quotes_spaces() {
        assert_eq!(format_cli_arg("mcp"), "mcp");
        assert_eq!(
            format_cli_arg(r"C:\Program Files\SuperTimeline\super-timeline.exe"),
            r#""C:\Program Files\SuperTimeline\super-timeline.exe""#
        );
    }

    #[test]
    fn post_connect_prompt_contains_harness_config_and_verify_steps() {
        let cmd = r"D:\bin\super-timeline.exe mcp --data-dir D:\data";
        let cfg = PathBuf::from(r"C:\Users\demo\.claude.json");
        let prompt = build_post_connect_prompt("Claude Code", &cfg, cmd);
        assert!(
            prompt.contains(
                "我已将本机「超级时间线」MCP 服务（super-timeline）写入 Claude Code 配置"
            )
        );
        assert!(prompt.contains(r"C:\Users\demo\.claude.json"));
        assert!(prompt.contains(cmd));
        assert!(prompt.contains("get_plan"));
        assert!(prompt.contains("propose_changes"));
        assert!(prompt.contains(assistant::COVER_GUIDE));
        assert!(prompt.ends_with("就绪后告诉我，可以开始规划了。"));
    }
}
