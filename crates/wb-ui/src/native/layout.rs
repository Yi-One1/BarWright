//! 原生界面的布局与控件绘制清单。
//!
//! 把当前模型、页面状态、滚动偏移翻译成 `Vec<Cmd>` 与命中区 `Vec<Hit>`。
//! 这里不碰 Win32，所有几何与交互判定都能单测。

use super::draw::{Align, Cmd, Font, Rect};
use super::theme::{self, Color, Palette};
use crate::field::{ChoiceCondition, Control, Field};
use crate::model::{
    Group, ItemId, Model, Row, Section, SectionId, Toggle, UpdateInfo,
};

pub const TITLEBAR_H: f32 = 40.0;
pub const RAIL_W: f32 = 186.0;
pub const CLOSE_ACTION_ID: &str = "app.close-action";
pub const ACCENT_ID: &str = "appearance.accent";
#[cfg(test)]
pub const THEME_ID: &str = "appearance.theme";
const REPO: &str = "github.com/Yi-One1/BarWright";
const ISSUES: &str = "github.com/Yi-One1/BarWright/issues";

/// 同一个窗口里的两个页面。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Settings,
}

impl Page {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "main" => Some(Self::Main),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }

    pub const fn sections(self) -> &'static [SectionId] {
        match self {
            Self::Main => &[SectionId::Taskbar, SectionId::Color],
            Self::Settings => &[SectionId::App, SectionId::Appearance, SectionId::About],
        }
    }
}

/// 二次确认框里点了确认之后要做的事。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    ResetSection(SectionId),
    SetCloseQuit(ItemId),
}

/// 二次确认框内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub title: String,
    pub message: String,
    pub confirm_text: String,
    pub action: ConfirmAction,
}

/// 可点击动作。
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Minimize,
    Maximize,
    Close,
    TitleUpdate,
    OpenSettings,
    BackMain,
    Nav(SectionId),
    SearchFocus,
    ResetSection(SectionId),
    Toggle { id: String, on: bool },
    Slider(String),
    ChooseColor(String),
    Choice { id: String, value: String },
    Dropdown(String),
    OpenDataDir,
    PickPath(String),
    LinkRepo,
    LinkIssues,
    CheckUpdate,
    ApplyUpdate,
    ToastClose,
    ModalCancel,
    ModalConfirm,
    Noop,
}

/// 命中区。
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.rect.contains(x, y)
    }
}

/// 正在拖动的滑块。
#[derive(Debug, Clone, PartialEq)]
pub struct DragState {
    pub id: String,
    pub value: i64,
}

/// 布局产物。
pub struct Frame {
    pub cmds: Vec<Cmd>,
    pub hits: Vec<Hit>,
    pub scroll_max: f32,
    pub search_edit: Option<Rect>,
    pub palette: Palette,
}

/// 构建布局所需的视图状态。
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub model: &'a Model,
    pub update: Option<&'a UpdateInfo>,
    pub page: Page,
    pub active: Option<SectionId>,
    pub query: &'a str,
    pub scroll: f32,
    pub confirm: Option<&'a Confirm>,
    pub error: Option<&'a str>,
    pub update_busy: bool,
    pub hot: Option<&'a Action>,
    pub drag: Option<&'a DragState>,
    pub width: f32,
    pub height: f32,
    pub system_dark: bool,
    pub maximized: bool,
}

/// 开关是否满足联动条件。
pub fn toggle_enabled(model: &Model, toggle: &Toggle) -> bool {
    toggle.enabled_when.iter().all(|id| toggle_on(model, id.as_str()))
        && conditions_met(model, &toggle.choice_when)
}

/// 字段是否满足联动条件。
pub fn field_enabled(model: &Model, field: &Field) -> bool {
    field.enabled_when.iter().all(|id| toggle_on(model, id.as_str()))
        && conditions_met(model, &field.choice_when)
}

fn conditions_met(model: &Model, conditions: &[ChoiceCondition]) -> bool {
    conditions.iter().all(|c| {
        model
            .field(&c.id)
            .and_then(|f| choice_value(&f.control))
            .is_some_and(|v| v == c.value)
    })
}

fn toggle_on(model: &Model, id: &str) -> bool {
    model.toggle(&ItemId::new(id)).is_some_and(|t| t.on)
}

fn choice_value(control: &Control) -> Option<&str> {
    match control {
        Control::Choice { value, .. }
        | Control::Tiles { value, .. }
        | Control::Segmented { value, .. } => Some(value.as_str()),
        Control::Number { .. } | Control::Color { .. } | Control::Path { .. } => None,
    }
}

fn field_shown(model: &Model, field: &Field) -> bool {
    field
        .visible_when
        .as_ref()
        .is_none_or(|id| toggle_on(model, id.as_str()))
}

fn row_text(row: &Row) -> String {
    match row {
        Row::Toggle(t) => format!("{} {}", t.label, t.hint.as_deref().unwrap_or("")),
        Row::Field(f) => format!("{} {}", f.label, f.hint.as_deref().unwrap_or("")),
        Row::Colors(p) => p.label.clone(),
    }
}

fn section_text(section: &Section) -> String {
    let mut out = format!("{} {} ", section.title, section.subtitle);
    for group in &section.groups {
        out.push_str(&group.title);
        out.push(' ');
        for row in &group.rows {
            out.push_str(&row_text(row));
            out.push(' ');
        }
    }
    out.to_lowercase()
}

/// 当前页在搜索过滤后的节列表。
pub fn visible_sections<'a>(model: &'a Model, page: Page, query: &str) -> Vec<&'a Section> {
    let q = query.trim().to_lowercase();
    model
        .sections
        .iter()
        .filter(|s| page.sections().contains(&s.id))
        .filter(|s| page != Page::Settings || q.is_empty() || section_text(s).contains(&q))
        .collect()
}

/// 当前展示的节：优先记住的 `active`，找不到时退回第一节。
pub fn current_section<'a>(
    sections: &[&'a Section],
    active: Option<SectionId>,
) -> Option<&'a Section> {
    active
        .and_then(|id| sections.iter().copied().find(|s| s.id == id))
        .or_else(|| sections.first().copied())
}

/// 估算单行文字宽度（只用来决定按钮/胶囊宽度，不用于绘制）。
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| {
            let u = c as u32;
            if u >= 0x2E80 {
                size
            } else if c == ' ' {
                size * 0.3
            } else if c.is_ascii_uppercase() || c.is_ascii_digit() {
                size * 0.62
            } else if c.is_ascii_punctuation() {
                size * 0.4
            } else {
                size * 0.54
            }
        })
        .sum()
}

fn wrapped_lines(text: &str, size: f32, width: f32) -> usize {
    if width <= 0.0 {
        return 1;
    }
    let mut lines = 1usize;
    for line in text.split('\n') {
        let mut used = 0.0f32;
        for c in line.chars() {
            let w = text_width(&c.to_string(), size);
            if used + w > width && used > 0.0 {
                lines += 1;
                used = w;
            } else {
                used += w;
            }
        }
    }
    lines.max(1)
}

fn format_number(value: i64, scale: i64, decimals: u8, unit: &str) -> String {
    let scale = scale.max(1) as f64;
    let shown = value as f64 / scale;
    format!("{:.*}{}", decimals as usize, shown, unit)
}

fn update_text(info: &UpdateInfo) -> String {
    if let Some(note) = info.note.as_deref().filter(|n| !n.is_empty()) {
        return note.to_string();
    }
    match info.state.as_str() {
        "checking" => String::from("正在检查…"),
        "up-to-date" => String::from("已是最新版本。"),
        "available" => match &info.latest {
            Some(v) => format!("发现新版本 v{v}"),
            None => String::from("发现新版本"),
        },
        "downloading" => String::from("正在下载更新…"),
        "error" => String::from("检查更新失败。"),
        _ => String::from("尚未检查。"),
    }
}

/// 生成一帧布局。
pub fn build(view: &View<'_>) -> Frame {
    let resolved = theme::resolve(&view.model.theme, &view.model.accent, view.system_dark);
    let mut b = Builder {
        view: *view,
        pal: resolved.palette,
        cmds: Vec::new(),
        hits: Vec::new(),
        hit_clip: Rect::new(0.0, 0.0, view.width, view.height),
        width: view.width,
        height: view.height,
        search_edit: None,
        scroll_max: 0.0,
    };
    b.fill_rect(Rect::new(0.0, 0.0, view.width, view.height), b.pal.bg);
    b.titlebar();
    b.rail();
    b.content();
    b.toast();
    if view.confirm.is_some() {
        b.modal();
    }
    Frame {
        cmds: b.cmds,
        hits: b.hits,
        scroll_max: b.scroll_max,
        search_edit: b.search_edit,
        palette: resolved.palette,
    }
}

struct Builder<'a> {
    view: View<'a>,
    pal: Palette,
    cmds: Vec<Cmd>,
    hits: Vec<Hit>,
    hit_clip: Rect,
    width: f32,
    height: f32,
    search_edit: Option<Rect>,
    scroll_max: f32,
}

