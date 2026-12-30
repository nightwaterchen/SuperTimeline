use super::*;
use serde::{Deserialize, Serialize};

pub(super) const COLORS: [&str; 8] = [
    "湖蓝", "柑橘", "草绿", "紫藤", "松青", "蔷薇", "胡桃", "岩灰",
];
/// One appearance set. `ground` is paper, panel, ink and muted text; `cats` follows
/// `COLORS`; `inks` follows `model::INKS`. Backgrounds and colours are picked apart.
/// Apart from the original, the hues are sampled from NASA/JPL's "Visions of the Future"
/// posters; dark ones are lifted where the poster colour is too dim to read.
pub(super) struct Set {
    pub name: &'static str,
    ground: [u32; 4],
    cats: [u32; 8],
    today: u32,
    inks: [u32; 7],
}
const LIGHT_SETS: [Set; 4] = [
    Set {
        name: "原版",
        ground: [0xf1ede4, 0xe5dfd2, 0x223044, 0x5b6778],
        cats: [
            0x3f8fc4, 0xe8711f, 0x8aa62a, 0x8e6cc8, 0x2a9d8f, 0xd9688f, 0x9c7a54, 0x5f6f86,
        ],
        today: 0xdec038,
        inks: [
            0xee5a3f, 0x87bad9, 0xe0b324, 0x7eaa3a, 0xee9fc3, 0x075297, 0xc5cec9,
        ],
    },
    Set {
        name: "大巡游",
        ground: [0xf4e8d2, 0xe7d9bf, 0x151419, 0x635452],
        cats: [
            0x3c9591, 0xe9572a, 0x8aba42, 0x742257, 0x017645, 0xc22636, 0x914837, 0x635452,
        ],
        today: 0xf3a53b,
        inks: [
            0xe9572a, 0x82aca6, 0xf3a53b, 0x8aba42, 0x742257, 0x017873, 0xc9b89a,
        ],
    },
    Set {
        name: "飞马座",
        ground: [0xf6eddd, 0xe8dcc6, 0x2b2d2d, 0x65605a],
        cats: [
            0x315886, 0xee5d36, 0x698e7c, 0x7b3f78, 0x58ab68, 0xa8143c, 0x7a4655, 0xc9b18b,
        ],
        today: 0xefcf40,
        inks: [
            0xee5d36, 0x62adce, 0xe7af02, 0x67b875, 0xe6b5da, 0x315886, 0xc9b18b,
        ],
    },
    Set {
        name: "原子钟",
        ground: [0xf2ebbb, 0xe3dba6, 0x09283c, 0x4b5b58],
        cats: [
            0x3cc8c0, 0xf18b00, 0x75ac42, 0x6a5188, 0x1c7174, 0xcb1724, 0x935932, 0x4a5f71,
        ],
        today: 0xfcf063,
        inks: [
            0xcb1724, 0x3cc8c0, 0xfaac51, 0x75ac42, 0xc77998, 0x1c7174, 0xabaaa6,
        ],
    },
];
const DARK_SETS: [Set; 4] = [
    Set {
        name: "原版",
        ground: [0x0f1929, 0x152238, 0xeee5d1, 0x9ba7b9],
        cats: [
            0x6cb4e4, 0xf58a3d, 0xa9c445, 0xb799e4, 0x63c5b7, 0xee94b4, 0xc6a481, 0x95a5bc,
        ],
        today: 0xf2d020,
        inks: [
            0xee5a3f, 0x87bad9, 0xe0b324, 0x7eaa3a, 0xee9fc3, 0x075297, 0xc5cec9,
        ],
    },
    Set {
        name: "木星极光",
        ground: [0x18142c, 0x262042, 0xefe6f2, 0xaca3bd],
        cats: [
            0x8f8be0, 0xeb9faf, 0x6fc7a0, 0xc07acb, 0x68aeb3, 0xe8688f, 0xc79a86, 0xbdc1d4,
        ],
        today: 0xfee379,
        inks: [
            0xeb9faf, 0x68aeb3, 0xfee379, 0x6fc7a0, 0xc07acb, 0x8f8be0, 0xbdc1d4,
        ],
    },
    Set {
        name: "飞马座",
        ground: [0x0b0f10, 0x1b2224, 0xf1f0e8, 0xa3a79f],
        cats: [
            0x4a93cc, 0xf0602a, 0x67b875, 0xe6b5da, 0x7fc6b8, 0xd95468, 0xb07a72, 0xc9b18b,
        ],
        today: 0xe9cf09,
        inks: [
            0xf0602a, 0x62adce, 0xe7af02, 0x67b875, 0xe6b5da, 0x4a93cc, 0xc9b18b,
        ],
    },
    Set {
        name: "原子钟",
        ground: [0x092a3d, 0x113a51, 0xf3ebbd, 0xa3b6ad],
        cats: [
            0x43cac1, 0xf18b00, 0x93c75c, 0xb39fe0, 0x5fa86a, 0xf0626a, 0xcf9a6c, 0xa6b8c4,
        ],
        today: 0xfcf063,
        inks: [
            0xf0626a, 0x43cac1, 0xfaac51, 0x93c75c, 0xe29ab8, 0x35ada9, 0xc4c3bd,
        ],
    },
];
pub(super) fn sets(dark: bool) -> &'static [Set] {
    if dark { &DARK_SETS } else { &LIGHT_SETS }
}
/// Which colours are on screen: the mode and the chosen set within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Scheme {
    pub dark: bool,
    pub set: usize,
}
impl Scheme {
    fn colors(self) -> &'static Set {
        &sets(self.dark)[self.set]
    }
}
pub(super) fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
pub(super) fn pack_rgb(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32)
}

fn rgb_to_hsl(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-5 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-5 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-5 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    (h, s, l)
}

fn hsl_to_color(h: f32, s: f32, l: f32) -> Color32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.12, 0.94);
    let l = l.clamp(0.26, 0.84);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

pub(super) fn adapt_color(raw: u32, dark: bool) -> Color32 {
    let c = rgb(raw);
    let (h, s, l) = rgb_to_hsl(c);
    let target_l = if dark {
        l.clamp(0.54, 0.78)
    } else {
        l.clamp(0.32, 0.56)
    };
    hsl_to_color(h, s.max(0.22), target_l)
}

pub(super) fn color_family(base: Color32, dark: bool) -> [Color32; 5] {
    let (h, s, l) = rgb_to_hsl(base);
    let hi = if dark { 0.09 } else { 0.07 };
    [
        base,
        hsl_to_color(h - 15.0, s * 0.95, l + hi),
        hsl_to_color(h + 15.0, (s * 1.04).min(0.92), l - 0.07),
        hsl_to_color(h - 26.0, s * 0.84, l - 0.11),
        hsl_to_color(h + 26.0, s * 0.90, l + hi * 1.35),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct CategoryRules {
    pub fuzzy_slots: bool,
    pub pomodoro: bool,
    pub strict_time: bool,
    pub overnight_guard: bool,
}
impl CategoryRules {
    pub const SELF: Self = Self {
        fuzzy_slots: true,
        pomodoro: true,
        strict_time: false,
        overnight_guard: false,
    };
    pub const SOCIAL: Self = Self {
        fuzzy_slots: false,
        pomodoro: false,
        strict_time: true,
        overnight_guard: false,
    };
    pub const REST: Self = Self {
        fuzzy_slots: false,
        pomodoro: false,
        strict_time: false,
        overnight_guard: true,
    };
    pub fn describe(self) -> String {
        let mut parts = Vec::new();
        if self.fuzzy_slots {
            parts.push("可以只选大概时间");
        }
        if self.pomodoro {
            parts.push("快选时长");
        }
        if self.strict_time {
            parts.push("必须写明几点到几点");
        }
        if self.overnight_guard {
            parts.push("可以跨到第二天");
        }
        if parts.is_empty() {
            "时间随意填".into()
        } else {
            parts.join(" · ")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SubCategory {
    pub id: String,
    pub name: String,
    pub pattern: usize,
    #[serde(default)]
    pub shade: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CategoryDef {
    pub id: String,
    pub name: String,
    pub color_index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<u32>,
    pub pattern: usize,
    pub rules: CategoryRules,
    #[serde(default)]
    pub subs: Vec<SubCategory>,
}

impl CategoryDef {
    pub fn legacy(&self) -> TimeCategory {
        match self.id.as_str() {
            "social" => TimeCategory::Social,
            "rest" => TimeCategory::Rest,
            "self" => TimeCategory::SelfTime,
            _ if self.rules.overnight_guard => TimeCategory::Rest,
            _ if self.rules.strict_time => TimeCategory::Social,
            _ => TimeCategory::SelfTime,
        }
    }
    pub fn base_color(&self, scheme: Scheme) -> Color32 {
        if let Some(raw) = self.custom_color {
            adapt_color(raw, scheme.dark)
        } else {
            Look::palette(scheme)[self.color_index % COLORS.len()]
        }
    }
    pub fn family(&self, scheme: Scheme) -> [Color32; 5] {
        color_family(self.base_color(scheme), scheme.dark)
    }
    pub fn sub_color(&self, sub: &SubCategory, scheme: Scheme) -> Color32 {
        if let Some(raw) = sub.custom_color {
            adapt_color(raw, scheme.dark)
        } else {
            let fam = self.family(scheme);
            fam[sub.shade % fam.len()]
        }
    }
    pub fn preset_pattern(&self, nth: usize) -> usize {
        let group = if self.rules.strict_time || self.id == "social" {
            1
        } else if self.rules.overnight_guard || self.id == "rest" {
            2
        } else {
            0
        };
        let set = super::waves::PRESET_GROUPS[group];
        set[nth % set.len()]
    }
}

pub(super) fn default_categories(look: &Look) -> Vec<CategoryDef> {
    vec![
        CategoryDef {
            id: "self".into(),
            name: "自我时间".into(),
            color_index: look.colors[0],
            custom_color: None,
            pattern: look.patterns[0] % super::waves::PATTERN_COUNT,
            rules: CategoryRules::SELF,
            subs: vec![
                SubCategory {
                    id: "self-read".into(),
                    name: "阅读".into(),
                    pattern: 0,
                    shade: 0,
                    custom_color: None,
                },
                SubCategory {
                    id: "self-focus".into(),
                    name: "专注".into(),
                    pattern: 9,
                    shade: 2,
                    custom_color: None,
                },
                SubCategory {
                    id: "self-sport".into(),
                    name: "运动".into(),
                    pattern: 5,
                    shade: 3,
                    custom_color: None,
                },
            ],
        },
        CategoryDef {
            id: "social".into(),
            name: "社会时间".into(),
            color_index: look.colors[1],
            custom_color: None,
            pattern: look.patterns[1] % super::waves::PATTERN_COUNT,
            rules: CategoryRules::SOCIAL,
            subs: vec![
                SubCategory {
                    id: "social-meet".into(),
                    name: "会议".into(),
                    pattern: 1,
                    shade: 0,
                    custom_color: None,
                },
                SubCategory {
                    id: "social-visit".into(),
                    name: "赴约".into(),
                    pattern: 12,
                    shade: 2,
                    custom_color: None,
                },
            ],
        },
        CategoryDef {
            id: "rest".into(),
            name: "休息时间".into(),
            color_index: look.colors[2],
            custom_color: None,
            pattern: look.patterns[2] % super::waves::PATTERN_COUNT,
            rules: CategoryRules::REST,
            subs: vec![
                SubCategory {
                    id: "rest-walk".into(),
                    name: "散步".into(),
                    pattern: 16,
                    shade: 1,
                    custom_color: None,
                },
                SubCategory {
                    id: "rest-nap".into(),
                    name: "小憩".into(),
                    pattern: 15,
                    shade: 2,
                    custom_color: None,
                },
            ],
        },
    ]
}

pub(super) fn read_categories(snap: &Snapshot, look: &Look) -> Vec<CategoryDef> {
    let mut list: Vec<CategoryDef> = snap
        .extra
        .get("categories")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .filter(|v: &Vec<CategoryDef>| !v.is_empty())
        .unwrap_or_else(|| default_categories(look));
    list.truncate(6);
    for cat in &mut list {
        cat.color_index %= COLORS.len();
        cat.pattern %= super::waves::PATTERN_COUNT;
        if cat.name.trim().is_empty() {
            cat.name = "未命名类别".into();
        }
        for sub in &mut cat.subs {
            sub.pattern %= super::waves::PATTERN_COUNT;
            sub.shade %= 5;
        }
    }
    list
}

pub(super) fn write_categories(snap: &mut Snapshot, cats: &[CategoryDef]) {
    if let Ok(value) = serde_json::to_value(cats) {
        snap.extra.insert("categories".into(), value);
    }
}

pub(super) fn find_category_index(cats: &[CategoryDef], id: &str, fallback: TimeCategory) -> usize {
    cats.iter()
        .position(|c| c.id == id)
        .or_else(|| cats.iter().position(|c| c.id == fallback.name()))
        .unwrap_or(0)
}

fn confirm_key(date: NaiveDate, wake: bool) -> String {
    format!("{}:{date}", if wake { "wake" } else { "sleep" })
}

pub(super) fn sleep_confirmed(snap: &Snapshot, date: NaiveDate, wake: bool) -> bool {
    let key = confirm_key(date, wake);
    snap.extra
        .get("sleepConfirm")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| arr.iter().any(|x| x.as_str() == Some(key.as_str())))
}

pub(super) fn toggle_sleep_confirm(snap: &mut Snapshot, date: NaiveDate, wake: bool) {
    let key = confirm_key(date, wake);
    let mut list: Vec<String> = snap
        .extra
        .get("sleepConfirm")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if let Some(pos) = list.iter().position(|x| *x == key) {
        list.remove(pos);
    } else {
        list.push(key);
    }
    if let Ok(val) = serde_json::to_value(list) {
        snap.extra.insert("sleepConfirm".into(), val);
    }
}

pub(super) fn prep_minutes_on(snap: &Snapshot, date: NaiveDate, default_prep: i64) -> i64 {
    snap.extra
        .get("sleepPrepByDate")
        .and_then(|v| v.get(date.to_string()))
        .and_then(|v| v.as_i64())
        .unwrap_or(default_prep)
        .clamp(10, 120)
}

pub(super) fn set_prep_minutes_on(snap: &mut Snapshot, date: NaiveDate, minutes: i64) {
    let mut map: std::collections::BTreeMap<String, i64> = snap
        .extra
        .get("sleepPrepByDate")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    map.insert(date.to_string(), minutes.clamp(10, 120));
    if let Ok(val) = serde_json::to_value(map) {
        snap.extra.insert("sleepPrepByDate".into(), val);
    }
}

pub(super) fn mark_sleep_adjusted(snap: &mut Snapshot, date: NaiveDate) {
    let key = date.to_string();
    let mut list: Vec<String> = snap
        .extra
        .get("sleepAdjustedDates")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if !list.contains(&key) {
        list.push(key);
    }
    if let Ok(val) = serde_json::to_value(list) {
        snap.extra.insert("sleepAdjustedDates".into(), val);
    }
}

pub(super) fn is_sleep_adjusted(snap: &Snapshot, date: NaiveDate) -> bool {
    let key = date.to_string();
    snap.extra
        .get("sleepAdjustedDates")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| arr.iter().any(|x| x.as_str() == Some(key.as_str())))
}

/// Pure graphical 18-pattern picker grid without names or category labels.
pub(super) fn pattern_grid(
    ui: &mut Ui,
    t: Theme,
    color: Color32,
    selected: &mut usize,
    reduced: bool,
) {
    let cols = 6usize;
    let rows = super::waves::PATTERN_COUNT / cols;
    let gap = 6.0_f32;
    let avail = ui.available_width().max(180.0);
    let cell_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32)
        .floor()
        .max(26.0);
    let cell_h = 34.0_f32;
    for row in 0..rows {
        let (row_rect, _) = ui.allocate_exact_size(vec2(avail, cell_h), Sense::hover());
        for col in 0..cols {
            let idx = row * cols + col;
            let rect = Rect::from_min_size(
                row_rect.min + vec2(col as f32 * (cell_w + gap), 0.0),
                vec2(cell_w, cell_h),
            );
            let resp = ui
                .interact(rect, ui.id().with(("pat-cell", idx)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                *selected = idx;
            }
            let bg = t
                .panel
                .lerp_to_gamma(color, if t.dark { 0.22 } else { 0.14 });
            ui.painter().rect_filled(rect, 6, bg);
            let inner = rect.shrink(2.0);
            super::waves::paint(ui, inner, inner.min, color, idx, false, reduced);
            let is_sel = *selected % super::waves::PATTERN_COUNT == idx;
            let stroke = if is_sel {
                Stroke::new(2.0_f32, t.ink)
            } else if resp.hovered() {
                Stroke::new(1.2_f32, t.muted)
            } else {
                Stroke::new(1.0_f32, t.hair)
            };
            ui.painter()
                .rect_stroke(rect, 6, stroke, StrokeKind::Inside);
        }
    }
}
/// A plan or task colour in the current set. Editors store a category colour as hex, so
/// a hex that belongs to any built-in set moves to the same slot of the current one;
/// other hex values are the user's own and stay as they are.
pub(super) fn ink(name: &str, scheme: Scheme) -> Color32 {
    let now = scheme.colors();
    let Some(hex) = name.strip_prefix('#') else {
        let slot = model::INKS.iter().position(|v| v.0 == name).unwrap_or(0);
        return rgb(now.inks[slot]);
    };
    let raw = u32::from_str_radix(hex, 16).unwrap_or(now.inks[0]);
    for set in LIGHT_SETS.iter().chain(&DARK_SETS) {
        if let Some(slot) = set.cats.iter().position(|c| *c == raw) {
            return rgb(now.cats[slot]);
        }
    }
    rgb(raw)
}
pub(super) fn text(ui: &Ui, pos: Pos2, align: Align2, s: impl ToString, size: f32, color: Color32) {
    ui.painter()
        .text(pos, align, s.to_string(), FontId::proportional(size), color);
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Look {
    pub colors: [usize; 3],
    pub patterns: [usize; 3],
    pub mono: Option<usize>,
    pub reduced: bool,
    pub target_sleep_minutes: i64,
    pub prep_minutes: i64,
    /// Chosen background and colour set, each as [light, dark].
    pub ground: [usize; 2],
    pub set: [usize; 2],
}
impl Default for Look {
    fn default() -> Self {
        Self {
            colors: [0, 1, 2],
            patterns: [0, 1, 2],
            mono: None,
            reduced: !animations_enabled(),
            target_sleep_minutes: 480,
            prep_minutes: 30,
            ground: [0; 2],
            set: [0; 2],
        }
    }
}
#[cfg(windows)]
fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut enabled = 1i32;
    // SPI_GETCLIENTAREAANIMATION writes one Windows BOOL to the supplied buffer.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        );
    }
    enabled != 0
}
#[cfg(not(windows))]
fn animations_enabled() -> bool {
    true
}
impl Look {
    pub fn read(p: &Preferences) -> Self {
        let mut look: Self = p
            .extra
            .get("desktopAppearance")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        for i in &mut look.patterns {
            *i %= super::waves::PATTERN_COUNT
        }
        for i in &mut look.colors {
            *i %= COLORS.len()
        }
        for pick in [&mut look.ground, &mut look.set] {
            for dark in [false, true] {
                let i = &mut pick[usize::from(dark)];
                *i = if *i < sets(dark).len() { *i } else { 0 };
            }
        }
        look.mono = look.mono.filter(|i| *i < COLORS.len());
        if look.target_sleep_minutes <= 0 {
            look.target_sleep_minutes = 480;
        } else {
            look.target_sleep_minutes = look.target_sleep_minutes.clamp(240, 720);
        }
        if look.prep_minutes <= 0 {
            look.prep_minutes = 30;
        } else {
            look.prep_minutes = look.prep_minutes.clamp(10, 120);
        }
        look
    }
    pub fn scheme(&self, dark: bool) -> Scheme {
        Scheme {
            dark,
            set: self.set[usize::from(dark)],
        }
    }
    pub fn palette(scheme: Scheme) -> [Color32; 8] {
        scheme.colors().cats.map(rgb)
    }
    pub fn theme(&self, dark: bool) -> Theme {
        let scheme = self.scheme(dark);
        let c = Self::palette(scheme);
        let [paper, panel, ink, muted] = sets(dark)[self.ground[usize::from(dark)]].ground.map(rgb);
        Theme {
            dark,
            scheme,
            ink,
            paper,
            panel,
            muted,
            hair: ink.gamma_multiply(0.14),
            today: rgb(scheme.colors().today),
            cats: self.colors.map(|i| c[i]),
            mono: self.mono.map(|i| c[i]),
        }
    }
}
/// A blurred plate in the card's own fill laid under a line of text, so the
/// pattern stays visible around the words but never runs through them. Clip the
/// painter to a card inset by about a third of its corner radius: the plate is square.
pub(super) fn veil(painter: &egui::Painter, r: Rect, fill: Color32) {
    if !r.is_positive() || fill.a() == 0 {
        return;
    }
    let shadow = egui::epaint::Shadow {
        offset: [0, 0],
        blur: 24,
        spread: 2,
        color: fill.gamma_multiply(0.94),
    };
    // The blur feathers half its width inside the rectangle, so the plate is
    // grown first: the words sit on a solid middle, the pattern fades in around it.
    painter.add(shadow.as_shape(r.expand2(vec2(16., 4.)), 10));
}
/// Noto Sans SC travels with the program, so text looks the same on every machine.
/// The two weights are made by `tooling/build_fonts.py`.
pub(super) fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "noto",
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.ttf").as_slice(),
        ),
        (
            "noto-bold",
            include_bytes!("../../assets/fonts/NotoSansSC-Bold.ttf").as_slice(),
        ),
    ] {
        defs.font_data
            .insert(name.into(), egui::FontData::from_static(bytes).into());
    }
    for list in defs.families.values_mut() {
        list.push("noto".into())
    }
    defs.families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "noto".into());
    let mut bold = defs.families[&egui::FontFamily::Proportional].clone();
    bold.insert(0, "noto-bold".into());
    defs.families
        .insert(egui::FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(defs);
}
pub(super) fn configure(ctx: &egui::Context, t: Theme, reduced: bool) {
    let mut s = egui::Style::default();
    let mut vis = if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    vis.override_text_color = Some(t.ink);
    vis.panel_fill = t.paper;
    vis.window_fill = t.paper;
    vis.extreme_bg_color = if t.dark {
        t.paper.lerp_to_gamma(Color32::BLACK, 0.24)
    } else {
        t.paper.lerp_to_gamma(Color32::WHITE, 0.55)
    };
    vis.faint_bg_color = t.hair;
    vis.window_stroke = Stroke::new(1_f32, t.hair);
    vis.selection.bg_fill = t.cats[0].gamma_multiply(0.35);
    vis.selection.stroke = Stroke::new(1.5_f32, t.ink);
    vis.widgets.inactive.weak_bg_fill = t.panel;
    vis.widgets.hovered.weak_bg_fill = t.hair;
    vis.widgets.active.weak_bg_fill = t.cats[0].gamma_multiply(0.25);
    vis.widgets.inactive.bg_stroke = Stroke::new(1_f32, t.ink.gamma_multiply(0.13));
    vis.widgets.hovered.bg_stroke = Stroke::new(1_f32, t.ink.gamma_multiply(0.25));
    vis.widgets.inactive.corner_radius = 7.into();
    vis.widgets.hovered.corner_radius = 7.into();
    vis.widgets.active.corner_radius = 7.into();
    s.visuals = vis;
    s.spacing.interact_size = vec2(32., 30.);
    s.spacing.button_padding = vec2(10., 6.);
    s.spacing.item_spacing = vec2(7., 7.);
    s.spacing.scroll = egui::style::ScrollStyle::solid();
    s.spacing.scroll.bar_width = 0.;
    s.spacing.scroll.bar_inner_margin = 0.;
    s.spacing.scroll.bar_outer_margin = 0.;
    for ty in [egui::TextStyle::Body, egui::TextStyle::Button] {
        s.text_styles.insert(ty, FontId::proportional(14.));
    }
    s.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(20.0, egui::FontFamily::Name("bold".into())),
    );
    s.animation_time = if reduced { 0. } else { 0.12 };
    ctx.set_style(s);
}