impl Builder<'_> {
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.cmds.push(Cmd::FillRect { rect, color });
    }

    fn fill_round(&mut self, rect: Rect, radius: f32, color: Color) {
        self.cmds.push(Cmd::FillRound { rect, radius, color });
    }

    fn stroke_round(&mut self, rect: Rect, radius: f32, color: Color, width: f32) {
        self.cmds.push(Cmd::StrokeRound { rect, radius, color, width });
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        self.cmds.push(Cmd::Line { x1, y1, x2, y2, width, color });
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        self.cmds.push(Cmd::CircleFill { cx, cy, r, color });
    }

    fn circle_stroke(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
        self.cmds.push(Cmd::CircleStroke { cx, cy, r, width, color });
    }

    fn polyline(&mut self, points: Vec<(f32, f32)>, closed: bool, width: f32, color: Color) {
        self.cmds.push(Cmd::Polyline { points, closed, width, color });
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        font: Font,
        color: Color,
        align: Align,
    ) {
        self.cmds.push(Cmd::Text {
            text: text.to_string(),
            rect: Rect::new(x, y, w.max(0.0), font.line_height()),
            font,
            color,
            align,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn text_box(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font: Font,
        color: Color,
        align: Align,
    ) {
        self.cmds.push(Cmd::Text {
            text: text.to_string(),
            rect: Rect::new(x, y, w.max(0.0), h.max(0.0)),
            font,
            color,
            align,
        });
    }

    fn push_clip(&mut self, rect: Rect) {
        self.cmds.push(Cmd::PushClip { rect });
    }

    fn pop_clip(&mut self) {
        self.cmds.push(Cmd::PopClip);
    }

    fn hit(&mut self, rect: Rect, action: Action) {
        if let Some(clipped) = rect.intersect(self.hit_clip) {
            self.hits.push(Hit { rect: clipped, action });
        }
    }

    fn hot(&self, action: &Action) -> bool {
        self.view.hot == Some(action)
    }

    fn titlebar(&mut self) {
        let p = self.pal;
        let w = self.width;
        self.fill_rect(Rect::new(0.0, 0.0, w, TITLEBAR_H), p.rail);
        self.fill_rect(Rect::new(0.0, TITLEBAR_H - 1.0, w, 1.0), p.line);

        let name = &self.view.model.product.name;
        let version = format!("v{}", self.view.model.product.version);
        let name_w = text_width(name, 14.0 * 1.04);
        let logo = Rect::new(16.0, 11.0, 18.0, 18.0);
        self.cmds.push(Cmd::Logo {
            rect: logo,
            data: super::logo_data(),
        });
        self.stroke_round(logo, 4.0, Color::rgba(0x000000, 20), 1.0);
        self.text(name, 42.0, 10.0, name_w + 8.0, Font::Semibold14, p.ink, Align::Left);
        let ver_x = 42.0 + name_w + 8.0;
        let ver_w = text_width(&version, 12.0) + 4.0;
        self.text(&version, ver_x, 12.0, ver_w, Font::Small12, p.ink3, Align::Left);

        let mut brand_right = ver_x + ver_w + 8.0;
        if let Some(info) = self.view.update {
            if info.state == "available" {
                if let Some(latest) = &info.latest {
                    brand_right += 8.0;
                    let pill_text = format!("新版本 v{latest}");
                    let pill_w = text_width(&pill_text, 12.0) + 16.0;
                    let pill = Rect::new(brand_right, 9.0, pill_w, 22.0);
                    self.fill_round(pill, 11.0, p.accent.with_alpha(0.14));
                    self.text(&pill_text, pill.x, pill.y + 3.0, pill.w, Font::Small12Semibold, p.accent, Align::Center);
                    let busy = self.view.update_busy;
                    let label = if busy { "更新中…" } else { "更新" };
                    let bw = text_width(label, 12.0) + 24.0;
                    let br = Rect::new(pill.right() + 8.0, 9.0, bw, 22.0);
                    let hot = !busy && self.hot(&Action::TitleUpdate);
                    let bg = if hot { p.accent_hover } else { p.accent };
                    self.fill_round(br, 11.0, bg.with_alpha(if busy { 0.6 } else { 1.0 }));
                    self.text(label, br.x, br.y + 3.0, br.w, Font::Small12Semibold, Color::rgb(0xFFFFFF), Align::Center);
                    if !busy {
                        self.hit(br, Action::TitleUpdate);
                    }
                    brand_right = br.right();
                }
            }
        }
        let _ = brand_right;

        let controls_w = 138.0;
        let min_x = w - controls_w;
        let max_x = w - 92.0;
        let close_x = w - 46.0;
        let hot_min = self.hot(&Action::Minimize);
        if hot_min {
            self.fill_rect(Rect::new(min_x, 1.0, 46.0, 38.0), p.hover);
        }
        let col = if hot_min { p.ink } else { p.ink2 };
        self.line(min_x + 18.5, 20.0, min_x + 27.5, 20.0, 1.3, col);
        self.hit(Rect::new(min_x, 0.0, 46.0, 39.0), Action::Minimize);

        let maximized = self.view.maximized;
        let hot_max = self.hot(&Action::Maximize);
        if hot_max {
            self.fill_rect(Rect::new(max_x, 1.0, 46.0, 38.0), p.hover);
        }
        let col = if hot_max { p.ink } else { p.ink2 };
        let cx = max_x + 23.0;
        let cy = 20.0;
        if maximized {
            self.stroke_round(Rect::new(cx - 4.5, cy - 2.5, 7.0, 7.0), 1.0, col, 1.3);
            self.line(cx - 2.5, cy - 2.5, cx - 2.5, cy - 4.5, 1.3, col);
            self.line(cx - 2.5, cy - 4.5, cx + 4.0, cy - 4.5, 1.3, col);
            self.line(cx + 4.0, cy - 4.5, cx + 4.0, cy + 2.0, 1.3, col);
            self.line(cx + 4.0, cy + 2.0, cx + 2.0, cy + 2.0, 1.3, col);
        } else {
            self.stroke_round(Rect::new(cx - 4.5, cy - 4.5, 9.0, 9.0), 1.0, col, 1.3);
        }
        self.hit(Rect::new(max_x, 0.0, 46.0, 39.0), Action::Maximize);

        let hot_close = self.hot(&Action::Close);
        if hot_close {
            self.fill_rect(Rect::new(close_x, 1.0, 46.0, 38.0), Color::rgb(0xC42B1C));
        }
        let col = if hot_close { Color::rgb(0xFFFFFF) } else { p.ink2 };
        let cx = close_x + 23.0;
        let cy = 20.0;
        self.line(cx - 4.0, cy - 4.0, cx + 4.0, cy + 4.0, 1.3, col);
        self.line(cx + 4.0, cy - 4.0, cx - 4.0, cy + 4.0, 1.3, col);
        self.hit(Rect::new(close_x, 0.0, 46.0, 39.0), Action::Close);
    }

    fn rail(&mut self) {
        let view = self.view;
        let p = self.pal;
        let h = self.height;
        self.fill_rect(Rect::new(0.0, TITLEBAR_H, RAIL_W, (h - TITLEBAR_H).max(0.0)), p.rail);
        self.fill_rect(Rect::new(RAIL_W - 1.0, TITLEBAR_H, 1.0, (h - TITLEBAR_H).max(0.0)), p.line);
        let inner_w = RAIL_W - 1.0 - 16.0; // 186 - 1 边框 - 左右 8 内边距
        let x0 = 8.0;
        let mut y = TITLEBAR_H + 12.0;
        let model = view.model;
        let sections = visible_sections(model, view.page, view.query);
        let current = current_section(&sections, view.active).map(|s| s.id);

        if view.page == Page::Main {
            let brand_y = y;
            let logo = Rect::new(x0 + 8.0, brand_y + 9.0, 26.0, 26.0);
            self.cmds.push(Cmd::Logo {
                rect: logo,
                data: super::logo_data(),
            });
            self.stroke_round(logo, 4.0, Color::rgba(0x000000, 20), 1.0);
            let tx = x0 + 8.0 + 26.0 + 8.0;
            let tw = (inner_w - 16.0 - 26.0 - 8.0).max(0.0);
            self.text(&model.product.name, tx, brand_y + 4.0, tw, Font::Semibold14, p.ink, Align::Left);
            self.text(&format!("v{}", model.product.version), tx, brand_y + 24.0, tw, Font::Small12, p.ink3, Align::Left);
            y = brand_y + 4.0 + 36.0 + 16.0 + 4.0;
        } else {
            // 返回按钮
            let back = Rect::new(x0, y, inner_w, 32.0);
            let hot_back = self.hot(&Action::BackMain);
            self.fill_round(back, 6.0, if hot_back { p.btn_hover } else { p.card });
            self.stroke_round(back, 6.0, p.line_strong, 1.0);
            self.icon_back(x0 + 8.0, y + 8.0, 16.0, if hot_back { p.ink } else { p.ink2 });
            self.text("返回", x0 + 8.0 + 16.0 + 8.0, y + 6.0, inner_w - 48.0, Font::Body14, if hot_back { p.ink } else { p.ink2 }, Align::Left);
            self.hit(back, Action::BackMain);
            y += 32.0 + 8.0;

            // 搜索框
            let search = Rect::new(x0, y, inner_w, 30.0);
            self.fill_round(search, 6.0, p.card);
            self.stroke_round(search, 6.0, p.line_strong, 1.0);
            self.icon_search(x0 + 8.0, y + 7.0, 16.0, p.ink3);
            self.search_edit = Some(Rect::new(x0 + 8.0 + 16.0 + 8.0, y + 5.0, (inner_w - 32.0 - 16.0).max(10.0), 20.0));
            self.hit(search, Action::SearchFocus);
            y += 30.0 + 8.0;
        }

        for section in &sections {
            let on = current == Some(section.id);
            let item = Rect::new(x0, y, inner_w, 32.0);
            let hot = self.hot(&Action::Nav(section.id));
            if on {
                self.fill_round(item, 6.0, p.card);
                self.fill_round(Rect::new(x0, y + 8.0, 2.0, 16.0), 1.0, p.accent);
            } else if hot {
                self.fill_round(item, 6.0, p.hover);
            }
            let fg = if on { p.ink } else if hot { p.ink } else { p.ink2 };
            let icon_col = if on { p.accent } else { p.ink2.with_alpha(0.85) };
            self.icon_section(section.id, x0 + 8.0, y + 8.0, 16.0, icon_col);
            self.text(
                &section.title,
                x0 + 8.0 + 16.0 + 8.0,
                y + 6.0,
                inner_w - 40.0,
                if on { Font::Semibold14 } else { Font::Body14 },
                fg,
                Align::Left,
            );
            self.hit(item, Action::Nav(section.id));
            y += 32.0 + 4.0;
        }
        if sections.is_empty() {
            self.text("没有匹配的设置", x0 + 8.0, y + 8.0, inner_w - 16.0, Font::Small12, p.ink3, Align::Left);
        }

        if view.page == Page::Main {
            let by = h - 8.0 - 8.0 - 32.0;
            let entry = Rect::new(x0 + 8.0, by, (inner_w - 16.0).max(0.0), 32.0);
            let hot = self.hot(&Action::OpenSettings);
            self.fill_round(entry, 6.0, if hot { p.btn_hover } else { p.card });
            self.stroke_round(entry, 6.0, p.line_strong, 1.0);
            self.icon_gear(entry.x + 8.0, entry.y + 8.0, 16.0, if hot { p.ink } else { p.ink2 });
            self.text("设置", entry.x + 8.0 + 16.0 + 8.0, entry.y + 6.0, entry.w - 40.0, Font::Body14, if hot { p.ink } else { p.ink2 }, Align::Left);
            self.hit(entry, Action::OpenSettings);
        }
    }

    fn content(&mut self) {
        let view = self.view;
        let viewport = Rect::new(
            RAIL_W,
            TITLEBAR_H,
            (self.width - RAIL_W).max(0.0),
            (self.height - TITLEBAR_H).max(0.0),
        );
        if viewport.w <= 0.0 || viewport.h <= 0.0 {
            return;
        }
        self.hit_clip = viewport;
        self.push_clip(viewport);
        let sections = visible_sections(view.model, view.page, view.query);
        let section = current_section(&sections, view.active);
        let top = viewport.y + 24.0 - view.scroll;
        let avail_w = (viewport.w - 64.0).max(0.0);
        let page_w = avail_w.min(720.0);
        let x = viewport.x + 32.0;
        let bottom = match section {
            Some(sec) => self.section(sec, x, top, page_w),
            None => {
                let rect = Rect::new(x, top, page_w, 84.0);
                self.stroke_round(rect, 12.0, self.pal.line_strong, 1.0);
                self.text("没有匹配的设置。", x, top + 32.0, page_w, Font::Body14, self.pal.ink3, Align::Center);
                top + 84.0
            }
        };
        let content_h = bottom - top;
        self.scroll_max = (content_h + 24.0 + 32.0 - viewport.h).max(0.0);
        self.pop_clip();

        if self.scroll_max > 0.0 {
            let track_h = viewport.h;
            let thumb_h = (track_h * track_h / (track_h + self.scroll_max)).max(24.0);
            let ratio = (view.scroll / self.scroll_max).clamp(0.0, 1.0);
            let thumb_y = viewport.y + (track_h - thumb_h) * ratio;
            self.fill_round(
                Rect::new(self.width - 7.0, thumb_y, 4.0, thumb_h),
                2.0,
                self.pal.scroll_thumb,
            );
        }
        self.hit_clip = Rect::new(0.0, 0.0, self.width, self.height);
    }

    fn section(&mut self, sec: &Section, x: f32, y0: f32, page_w: f32) -> f32 {
        let view = self.view;
        let p = self.pal;
        self.text(&sec.title, x, y0, page_w, Font::Display20, p.ink, Align::Left);
        self.text(&sec.subtitle, x, y0 + 28.0 + 4.0, page_w, Font::Body14, p.ink3, Align::Left);

        if sec.id != SectionId::About {
            let enabled = !sec.at_defaults;
            let label = "恢复默认设置";
            let bw = text_width(label, 14.0) + 24.0 + 2.0;
            let bx = x + page_w - bw;
            let rect = Rect::new(bx, y0, bw, 32.0);
            let hot = enabled && self.hot(&Action::ResetSection(sec.id));
            self.fill_round(rect, 6.0, if hot { p.btn_hover } else { p.card });
            self.stroke_round(rect, 6.0, if enabled { p.line_strong } else { p.line }, 1.0);
            let col = if enabled { p.ink } else { p.ink3.with_alpha(0.5) };
            self.text(label, bx, y0 + 6.0, bw, Font::Body14, col, Align::Center);
            if enabled {
                self.hit(rect, Action::ResetSection(sec.id));
            }
        }

        let mut y = y0 + 52.0 + 24.0;
        if sec.id == SectionId::About {
            return self.about(x, y, page_w);
        }
        if sec.groups.is_empty() {
            let rect = Rect::new(x, y, page_w, 84.0);
            self.stroke_round(rect, 12.0, p.line_strong, 1.0);
            if let Some(note) = &sec.empty_note {
                self.text(note, x, y + 32.0, page_w, Font::Body14, p.ink3, Align::Center);
            }
            return y + 84.0;
        }
        for (gi, group) in sec.groups.iter().enumerate() {
            if gi > 0 {
                y += 12.0;
            }
            self.text(&group.title, x + 17.0, y, page_w - 34.0, Font::Semibold14, p.ink, Align::Left);
            y += 20.0 + 8.0;
            y = self.card(group, x, y, page_w);
        }
        let _ = view;
        y
    }

    fn card(&mut self, group: &Group, x: f32, y: f32, page_w: f32) -> f32 {
        let view = self.view;
        let model = view.model;
        let p = self.pal;
        let mut rows: Vec<(&Row, f32)> = Vec::new();
        for row in &group.rows {
            match row {
                Row::Field(f) => {
                    if field_shown(model, f) {
                        rows.push((row, field_row_height(model, f)));
                    }
                }
                Row::Colors(cp) => {
                    if field_shown(model, &cp.dark) && field_shown(model, &cp.light) {
                        rows.push((row, 12.0 + 46.0 + 12.0));
                    }
                }
                Row::Toggle(t) => rows.push((row, toggle_row_height(t))),
            }
        }
        let card_h = if rows.is_empty() {
            2.0
        } else {
            2.0 + rows.iter().map(|(_, h)| *h).sum::<f32>() + (rows.len() as f32 - 1.0)
        };
        let card = Rect::new(x, y, page_w, card_h);
        self.fill_round(card, 12.0, p.card);
        self.stroke_round(card, 12.0, p.line, 1.0);
        let row_x = x + 1.0;
        let inner_w = (page_w - 2.0 - 32.0).max(0.0);
        let mut ry = y + 1.0;
        for (i, (row, h)) in rows.iter().enumerate() {
            if i > 0 {
                self.fill_rect(Rect::new(row_x, ry, (page_w - 2.0).max(0.0), 1.0), p.line);
                ry += 1.0;
            }
            self.row(row, row_x, ry, inner_w);
            ry += *h;
        }
        y + card_h
    }

    fn row(&mut self, row: &Row, row_x: f32, row_y: f32, inner_w: f32) {
        let view = self.view;
        let model = view.model;
        let p = self.pal;
        let cx = row_x + 16.0;
        let right = cx + inner_w;
        match row {
            Row::Toggle(t) => {
                let linked = toggle_enabled(model, t);
                let main_h = main_text_height(Some(&t.label), t.hint.as_deref(), if !t.available { t.unavailable_reason.as_deref() } else { None });
                let content_h = main_h.max(23.0);
                let ty = row_y + 12.0 + (content_h - main_h) / 2.0;
                let label_col = if linked { p.ink } else { p.ink.with_alpha(0.45) };
                let hint_col = if linked { p.ink3 } else { p.ink3.with_alpha(0.45) };
                self.draw_main(Some(&t.label), t.hint.as_deref(), if !t.available { t.unavailable_reason.as_deref() } else { None }, label_col, hint_col, cx, ty, (inner_w - 16.0 - 40.0).max(0.0));
                let sx = right - 40.0;
                let sy = row_y + 12.0 + (content_h - 23.0) / 2.0;
                let usable = t.available && linked;
                let alpha = if usable { 1.0 } else { 0.45 };
                let track_col = if t.on { p.accent } else { p.switch_off }.with_alpha(alpha);
                self.fill_round(Rect::new(sx, sy, 40.0, 23.0), 11.5, track_col);
                let knob_cx = sx + if t.on { 28.5 } else { 11.5 };
                self.circle(knob_cx, sy + 11.5, 8.5, Color::rgb(0xFFFFFF).with_alpha(alpha));
                if usable {
                    self.hit(Rect::new(sx - 4.0, sy - 4.0, 48.0, 31.0), Action::Toggle { id: t.id.to_string(), on: !t.on });
                }
            }
            Row::Field(f) => {
                let row_disabled = !field_enabled(model, f);
                let locked = !f.available || row_disabled;
                let (main_h, ctl_h, two_line) = field_metrics(f);
                let content_h = main_h.max(ctl_h);
                let main_y = if two_line {
                    row_y + 12.0
                } else {
                    row_y + 12.0 + (content_h - main_h) / 2.0
                };
                let ctl_y = if two_line {
                    row_y + 12.0 + main_h + 8.0
                } else {
                    row_y + 12.0 + (content_h - ctl_h) / 2.0
                };
                let label_col = if row_disabled { p.ink.with_alpha(0.45) } else { p.ink };
                let hint_col = if row_disabled { p.ink3.with_alpha(0.45) } else { p.ink3 };
                let label = if f.hide_label { None } else { Some(f.label.as_str()) };
                let reason = if !f.available { f.unavailable_reason.as_deref() } else { None };
                let ctl_w = control_width(f);
                let reserved = if two_line { inner_w } else { ctl_w.max(168.0) };
                let main_w = if two_line { inner_w } else { (inner_w - 16.0 - reserved).max(0.0) };
                self.draw_main(label, f.hint.as_deref(), reason, label_col, hint_col, cx, main_y, main_w);
                self.field_control(f, locked, cx, ctl_y, right, inner_w);
            }
            Row::Colors(cp) => {
                let row_disabled = !field_enabled(model, &cp.dark);
                let locked = row_disabled || !cp.dark.available || !cp.light.available;
                let alpha_present = cp.alpha.is_some();
                let ctl_w: f32 = if alpha_present { 132.0 + 16.0 + 44.0 + 16.0 + 44.0 } else { 44.0 + 16.0 + 44.0 };
                let main_w = (inner_w - 16.0 - ctl_w.max(168.0)).max(0.0);
                let label_col = if row_disabled { p.ink.with_alpha(0.45) } else { p.ink };
                self.text(&cp.label, cx, row_y + 12.0 + (46.0 - 20.0) / 2.0, main_w, Font::Body14, label_col, Align::Left);
                let mut sx = right - ctl_w;
                let top = row_y + 12.0;
                if let Some(alpha) = &cp.alpha {
                    let ctl_locked = locked || !alpha.available || !field_enabled(model, alpha);
                    self.number_control(alpha, ctl_locked, sx, 132.0, 38.0, top + 23.0, 14.0);
                    sx += 132.0 + 16.0;
                }
                self.swatch_pair(&cp.dark, "暗底", locked || !cp.dark.available, sx, top);
                sx += 44.0 + 16.0;
                self.swatch_pair(&cp.light, "亮底", locked || !cp.light.available, sx, top);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_main(
        &mut self,
        label: Option<&str>,
        hint: Option<&str>,
        reason: Option<&str>,
        label_col: Color,
        hint_col: Color,
        x: f32,
        y: f32,
        w: f32,
    ) {
        let mut cur = y;
        if let Some(l) = label {
            self.text(l, x, cur, w, Font::Body14, label_col, Align::Left);
            cur += 20.0;
        }
        if let Some(h) = hint.filter(|h| !h.is_empty()) {
            cur += 4.0;
            self.text(h, x, cur, w, Font::Small12, hint_col, Align::Left);
            cur += 16.0;
        }
        if let Some(r) = reason.filter(|r| !r.is_empty()) {
            cur += 4.0;
            self.text(&format!("· {r}"), x, cur, w, Font::Small12, self.pal.warn, Align::Left);
        }
    }

    fn field_control(&mut self, f: &Field, locked: bool, cx: f32, ctl_y: f32, right: f32, inner_w: f32) {
        let view = self.view;
        let p = self.pal;
        match &f.control {
            Control::Number { .. } => {
                let w = 168.0;
                self.number_control(f, locked, right - w, w, 52.0, ctl_y + 9.0, 14.0);
            }
            Control::Color { argb } => {
                let rect = Rect::new(right - 44.0, ctl_y, 44.0, 26.0);
                self.color_swatch(f, *argb, locked, rect);
            }
            Control::Choice { value, options } => {
                if f.id.as_str() == ACCENT_ID {
                    self.accent_swatches(f, value, options, locked, right, ctl_y);
                } else {
                    let w = choice_width(options);
                    let rect = Rect::new(right - w, ctl_y, w, 28.0);
                    let hot = self.hot(&Action::Dropdown(f.id.to_string()));
                    let alpha = if locked { 0.45 } else { 1.0 };
                    self.fill_round(rect, 6.0, p.card.with_alpha(alpha));
                    self.stroke_round(rect, 6.0, p.line_strong.with_alpha(alpha), 1.0);
                    let current = options
                        .iter()
                        .find(|o| &o.value == value)
                        .map(|o| o.label.as_str())
                        .unwrap_or(value.as_str());
                    self.text(current, rect.x + 8.0, rect.y + 4.0, (w - 32.0).max(0.0), Font::Body14, p.ink.with_alpha(alpha), Align::Left);
                    let ax = rect.x + w - 16.0;
                    let ay = rect.y + 12.0;
                    self.line(ax, ay, ax + 4.0, ay + 4.0, 1.4, p.ink2.with_alpha(alpha));
                    self.line(ax + 4.0, ay + 4.0, ax + 8.0, ay, 1.4, p.ink2.with_alpha(alpha));
                    if !locked && hot {
                        self.stroke_round(rect, 6.0, p.accent, 1.0);
                    }
                    if !locked {
                        self.hit(rect, Action::Dropdown(f.id.to_string()));
                    }
                }
            }
            Control::Segmented { value, options } => {
                let w = segmented_width(options);
                let x0 = right - w;
                let alpha = if locked { 0.45 } else { 1.0 };
                let container = Rect::new(x0, ctl_y, w, 30.0);
                self.fill_round(container, 6.0, p.seg_track.with_alpha(alpha));
                self.stroke_round(container, 6.0, p.line.with_alpha(alpha), 1.0);
                let mut ix = x0 + 3.0;
                for opt in options {
                    let iw = text_width(&opt.label, 12.0) + 20.0;
                    let item = Rect::new(ix, ctl_y + 3.0, iw, 24.0);
                    let selected = &opt.value == value;
                    let action = Action::Choice { id: f.id.to_string(), value: opt.value.clone() };
                    let hot = !locked && self.hot(&action);
                    if selected {
                        self.fill_round(item, 4.0, p.seg_selected.with_alpha(alpha));
                        self.stroke_round(item, 4.0, p.line.with_alpha(alpha), 1.0);
                        self.text(&opt.label, item.x, item.y + 4.0, item.w, Font::Small12Semibold, p.ink.with_alpha(alpha), Align::Center);
                    } else {
                        if hot {
                            self.fill_round(item, 4.0, p.hover.with_alpha(alpha));
                        }
                        self.text(&opt.label, item.x, item.y + 4.0, item.w, Font::Small12, (if hot { p.ink } else { p.ink2 }).with_alpha(alpha), Align::Center);
                    }
                    if !locked {
                        self.hit(item, action);
                    }
                    ix += iw + 2.0;
                }
            }
            Control::Tiles { value, options } => {
                let inner_x = cx;
                let grid_w = inner_w.max(0.0);
                let tile_w = ((grid_w - 3.0 * 8.0) / 4.0).max(40.0);
                let alpha = if locked { 0.45 } else { 1.0 };
                for (i, opt) in options.iter().enumerate().take(4) {
                    let tile = Rect::new(inner_x + i as f32 * (tile_w + 8.0), ctl_y, tile_w, 88.0);
                    let selected = &opt.value == value;
                    let action = Action::Choice { id: f.id.to_string(), value: opt.value.clone() };
                    let hot = !locked && self.hot(&action);
                    let bg = if selected {
                        p.ctl
                    } else if hot {
                        p.hover
                    } else {
                        p.ctl
                    };
                    self.fill_round(tile, 6.0, bg.with_alpha(alpha));
                    self.stroke_round(
                        tile,
                        6.0,
                        if selected { p.accent.with_alpha(alpha) } else if hot { p.line_strong.with_alpha(alpha) } else { p.line.with_alpha(alpha) },
                        1.0,
                    );
                    if selected {
                        self.stroke_round(tile.inset(1.0, 1.0), 5.0, p.accent.with_alpha(alpha), 1.0);
                    }
                    let preview = Rect::new(tile.x + 9.0, tile.y + 9.0, (tile_w - 18.0).max(0.0), 46.0);
                    self.tile_preview(preview, &opt.value, &view.model.accent, alpha);
                    self.text(&opt.label, tile.x + 9.0, tile.y + 63.0, (tile_w - 18.0).max(0.0), Font::Small12, p.ink.with_alpha(alpha), Align::Left);
                    if !locked {
                        self.hit(tile, action);
                    }
                }
            }
            Control::Path { value } => {
                let alpha = if locked { 0.45 } else { 1.0 };
                let btn_w = text_width("更改", 14.0) + 24.0 + 2.0;
                let btn_h = 32.0;
                let change = Rect::new(right - btn_w, ctl_y, btn_w, btn_h);
                let open = Rect::new(change.x - 8.0 - btn_w, ctl_y, btn_w, btn_h);
                let path_w = (open.x - 8.0 - cx).max(0.0);
                self.text(value, cx, ctl_y + 8.0, path_w, Font::Mono12, p.ink2, Align::Left);
                for (rect, label, action) in [
                    (open, "打开", Action::OpenDataDir),
                    (change, "更改", Action::PickPath(f.id.to_string())),
                ] {
                    let hot = !locked && self.hot(&action);
                    self.fill_round(rect, 6.0, if hot { p.btn_hover } else { p.card }.with_alpha(alpha));
                    self.stroke_round(rect, 6.0, p.line_strong.with_alpha(alpha), 1.0);
                    self.text(label, rect.x, rect.y + 6.0, rect.w, Font::Body14, p.ink.with_alpha(alpha), Align::Center);
                    if !locked {
                        self.hit(rect, action);
                    }
                }
            }
        }
    }

    fn number_control(&mut self, field: &Field, locked: bool, x: f32, width: f32, val_w: f32, cy: f32, _pad: f32) {
        let view = self.view;
        let p = self.pal;
        let Control::Number { value, min, max, step, unit, scale, decimals } = &field.control else {
            return;
        };
        let shown_value = match view.drag {
            Some(d) if d.id == field.id.as_str() => d.value,
            _ => *value,
        };
        let alpha = if locked { 0.45 } else { 1.0 };
        let track_w = (width - val_w - 8.0).max(8.0);
        let track_x = x;
        let ratio = if *max > *min {
            ((shown_value - *min) as f32 / (*max - *min) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let left = track_x + 7.0;
        let right = track_x + track_w - 7.0;
        let thumb_x = left + (right - left) * ratio;
        self.fill_round(Rect::new(track_x, cy - 2.0, track_w, 4.0), 2.0, p.switch_off.with_alpha(alpha));
        if thumb_x > track_x + 2.0 {
            self.fill_round(Rect::new(track_x, cy - 2.0, thumb_x - track_x, 4.0), 2.0, p.accent.with_alpha(alpha));
        }
        self.circle(thumb_x, cy, 7.0, p.accent.with_alpha(alpha));
        let val_x = track_x + track_w + 8.0;
        let text = format_number(shown_value, *scale, *decimals, unit);
        self.text(&text, val_x, cy - 8.0, val_w, Font::Small12, p.ink2, Align::Right);
        if !locked {
            let action = Action::Slider(field.id.to_string());
            self.hit(Rect::new(track_x - 4.0, cy - 12.0, track_w + 8.0, 24.0), action);
        }
        let _ = (min, max, step);
    }

    fn color_swatch(&mut self, field: &Field, argb: u32, locked: bool, rect: Rect) {
        let p = self.pal;
        let action = Action::ChooseColor(field.id.to_string());
        let hot = !locked && self.hot(&action);
        let r = if hot {
            Rect::new(rect.x - 1.3, rect.y - 0.8, rect.w + 2.6, rect.h + 1.6)
        } else {
            rect
        };
        let alpha = if locked { 0.45 } else { 1.0 };
        self.fill_round(r, 6.0, p.card.with_alpha(alpha));
        self.stroke_round(r, 6.0, p.line_strong.with_alpha(alpha), 1.0);
        self.fill_round(r.inset(3.0, 3.0), 4.0, Color::from_argb(argb).with_alpha(alpha));
        if !locked {
            self.hit(rect, action);
        }
    }

    fn swatch_pair(&mut self, field: &Field, caption: &str, locked: bool, x: f32, y: f32) {
        let Control::Color { argb } = field.control else {
            return;
        };
        self.color_swatch(field, argb, locked, Rect::new(x, y, 44.0, 26.0));
        self.text(caption, x, y + 26.0 + 4.0, 44.0, Font::Small12, self.pal.ink3, Align::Center);
    }

    fn accent_swatches(
        &mut self,
        field: &Field,
        value: &str,
        options: &[crate::field::ChoiceOption],
        locked: bool,
        right: f32,
        y: f32,
    ) {
        let p = self.pal;
        let total = options.len() as f32 * 44.0 + (options.len().saturating_sub(1)) as f32 * 8.0;
        let mut x = right - total;
        let alpha = if locked { 0.35 } else { 1.0 };
        for opt in options {
            let rect = Rect::new(x, y, 44.0, 26.0);
            let action = Action::Choice { id: field.id.to_string(), value: opt.value.clone() };
            let hot = !locked && self.hot(&action);
            let selected = opt.value == value;
            let r = if hot {
                Rect::new(rect.x - 1.3, rect.y - 0.8, rect.w + 2.6, rect.h + 1.6)
            } else {
                rect
            };
            self.fill_round(r, 6.0, theme::raw_accent(&opt.value).with_alpha(alpha));
            self.stroke_round(r.inset(0.5, 0.5), 5.5, p.ink.with_alpha(0.12 * alpha), 1.0);
            if selected {
                self.stroke_round(rect.offset(-3.0, -3.0).inset(-0.0, 0.0), 8.0, p.ink, 2.0);
            }
            if !locked {
                self.hit(rect, action);
            }
            x += 44.0 + 8.0;
        }
    }

    fn tile_preview(&mut self, rect: Rect, choice: &str, accent: &str, alpha: f32) {
        let p = self.pal;
        let a = |c: Color| c.with_alpha(alpha);
        let (bg, card, dot) = match choice {
            "dark" => (Color::rgb(0x202020), Color::rgb(0x2B2B2B), Color::rgb(0x4CC2FF)),
            "custom" => (Color::rgb(0xFDF6EF), Color::rgb(0xFFFFFF), theme::raw_accent(accent)),
            "light" => (Color::rgb(0xF3F3F3), Color::rgb(0xFFFFFF), Color::rgb(0x0067C0)),
            _ => (Color::rgb(0xF3F3F3), Color::rgb(0xFFFFFF), Color::rgb(0x0067C0)),
        };
        self.fill_round(rect, 6.0, a(bg));
        let card_rect = Rect::new(rect.x + rect.w * 0.28, rect.y + 7.0, rect.w * 0.72 - 7.0, rect.h - 14.0);
        self.fill_round(card_rect, 4.0, a(card));
        if choice == "follow" {
            let mid = rect.x + rect.w / 2.0;
            self.push_clip(Rect::new(mid, rect.y, rect.right() - mid, rect.h));
            self.fill_round(rect, 6.0, a(Color::rgb(0x202020)));
            self.fill_round(card_rect, 4.0, a(Color::rgb(0x2B2B2B)));
            self.pop_clip();
            self.fill_round(Rect::new(rect.x + rect.w * 0.08, rect.y + rect.h / 2.0 - 4.5, 9.0, 9.0), 2.0, a(Color::rgb(0x0067C0)));
        } else {
            self.fill_round(Rect::new(rect.x + rect.w * 0.08, rect.y + rect.h / 2.0 - 4.5, 9.0, 9.0), 2.0, a(dot));
        }
        self.stroke_round(rect, 6.0, a(p.line), 1.0);
    }

    fn about(&mut self, x: f32, y0: f32, page_w: f32) -> f32 {
        let view = self.view;
        let p = self.pal;
        let product = &view.model.product;
        let inner_w = page_w - 2.0 - 32.0;
        let content_x = x + 1.0 + 16.0;
        let mut y = y0;

        // 版本与作者
        self.text("版本与作者", x + 17.0, y, page_w - 34.0, Font::Semibold14, p.ink, Align::Left);
        y += 28.0;
        let card_h = 1.0 + 16.0 + 20.0 * 3.0 + 12.0 * 2.0 + 16.0 + 1.0;
        let card = Rect::new(x, y, page_w, card_h);
        self.fill_round(card, 12.0, p.card);
        self.stroke_round(card, 12.0, p.line, 1.0);
        let val_x = content_x + 84.0 + 16.0;
        let val_w = (inner_w - 84.0 - 16.0).max(0.0);
        let mut ry = y + 1.0 + 16.0;
        let key_color = p.ink3;
        self.text("产品", content_x, ry + 2.0, 84.0, Font::Small12, key_color, Align::Left);
        self.text(&product.name, val_x, ry, val_w, Font::Body14, p.ink, Align::Left);
        ry += 20.0 + 12.0;
        self.text("版本", content_x, ry + 2.0, 84.0, Font::Small12, key_color, Align::Left);
        let ver = format!("v{}", product.version);
        self.text(&ver, val_x, ry + 2.0, val_w, Font::Mono12, p.ink, Align::Left);
        if let Some(info) = view.update {
            let suffix = format!("（{}）", if info.installed { "安装版" } else { "便携版" });
            let sx = val_x + text_width(&ver, 12.0) + 2.0;
            self.text(&suffix, sx, ry, (val_x + val_w - sx).max(0.0), Font::Body14, p.ink, Align::Left);
        }
        ry += 20.0 + 12.0;
        self.text("作者", content_x, ry + 2.0, 84.0, Font::Small12, key_color, Align::Left);
        self.text("毅One", val_x, ry, val_w, Font::Body14, p.ink, Align::Left);
        y += card_h + 12.0;

        // 仓库与许可
        self.text("仓库与许可", x + 17.0, y, page_w - 34.0, Font::Semibold14, p.ink, Align::Left);
        y += 28.0;
        let card_h = 1.0 + 16.0 + 24.0 * 3.0 + 12.0 * 2.0 + 16.0 + 1.0;
        let card = Rect::new(x, y, page_w, card_h);
        self.fill_round(card, 12.0, p.card);
        self.stroke_round(card, 12.0, p.line, 1.0);
        let mut ry = y + 1.0 + 16.0;
        for (key, link, btn, action) in [
            ("GitHub 仓库", REPO, "打开仓库", Action::LinkRepo),
            ("问题反馈", ISSUES, "问题反馈", Action::LinkIssues),
        ] {
            self.text(key, content_x, ry + 4.0, 84.0, Font::Small12, p.ink3, Align::Left);
            let bw = text_width(btn, 12.0) + 24.0 + 2.0;
            let br = Rect::new(val_x + val_w - bw, ry, bw, 24.0);
            let hot = self.hot(&action);
            self.text(link, val_x, ry + 4.0, (val_w - bw - 12.0).max(0.0), Font::Mono12, p.ink, Align::Left);
            self.fill_round(br, 6.0, if hot { p.btn_hover } else { p.card });
            self.stroke_round(br, 6.0, p.line_strong, 1.0);
            self.text(btn, br.x, br.y + 4.0, br.w, Font::Small12, p.ink, Align::Center);
            self.hit(br, action);
            ry += 24.0 + 12.0;
        }
        self.text("许可", content_x, ry + 4.0, 84.0, Font::Small12, p.ink3, Align::Left);
        self.text("MIT", val_x, ry + 2.0, val_w, Font::Body14, p.ink, Align::Left);
        y += card_h;

        if let Some(info) = view.update {
            y += 12.0;
            self.text("更新", x + 17.0, y, page_w - 34.0, Font::Semibold14, p.ink, Align::Left);
            y += 28.0;
            let status_text = update_text(info);
            let strong = info.state == "available";
            let (btn_label, is_apply, disabled) = if strong {
                let busy = view.update_busy;
                (
                    if busy { "正在处理…" } else if info.can_install { "更新" } else { "手动更新" },
                    true,
                    busy,
                )
            } else {
                let busy = view.update_busy;
                (
                    if busy { "正在处理…" } else { "检查更新" },
                    false,
                    busy || info.state == "checking" || info.state == "downloading",
                )
            };
            let bw = text_width(btn_label, 12.0) + 24.0 + 2.0;
            let val_x = content_x + 84.0 + 16.0;
            let val_w = (inner_w - 84.0 - 16.0).max(0.0);
            let text_w = (val_w - bw - 12.0).max(20.0);
            let lines = wrapped_lines(&status_text, 14.0, text_w);
            let row_h = ((lines as f32) * 20.0).max(24.0);
            let card_y = y;
            let list_top = card_y + 1.0 + 16.0;
            let list_bottom = list_top + row_h + 16.0;
            let (notes_panel, panel_h) = if strong {
                let notes = info
                    .notes
                    .as_deref()
                    .filter(|n| !n.is_empty())
                    .unwrap_or("未能获取更新内容，请到发布页查看。");
                let panel_w = (page_w - 2.0 - 32.0).max(0.0);
                let ntw = (panel_w - 24.0).max(20.0);
                let nlines = wrapped_lines(notes, 14.0, ntw);
                let nh = ((nlines as f32) * 20.0).min(240.0);
                let ph = 12.0 + 16.0 + 8.0 + nh + 12.0;
                (Some((notes, panel_w, ntw, nh, list_bottom)), ph)
            } else {
                (None, 0.0)
            };
            let card_h = list_bottom - card_y + if strong { panel_h + 16.0 } else { 0.0 } + 1.0;
            let card = Rect::new(x, card_y, page_w, card_h);
            self.fill_round(card, 12.0, p.card);
            self.stroke_round(card, 12.0, p.line, 1.0);
            self.text("状态", content_x, list_top + (row_h - 16.0) / 2.0, 84.0, Font::Small12, p.ink3, Align::Left);
            let text_y = list_top + (row_h - lines as f32 * 20.0) / 2.0;
            if strong {
                self.text(&status_text, val_x, text_y, text_w, Font::Semibold14, p.accent_ink, Align::Left);
            } else {
                self.text_box(&status_text, val_x, text_y, text_w, row_h, Font::Body14Wrap, p.ink, Align::Left);
            }
            let br = Rect::new(val_x + val_w - bw, list_top + (row_h - 24.0) / 2.0, bw, 24.0);
            let action = if is_apply { Action::ApplyUpdate } else { Action::CheckUpdate };
            let hot = !disabled && self.hot(&action);
            let alpha = if disabled { 0.5 } else { 1.0 };
            if is_apply {
                self.fill_round(br, 6.0, if hot { p.accent_hover } else { p.accent }.with_alpha(alpha));
                self.text(btn_label, br.x, br.y + 4.0, br.w, Font::Small12, Color::rgb(0xFFFFFF), Align::Center);
            } else {
                self.fill_round(br, 6.0, if hot { p.btn_hover } else { p.card }.with_alpha(alpha));
                self.stroke_round(br, 6.0, p.line_strong.with_alpha(alpha), 1.0);
                let col = if disabled { p.ink3.with_alpha(0.5) } else { p.ink };
                self.text(btn_label, br.x, br.y + 4.0, br.w, Font::Small12, col, Align::Center);
            }
            if !disabled {
                self.hit(br, action);
            }
            if let Some((notes, panel_w, ntw, nh, py)) = notes_panel {
                let panel = Rect::new(content_x, py, panel_w, panel_h);
                self.fill_round(panel, 6.0, p.btn_hover);
                self.stroke_round(panel, 6.0, p.line, 1.0);
                self.text("更新内容", panel.x + 12.0, panel.y + 12.0, panel_w - 24.0, Font::Small12, p.ink3, Align::Left);
                let body_y = panel.y + 12.0 + 16.0 + 8.0;
                self.push_clip(Rect::new(panel.x + 12.0, body_y, ntw, nh));
                self.text_box(notes, panel.x + 12.0, body_y, ntw, nh + 20.0, Font::Body14Wrap, p.ink2, Align::Left);
                self.pop_clip();
            }
            y += card_h;
        }
        y
    }

    fn toast(&mut self) {
        let Some(error) = self.view.error.filter(|e| !e.is_empty()) else {
            return;
        };
        let p = self.pal;
        let max_w = (self.width - 32.0).min(560.0).max(120.0);
        let close_w = 22.0;
        let text_max = (max_w - 2.0 - 24.0 - 8.0 - close_w).max(40.0);
        let lines = wrapped_lines(error, 12.0, text_max);
        let text_w = text_width(error, 12.0).min(text_max);
        let panel_w = (text_w + 2.0 + 24.0 + 8.0 + close_w).max(120.0).min(max_w);
        let text_area = panel_w - 2.0 - 24.0 - 8.0 - close_w;
        let lines = wrapped_lines(error, 12.0, text_area).max(if lines > 0 { 1 } else { 1 });
        let panel_h = lines as f32 * 16.0 + 16.0 + 2.0;
        let rect = Rect::new((self.width - panel_w) / 2.0, self.height - 16.0 - panel_h, panel_w, panel_h);
        self.fill_round(rect, 12.0, p.danger_wash);
        self.stroke_round(rect, 12.0, p.danger_line, 1.0);
        self.text_box(error, rect.x + 13.0, rect.y + 9.0, text_area, panel_h - 18.0, Font::Small12Wrap, p.danger, Align::Left);
        let close = Rect::new(rect.right() - 12.0 - close_w, rect.y + 8.0, close_w, 18.0);
        let hot = self.hot(&Action::ToastClose);
        self.text("×", close.x, close.y - 2.0, close.w, Font::Body14, p.danger.with_alpha(if hot { 1.0 } else { 0.7 }), Align::Center);
        self.hit(close, Action::ToastClose);
    }

    fn modal(&mut self) {
        let Some(confirm) = self.view.confirm else {
            return;
        };
        let p = self.pal;
        self.fill_rect(Rect::new(0.0, 0.0, self.width, self.height), p.mask);
        let w = (self.width - 48.0).min(400.0).max(0.0);
        let text_w = (w - 48.0).max(20.0);
        let msg_lines = wrapped_lines(&confirm.message, 14.0, text_w);
        let h = 24.0 + 24.0 + 8.0 + msg_lines as f32 * 20.0 + 24.0 + 32.0 + 24.0;
        let rect = Rect::new((self.width - w) / 2.0, (self.height - h) / 2.0, w, h);
        self.fill_round(rect, 12.0, p.card);
        self.stroke_round(rect, 12.0, p.line, 1.0);
        let x = rect.x + 24.0;
        let mut y = rect.y + 24.0;
        self.text(&confirm.title, x, y, text_w, Font::Heading18, p.ink, Align::Left);
        y += 24.0 + 8.0;
        self.text_box(&confirm.message, x, y, text_w, msg_lines as f32 * 20.0, Font::Body14Wrap, p.ink2, Align::Left);
        y += msg_lines as f32 * 20.0 + 24.0;
        let confirm_w = text_width(&confirm.confirm_text, 14.0) + 24.0 + 2.0;
        let cancel_w = text_width("取消", 14.0) + 24.0 + 2.0;
        let confirm_rect = Rect::new(rect.right() - 24.0 - confirm_w, y, confirm_w, 32.0);
        let cancel_rect = Rect::new(confirm_rect.x - 8.0 - cancel_w, y, cancel_w, 32.0);
        // 确认框打开时，底下的控件一律不再接收点击。
        self.hits.clear();
        self.hit(Rect::new(0.0, 0.0, self.width, self.height), Action::Noop);
        let hot_cancel = self.hot(&Action::ModalCancel);
        self.fill_round(cancel_rect, 6.0, if hot_cancel { p.btn_hover } else { p.card });
        self.stroke_round(cancel_rect, 6.0, p.line_strong, 1.0);
        self.text("取消", cancel_rect.x, cancel_rect.y + 6.0, cancel_rect.w, Font::Body14, p.ink, Align::Center);
        self.hit(cancel_rect, Action::ModalCancel);
        let hot_confirm = self.hot(&Action::ModalConfirm);
        self.fill_round(confirm_rect, 6.0, if hot_confirm { p.accent_hover } else { p.accent });
        self.text(&confirm.confirm_text, confirm_rect.x, confirm_rect.y + 6.0, confirm_rect.w, Font::Body14, Color::rgb(0xFFFFFF), Align::Center);
        self.hit(confirm_rect, Action::ModalConfirm);
    }

    fn icon_section(&mut self, id: SectionId, x: f32, y: f32, size: f32, color: Color) {
        let s = size / 16.0;
        let px = |v: f32| x + v * s;
        let py = |v: f32| y + v * s;
        let sw = 1.5 * s;
        match id {
            SectionId::Taskbar => {
                self.stroke_round(Rect::new(px(1.8), py(3.2), 12.4 * s, 9.6 * s), 2.2 * s, color, sw);
                self.line(px(4.4), py(10.2), px(7.0), py(10.2), sw, color);
                self.line(px(8.6), py(10.2), px(11.6), py(10.2), sw, color);
            }
            SectionId::Color => {
                let mut pts = vec![(px(8.0), py(2.2))];
                for i in 0..=18 {
                    let a = (i as f32 / 18.0) * std::f32::consts::PI;
                    pts.push((px(8.0 + 3.6 * a.cos()), py(8.0 + 3.6 * a.sin())));
                }
                pts.push((px(8.0), py(2.2)));
                // 右侧从顶部下行到圆弧起点
                let mut right = vec![(px(8.0), py(2.2)), (px(9.8), py(4.4)), (px(11.2), py(6.4)), (px(11.6), py(8.0))];
                right.extend(pts.iter().skip(1).copied());
                right.push((px(5.4), py(6.2)));
                right.push((px(8.0), py(2.2)));
                self.polyline(right, false, sw, color);
                self.line(px(6.5), py(8.8), px(7.2), py(9.9), 1.3 * s, color);
            }
            SectionId::App => {
                self.line(px(2.4), py(5.2), px(13.6), py(5.2), sw, color);
                self.line(px(2.4), py(10.8), px(13.6), py(10.8), sw, color);
                self.circle(px(6.0), py(5.2), 1.5 * s, color);
                self.circle(px(10.4), py(10.8), 1.5 * s, color);
            }
            SectionId::About => {
                self.circle_stroke(px(8.0), py(8.0), 5.8 * s, sw, color);
                self.line(px(8.0), py(7.4), px(8.0), py(10.8), sw, color);
                self.circle(px(8.0), py(5.3), 0.85 * s, color);
            }
            SectionId::Appearance => {
                self.circle_stroke(px(8.0), py(8.0), 5.4 * s, sw, color);
                self.circle(px(6.1), py(6.3), 0.8 * s, color);
                self.circle(px(9.2), py(5.6), 0.8 * s, color);
                self.fill_round(Rect::new(px(8.4), py(11.5), 3.8 * s, 2.0 * s), 1.0 * s, self.pal.rail);
            }
        }
    }

    fn icon_back(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let s = size / 16.0;
        let sw = 1.5 * s;
        self.polyline(
            vec![(x + 9.8 * s, y + 3.6 * s), (x + 5.4 * s, y + 8.0 * s), (x + 9.8 * s, y + 12.4 * s)],
            false,
            sw,
            color,
        );
    }

    fn icon_search(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let s = size / 16.0;
        let sw = 1.5 * s;
        self.circle_stroke(x + 7.1 * s, y + 7.1 * s, 3.9 * s, sw, color);
        self.line(x + 10.1 * s, y + 10.1 * s, x + 13.2 * s, y + 13.2 * s, sw, color);
    }

    fn icon_gear(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let s = size / 24.0;
        let sw = 1.8 * s;
        self.circle_stroke(x + 12.0 * s, y + 12.0 * s, 3.0 * s, sw, color);
        let mut pts = Vec::new();
        for i in 0..=24 {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            let r = if i % 3 == 0 { 8.6 } else { 7.0 };
            pts.push((x + (12.0 + r * a.cos()) * s, y + (12.0 + r * a.sin()) * s));
        }
        self.polyline(pts, false, sw * 0.85, color);
    }
}

fn main_text_height(label: Option<&str>, hint: Option<&str>, reason: Option<&str>) -> f32 {
    let mut h = 0.0;
    if label.is_some() {
        h += 20.0;
    }
    if hint.is_some_and(|s| !s.is_empty()) {
        h += 4.0 + 16.0;
    }
    if reason.is_some_and(|s| !s.is_empty()) {
        h += 4.0 + 16.0;
    }
    h
}

fn toggle_row_height(toggle: &Toggle) -> f32 {
    let main_h = main_text_height(
        Some(&toggle.label),
        toggle.hint.as_deref(),
        if !toggle.available { toggle.unavailable_reason.as_deref() } else { None },
    );
    12.0 + main_h.max(23.0) + 12.0
}

fn field_metrics(field: &Field) -> (f32, f32, bool) {
    let label = if field.hide_label { None } else { Some(field.label.as_str()) };
    let reason = if !field.available { field.unavailable_reason.as_deref() } else { None };
    let main_h = main_text_height(label, field.hint.as_deref(), reason);
    match &field.control {
        Control::Number { .. } => (main_h, 18.0, false),
        Control::Color { .. } => (main_h, 26.0, false),
        Control::Choice { .. } => (main_h, if field.id.as_str() == ACCENT_ID { 26.0 } else { 28.0 }, false),
        Control::Segmented { .. } => (main_h, 30.0, false),
        Control::Tiles { .. } => (main_h, 88.0, true),
        Control::Path { .. } => (main_h, 32.0, true),
    }
}

fn field_row_height(model: &Model, field: &Field) -> f32 {
    let _ = model;
    let (main_h, ctl_h, two_line) = field_metrics(field);
    if two_line {
        12.0 + main_h + 8.0 + ctl_h + 12.0
    } else {
        12.0 + main_h.max(ctl_h) + 12.0
    }
}

fn choice_width(options: &[crate::field::ChoiceOption]) -> f32 {
    let max = options
        .iter()
        .map(|o| text_width(&o.label, 14.0))
        .fold(0.0f32, f32::max);
    (max + 32.0).max(140.0)
}

fn segmented_width(options: &[crate::field::ChoiceOption]) -> f32 {
    let items: f32 = options.iter().map(|o| text_width(&o.label, 12.0) + 20.0).sum();
    let gaps = options.len().saturating_sub(1) as f32 * 2.0;
    items + gaps + 4.0 + 2.0
}

fn control_width(field: &Field) -> f32 {
    match &field.control {
        Control::Number { .. } => 168.0,
        Control::Color { .. } => 44.0,
        Control::Choice { options, .. } => {
            if field.id.as_str() == ACCENT_ID {
                options.len() as f32 * 44.0 + options.len().saturating_sub(1) as f32 * 8.0
            } else {
                choice_width(options)
            }
        }
        Control::Segmented { options, .. } => segmented_width(options),
        Control::Tiles { .. } | Control::Path { .. } => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::{ChoiceOption, Field};
    use crate::model::{assemble, Capabilities, ColorPair, Group, ProductInfo, SectionContent};

    fn model() -> Model {
        let groups = vec![Group::new(
            "g",
            "卡片",
            vec![
                Row::Toggle(
                    Toggle::new(ItemId::new("merge"), "合并任务栏图标", false)
                        .with_hint("打开后同一程序折叠成一个图标。"),
                ),
                Row::Field(
                    Field::number(ItemId::new("interval"), "采样间隔", 500, 200, 5000, 100, "ms")
                        .with_scale(1000, 1)
                        .enabled_when("merge"),
                ),
                Row::Field(
                    Field::segmented(
                        ItemId::new("mode"),
                        "判定粒度",
                        "global",
                        vec![ChoiceOption::new("per-region", "分区独立"), ChoiceOption::new("global", "全局")],
                    )
                    .with_hint("说明"),
                ),
                Row::Colors(ColorPair::new(
                    "clock",
                    "时间",
                    Field::color(ItemId::new("clock-dark"), "暗底", 0xFFF2F2F2),
                    Field::color(ItemId::new("clock-light"), "亮底", 0xFF1A1A1A),
                )),
                Row::Field(Field::tiles(
                    ItemId::new(THEME_ID),
                    "主题",
                    "follow",
                    vec![
                        ChoiceOption::new("follow", "跟随系统"),
                        ChoiceOption::new("light", "浅色模式"),
                        ChoiceOption::new("dark", "深色模式"),
                        ChoiceOption::new("custom", "自定义"),
                    ],
                ).with_hidden_label().with_hint("只影响本窗口。")),
                Row::Field(Field::path(ItemId::new("app.data-dir"), "数据目录", r"C:\Data").with_hint("说明")),
            ],
        )];
        assemble(
            ProductInfo { name: String::from("栏匠 BarWright"), version: String::from("1.13.5"), data_dir: String::from(r"C:\Data") },
            Capabilities { taskbar: true, color: true, appearance: true, app: true, about: true },
            vec![
                SectionContent::new(SectionId::Taskbar, groups.clone()),
                SectionContent::new(SectionId::Color, vec![]),
                SectionContent::new(
                    SectionId::App,
                    vec![Group::new(
                        "app-test",
                        "关闭",
                        vec![Row::Field(Field::choice(
                            ItemId::new("app.close-action"),
                            "关闭窗口时",
                            "hide",
                            vec![
                                ChoiceOption::new("hide", "隐藏到托盘"),
                                ChoiceOption::new("quit", "退出程序"),
                            ],
                        ))],
                    )],
                ),
                SectionContent::new(SectionId::Appearance, vec![]),
            ],
        )
        .with_theme("follow")
    }

    fn view<'a>(m: &'a Model) -> View<'a> {
        View {
            model: m,
            update: None,
            page: Page::Main,
            active: None,
            query: "",
            scroll: 0.0,
            confirm: None,
            error: None,
            update_busy: false,
            hot: None,
            drag: None,
            width: 880.0,
            height: 620.0,
            system_dark: false,
            maximized: false,
        }
    }

    fn hit_at(frame: &Frame, x: f32, y: f32) -> Option<&Action> {
        frame.hits.iter().rev().find(|h| h.contains(x, y)).map(|h| &h.action)
    }

    #[test]
    fn titlebar_controls_hit_zones() {
        let m = model();
        let frame = build(&view(&m));
        assert_eq!(hit_at(&frame, 880.0 - 20.0, 20.0), Some(&Action::Close));
        assert_eq!(hit_at(&frame, 880.0 - 70.0, 20.0), Some(&Action::Maximize));
        assert_eq!(hit_at(&frame, 880.0 - 120.0, 20.0), Some(&Action::Minimize));
    }

    #[test]
    fn settings_entry_switches_page() {
        let m = model();
        let frame = build(&view(&m));
        let entry = frame
            .hits
            .iter()
            .find(|h| h.action == Action::OpenSettings)
            .expect("主页面左下角应有设置入口");
        assert_eq!(entry.rect.w, 153.0, "设置按钮宽度按轨道内边距计算");
        assert!(hit_at(&frame, entry.rect.x + 10.0, entry.rect.y + 10.0) == Some(&Action::OpenSettings));
    }

    #[test]
    fn linked_disabled_field_has_no_hit() {
        let m = model();
        let frame = build(&view(&m));
        // merge 默认关 → 采样间隔滑块被联动禁用，不应生成滑块命中区。
        assert!(
            !frame.hits.iter().any(|h| matches!(&h.action, Action::Slider(id) if id == "interval")),
            "总开关关闭时滑块不可操作"
        );
    }

    #[test]
    fn enabled_toggle_emits_target_value() {
        let m = model();
        let frame = build(&view(&m));
        assert!(frame.hits.iter().any(|h| matches!(&h.action, Action::Toggle { id, on: true } if id == "merge")));
    }

    #[test]
    fn close_action_quit_is_normal_choice() {
        let m = model();
        let mut v = view(&m);
        v.page = Page::Settings;
        let frame = build(&v);
        assert!(frame.hits.iter().any(|h| matches!(&h.action, Action::Dropdown(id) if id == "app.close-action")));
    }

    #[test]
    fn scroll_max_grows_with_content_and_hits_are_clipped() {
        let m = model();
        let frame = build(&view(&m));
        assert!(frame.scroll_max > 0.0, "内容超过窗口高度应可滚动");
        let content = Rect::new(RAIL_W, TITLEBAR_H, 880.0 - RAIL_W, 620.0 - TITLEBAR_H);
        for hit in &frame.hits {
            if hit.rect.x >= RAIL_W && hit.rect.y >= TITLEBAR_H - 0.01 {
                assert!(content.intersect(hit.rect).is_some(), "内容命中区必须在视口内");
            }
        }
    }

    #[test]
    fn scroll_moves_hits_and_clips() {
        let m = model();
        let mut v = view(&m);
        v.scroll = 60.0;
        let frame = build(&v);
        let content = Rect::new(RAIL_W, TITLEBAR_H, 880.0 - RAIL_W, 620.0 - TITLEBAR_H);
        for hit in &frame.hits {
            if hit.rect.x >= RAIL_W && hit.rect.y >= TITLEBAR_H - 0.01 {
                assert!(hit.rect.y >= TITLEBAR_H - 0.01, "滚动后命中区被视口裁剪");
                assert!(content.intersect(hit.rect).is_some());
            }
        }
    }

    #[test]
    fn confirm_modal_blocks_background_hits() {
        let m = model();
        let confirm = Confirm {
            title: String::from("恢复默认？"),
            message: String::from("只重置这一节。"),
            confirm_text: String::from("恢复默认"),
            action: ConfirmAction::ResetSection(SectionId::Taskbar),
        };
        let mut v = view(&m);
        v.confirm = Some(&confirm);
        let frame = build(&v);
        assert!(!frame.hits.iter().any(|h| matches!(h.action, Action::Toggle { .. })));
        assert!(frame.hits.iter().any(|h| h.action == Action::ModalConfirm));
        assert!(frame.hits.iter().any(|h| h.action == Action::ModalCancel));
        assert_eq!(hit_at(&frame, 20.0, 20.0), Some(&Action::Noop));
    }

    #[test]
    fn settings_search_filters_sections_and_clears_hits() {
        let m = model();
        let mut v = view(&m);
        v.page = Page::Settings;
        v.query = "不存在的词";
        let frame = build(&v);
        assert!(frame.hits.iter().any(|h| matches!(h.action, Action::BackMain)));
        assert!(frame.hit_contains_text(&frame.cmds, "没有匹配的设置。"));
        let mut v = view(&m);
        v.page = Page::Settings;
        v.query = "关闭窗口";
        let frame = build(&v);
        assert!(frame.hit_contains_text(&frame.cmds, "关闭窗口时"));
        assert!(frame.hits.iter().any(|h| h.action == Action::Dropdown(String::from("app.close-action"))));
    }

    #[test]
    fn theme_and_search_and_accents_reflect_model() {
        let mut m = model();
        m = m.with_theme("custom").with_accent("pink");
        let frame = build(&view(&m));
        assert_eq!(frame.palette.bg, Color::rgb(0xFDF4F8));
        assert_eq!(frame.palette.accent, Color::rgb(0xD6336C));
    }

    impl Frame {
        fn hit_contains_text(&self, cmds: &[Cmd], needle: &str) -> bool {
            let _ = self;
            cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text.contains(needle)))
        }
    }
}