/// Names the key that does the same, for a hover text.
pub(super) fn hint(
    ctx: &egui::Context,
    text: &str,
    modifiers: egui::Modifiers,
    key: egui::Key,
) -> String {
    format!(
        "{text}（{}）",
        ctx.format_shortcut(&egui::KeyboardShortcut::new(modifiers, key))
    )
}
pub(super) fn nav(ui: &Ui, t: Theme, r: Rect, label: &str, selected: bool) -> bool {
    nav_item(ui, t, r, label, selected).clicked()
}
pub(super) fn nav_item(ui: &Ui, t: Theme, r: Rect, label: &str, selected: bool) -> egui::Response {
    let response = ui
        .interact(r, ui.id().with(("nav", label)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if selected || response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(r, 6, if selected { t.panel } else { t.hair });
    }
    let font = if selected {
        FontId::new(14., egui::FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(14.)
    };
    let color = if selected || response.hovered() {
        t.ink
    } else {
        t.muted
    };
    if label == "···" {
        // Noto Sans SC uses full-width dots. Tighten only the glyphs, not the hit area.
        let mut job = egui::text::LayoutJob::simple_singleline(label.into(), font, color);
        job.sections[0].format.extra_letter_spacing = -6.;
        let dots = ui.painter().layout_job(job);
        ui.painter()
            .galley(r.center() - dots.size() * 0.5, dots, color);
    } else {
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, label, font, color);
    }
    response
}
pub(super) fn gutter(width: f32) -> f32 {
    (12. + (width - 540.) / 20.).clamp(12., 20.).round()
}
pub(super) fn shift(page: Page, date: NaiveDate, dir: i8) -> NaiveDate {
    let step = i64::from(dir);
    let target = match page {
        Page::Timeline | Page::Day => date + Duration::days(step),
        Page::Week => date + Duration::days(step * 7),
        Page::Month | Page::Year => {
            let m = chrono::Months::new(if page == Page::Month { 1 } else { 12 });
            if dir > 0 { date + m } else { date - m }
        }
    };
    if (1..=9999).contains(&target.year()) {
        target
    } else {
        date
    }
}

// All planner pages reserve the same row independent of date length or optional work.
pub(super) struct Toolbar {
    pub row: Rect,
    pub new: Rect,
    pub stacked: bool,
    pub date: egui::Response,
    pub ring_center: Pos2,
}
impl Toolbar {
    pub fn show(ui: &mut Ui, v: &View) -> (Self, bool) {
        let (start, end) = data::interval(v.page, v.date);
        let title = match v.page {
            Page::Day => format!("{}月{}日", v.date.month(), v.date.day()),
            Page::Week => format!("第 {} 周", start.iso_week().week()),
            Page::Month => format!("{}月", v.date.month()),
            Page::Year => v.date.year().to_string(),
            Page::Timeline => unreachable!(),
        };
        let detail = if v.page == Page::Day {
            let weekday = ["一", "二", "三", "四", "五", "六", "日"]
                [v.date.weekday().num_days_from_monday() as usize];
            let today = if v.date == v.now.date() {
                "   今天"
            } else {
                ""
            };
            format!("周{weekday}{today}")
        } else {
            let last = end - Duration::days(1);
            format!("{} – {}", start.format("%m.%d"), last.format("%m.%d"))
        };
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, 53.), Sense::hover());
        let stacked = width < 510.;
        let t = v.theme;
        let y = row.center().y;
        let font = FontId::new(
            if stacked { 20. } else { 24. },
            egui::FontFamily::Name("bold".into()),
        );
        let heading = ui.painter().text(
            pos2(row.left(), if stacked { y - 9. } else { y }),
            Align2::LEFT_CENTER,
            title,
            font,
            t.ink,
        );
        let subtitle = ui.painter().text(
            if stacked {
                pos2(row.left() + 1., y + 13.)
            } else {
                pos2(row.left() + 119., y + 1.)
            },
            Align2::LEFT_CENTER,
            detail,
            FontId::proportional(if stacked { 12. } else { 14. }),
            t.muted,
        );
        let date = ui.interact(
            heading.union(subtitle),
            ui.id().with("period-date"),
            Sense::hover(),
        );
        let ring_center = pos2(row.left() + if stacked { 126. } else { 250. }, y);
        let w = if stacked { 68. } else { 100. };
        let new = Rect::from_min_size(pos2(row.right() - w, y - 17.), vec2(w, 34.));
        let response = ui
            .interact(new, ui.id().with("add-schedule"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let year = v.page == Page::Year;
        let name = if year { "新增事项" } else { "新建日程" };
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name)
        });
        let fill = if response.hovered() || response.has_focus() {
            t.ink.lerp_to_gamma(t.paper, 0.12)
        } else {
            t.ink
        };
        ui.painter().rect_filled(new, 6, fill);
        text(
            ui,
            new.center(),
            Align2::CENTER_CENTER,
            match (stacked, year) {
                (true, true) => "＋ 事项".into(),
                (true, false) => "＋ 日程".into(),
                _ => format!("＋ {name}"),
            },
            14.,
            t.paper,
        );
        let bar = Self {
            row,
            new,
            stacked,
            date,
            ring_center,
        };
        (bar, response.clicked())
    }
    pub fn before(&self, right: f32, width: f32) -> Rect {
        Rect::from_min_size(
            pos2(right - width, self.new.top()),
            vec2(width, self.new.height()),
        )
    }
    pub fn button(&self, ui: &Ui, rect: Rect, t: Theme, label: &str) -> egui::Response {
        let response = ui
            .interact(rect, ui.id().with(("toolbar", label)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 6, t.panel);
        }
        ui.painter()
            .rect_stroke(rect, 6, Stroke::new(1_f32, t.hair), StrokeKind::Inside);
        text(ui, rect.center(), Align2::CENTER_CENTER, label, 14., t.ink);
        response
    }
}

#[test]
fn appearance_sets_stay_readable_and_keep_plan_colours_in_step() {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let light =
        |c: Color32| 0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b());
    let contrast = |a: Color32, b: Color32| {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    for dark in [false, true] {
        for i in 0..sets(dark).len() {
            let mut look = Look::default();
            look.ground[usize::from(dark)] = i;
            look.set[usize::from(dark)] = i;
            let t = look.theme(dark);
            let name = sets(dark)[i].name;
            assert!(contrast(t.ink, t.paper) >= 7., "{name} 正文");
            assert!(contrast(t.muted, t.paper) >= 4.5, "{name} 次要文字");
            // A plan saved with a category colour follows it into every other set.
            for (slot, c) in Look::palette(t.scheme).into_iter().enumerate() {
                let stored = format!("#{:06x}", LIGHT_SETS[0].cats[slot]);
                assert_eq!(ink(&stored, t.scheme), c, "{name}");
            }
            assert_eq!(ink("#123456", t.scheme), rgb(0x123456));
        }
    }
}

/// How long a card takes from open to done.
pub(super) const DONE: f32 = 0.7;

/// The steps of completing something, from how far it has come: the tick is drawn, then what
/// was left runs out, then the card gives way to its finished look. Undoing goes back.
pub(super) fn finishing(p: f32) -> (f32, f32, f32) {
    let part = |from: f32, to: f32| {
        egui::emath::easing::quadratic_in_out(((p - from) / (to - from)).clamp(0.0, 1.0))
    };
    (part(0.0, 0.36), part(0.06, 0.58), part(0.46, 1.0))
}

/// How far something has come to being done, on its way there or back.
pub(super) fn completing(ui: &Ui, key: impl std::hash::Hash, done: bool, reduced: bool) -> f32 {
    ui.ctx().animate_bool_with_time(
        egui::Id::new(("completing", key)),
        done,
        if reduced { 0.0 } else { DONE },
    )
}

/// Paints what is `done` or not with `paint`; on its way from one to the other, the finished
/// look comes over the open one, which goes once it is well covered.
pub(super) fn turning<R>(ui: &Ui, come: f32, done: bool, mut paint: impl FnMut(bool) -> R) -> R {
    if come == f32::from(u8::from(done)) {
        return paint(done);
    }
    let over = finishing(come).2;
    let open = faded(ui, (3.0 * (1.0 - over)).min(1.0), || paint(false));
    let shut = faded(ui, over, || paint(true));
    if done { shut } else { open }
}

/// Paints with `paint`, then thins the result out.
pub(super) fn faded<R>(ui: &Ui, opacity: f32, paint: impl FnOnce() -> R) -> R {
    let next = || {
        ui.ctx()
            .graphics_mut(|g| g.entry(ui.layer_id()).next_idx().0)
    };
    let start = next();
    let out = paint();
    let end = next();
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        for i in start..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                egui::epaint::shape_transform::adjust_colors(&mut s.shape, move |c| {
                    *c = c.gamma_multiply(opacity)
                });
            });
        }
    });
    out
}

/// A tick, as far as the pen has come.
pub(super) fn tick(painter: &egui::Painter, r: Rect, drawn: f32, color: Color32) {
    let at = |x: f32, y: f32| r.lerp_inside(vec2(x, y));
    let [a, b, c] = [at(0.23, 0.53), at(0.43, 0.72), at(0.78, 0.30)];
    let (down, up) = (a.distance(b), b.distance(c));
    let length = drawn * (down + up);
    if length <= 0.0 {
        return;
    }
    let mut line = vec![a, a.lerp(b, (length / down).min(1.0))];
    if length > down {
        line.push(b.lerp(c, (length - down) / up));
    }
    painter.add(egui::Shape::line(
        line,
        Stroke::new(r.width() * 0.13, color),
    ));
}

/// The ground of a card whose time is over: in the shade, with a trace of its colour.
pub(super) fn shade(t: Theme, color: Color32) -> Color32 {
    if t.dark {
        // A little light as well: a dark colour alone would sink into the page.
        t.paper
            .lerp_to_gamma(color, 0.10)
            .lerp_to_gamma(t.ink, 0.04)
    } else {
        t.paper
            .lerp_to_gamma(color, 0.04)
            .lerp_to_gamma(t.ink, 0.10)
    }
}

/// Words on such a ground. Small ones take it as it is: any fainter and they cannot be read.
pub(super) fn shade_ink(t: Theme) -> Color32 {
    if t.dark {
        t.muted
    } else {
        t.muted.lerp_to_gamma(t.ink, 0.35)
    }
}

/// The same for a mark too small to be a card.
pub(super) fn shade_mark(t: Theme, color: Color32) -> Color32 {
    t.paper
        .lerp_to_gamma(color, 0.42)
        .lerp_to_gamma(t.ink, 0.10)
}
