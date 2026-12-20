//! One file pane: what it shows (Xbins, an FTP server or a local folder),
//! its listing, selection and filter, and how it draws.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, Id, Layout, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, TextureHandle, UiBuilder, vec2,
};
use larnax_core::engine::{Remote, ServerId};
use larnax_core::fatx;
use larnax_core::ftp::{Entry, EntryKind};
use larnax_core::xbe::XbeInfo;
use serde::{Deserialize, Serialize};

use crate::rain::{self, MotionPolicy, Rain};
use crate::theme;

pub const ROW_H: f32 = 22.0;
/// A program icon's size in a row, and in its tooltip.
const ICON_ROW: f32 = 16.0;
const ICON_TIP: f32 = 96.0;
const DECODE_SECS: f64 = 0.35;
const FALL_SECS: f64 = 0.7;
pub const GLITCH_SECS: f64 = 0.45;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endpoint {
    Xbins,
    Local,
    Ftp(ServerId),
}

impl Endpoint {
    /// The remote this endpoint is, if it isn't this computer.
    pub fn remote(&self) -> Option<Remote> {
        match self {
            Endpoint::Xbins => Some(Remote::Xbins),
            Endpoint::Ftp(id) => Some(Remote::Ftp(id.clone())),
            Endpoint::Local => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Row {
    pub fn from_entry(e: &Entry) -> Option<Self> {
        (e.kind != EntryKind::Symlink).then(|| Row {
            name: e.name.clone(),
            is_dir: e.kind == EntryKind::Dir,
            size: e.size,
            modified: e.modified,
        })
    }
}

/// A line in the pane: the `..` line, or a row of the listing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Up,
    Row(usize),
}

pub enum PaneAction {
    Focus,
    Open(Item),
    SetEndpoint(Endpoint),
    PickFolder,
    AddServer,
    ManageServers,
}

pub struct Pane {
    pub endpoint: Endpoint,
    pub xbins_path: String,
    /// `None` is the list of drives (Windows) or `/` elsewhere.
    pub local_path: Option<PathBuf>,
    /// The folder last shown on each FTP server.
    pub ftp_paths: HashMap<ServerId, String>,
    pub rows: Vec<Row>,
    pub selected: usize,
    pub marked: HashSet<String>,
    pub filter: String,
    /// The remote folder being listed, while we wait.
    pub loading: Option<String>,
    pub error: Option<String>,
    pub listed_at: Option<Instant>,
    /// Select this name once the listing arrives (the folder we came up from).
    pub pending_select: Option<String>,
    pub focus_filter: bool,
    pub scroll_to_selected: bool,
    /// The other pane is an Xbox: names it can't take as they are are
    /// flagged here (the server's name, for the tooltip).
    pub fatx_target: Option<String>,
    /// Program titles read from XBEs, by row name: a folder's
    /// `default.xbe`, or the `.xbe` file itself.
    pub titles: HashMap<String, XbeInfo>,
    /// Program icons (XBE title images), by row name like `titles`.
    pub icons: HashMap<String, ProgramIcon>,
    /// Bytes free on the Xbox drive this folder is on, when known.
    pub free_space: Option<u64>,
    decode_start: f64,
    glitch_until: f64,
    /// Names deleted a moment ago, still falling away: (name, start time).
    dying: Vec<(String, f64)>,
    scroll_offset: f32,
    view_h: f32,
    rain: Rain,
}

impl Pane {
    pub fn new(
        endpoint: Endpoint,
        xbins_path: String,
        local_path: Option<PathBuf>,
        ftp_paths: HashMap<ServerId, String>,
    ) -> Self {
        Self {
            endpoint,
            xbins_path,
            local_path,
            ftp_paths,
            rows: Vec::new(),
            selected: 0,
            marked: HashSet::new(),
            filter: String::new(),
            loading: None,
            error: None,
            listed_at: None,
            pending_select: None,
            focus_filter: false,
            scroll_to_selected: false,
            fatx_target: None,
            titles: HashMap::new(),
            icons: HashMap::new(),
            free_space: None,
            decode_start: f64::NEG_INFINITY,
            glitch_until: f64::NEG_INFINITY,
            dying: Vec::new(),
            scroll_offset: 0.0,
            view_h: 0.0,
            rain: Rain::new(14.0),
        }
    }

    pub fn at_root(&self) -> bool {
        match &self.endpoint {
            Endpoint::Local => self.local_path.is_none(),
            _ => self.remote_path() == "/",
        }
    }

    /// The folder shown on Xbins or the FTP server ("/" for a local pane).
    pub fn remote_path(&self) -> String {
        match &self.endpoint {
            Endpoint::Xbins => self.xbins_path.clone(),
            Endpoint::Ftp(id) => self
                .ftp_paths
                .get(id)
                .cloned()
                .unwrap_or_else(|| "/".into()),
            Endpoint::Local => "/".into(),
        }
    }

    pub fn set_remote_path(&mut self, path: String) {
        match &self.endpoint {
            Endpoint::Xbins => self.xbins_path = path,
            Endpoint::Ftp(id) => {
                self.ftp_paths.insert(id.clone(), path);
            }
            Endpoint::Local => {}
        }
    }

    pub fn path_label(&self) -> String {
        match &self.endpoint {
            Endpoint::Xbins | Endpoint::Ftp(_) => self.remote_path(),
            Endpoint::Local => match &self.local_path {
                Some(p) => p.display().to_string(),
                None if cfg!(windows) => t!("pane-this-pc"),
                None => "/".into(),
            },
        }
    }

    /// The local folder shown, if this pane shows one.
    pub fn local_dir(&self) -> Option<PathBuf> {
        match self.endpoint {
            Endpoint::Xbins | Endpoint::Ftp(_) => None,
            Endpoint::Local => match &self.local_path {
                Some(p) => Some(p.clone()),
                None if cfg!(windows) => None,
                None => Some(PathBuf::from("/")),
            },
        }
    }

    /// The lines shown, after the filter.
    pub fn visible(&self) -> Vec<Item> {
        let needle = self.filter.to_lowercase();
        let mut items = Vec::with_capacity(self.rows.len() + 1);
        if !self.at_root() {
            items.push(Item::Up);
        }
        items.extend(
            self.rows
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    needle.is_empty()
                        || r.name.to_lowercase().contains(&needle)
                        || self
                            .titles
                            .get(&r.name)
                            .is_some_and(|t| t.title.to_lowercase().contains(&needle))
                })
                .map(|(i, _)| Item::Row(i)),
        );
        items
    }

    pub fn selected_item(&self) -> Option<Item> {
        self.visible().get(self.selected).copied()
    }

    /// The rows F5/F8 act on: the marked ones, else the selected one.
    pub fn targets(&self) -> Vec<Row> {
        if !self.marked.is_empty() {
            return self
                .rows
                .iter()
                .filter(|r| self.marked.contains(&r.name))
                .cloned()
                .collect();
        }
        match self.selected_item() {
            Some(Item::Row(i)) => vec![self.rows[i].clone()],
            _ => Vec::new(),
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let n = self.visible().len();
        if n == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as isize + delta).clamp(0, n as isize - 1) as usize;
        self.scroll_to_selected = true;
    }

    pub fn page_rows(&self) -> isize {
        ((self.view_h / ROW_H) as isize - 1).max(1)
    }

    pub fn toggle_mark(&mut self) {
        if let Some(Item::Row(i)) = self.selected_item() {
            let name = self.rows[i].name.clone();
            if !self.marked.remove(&name) {
                self.marked.insert(name);
            }
        }
        self.move_selection(1);
    }

    /// Puts a fresh listing in place.
    pub fn set_rows(&mut self, mut rows: Vec<Row>, now: f64) {
        sort_rows(&mut rows);
        self.rows = rows;
        self.titles.clear();
        self.icons.clear();
        self.marked
            .retain(|m| self.rows.iter().any(|r| &r.name == m));
        self.loading = None;
        self.error = None;
        self.listed_at = Some(Instant::now());
        self.decode_start = now;
        self.selected = 0;
        if let Some(name) = self.pending_select.take() {
            let vis = self.visible();
            if let Some(pos) = vis
                .iter()
                .position(|it| matches!(it, Item::Row(i) if self.rows[*i].name == name))
            {
                self.selected = pos;
            }
        }
        self.scroll_offset = 0.0;
        self.scroll_to_selected = true;
    }

    pub fn fail(&mut self, error: String, now: f64) {
        self.loading = None;
        self.pending_select = None;
        self.error = Some(error);
        self.glitch(now);
    }

    pub fn glitch(&mut self, now: f64) {
        self.glitch_until = now + GLITCH_SECS;
    }

    pub fn start_fall(&mut self, name: String, now: f64) {
        self.dying.push((name, now));
    }

    /// True while something in the pane is moving.
    pub fn animating(&self, now: f64) -> bool {
        self.loading.is_some()
            || now - self.decode_start < DECODE_SECS + 1.0
            || now < self.glitch_until
            || !self.dying.is_empty()
    }

    /// Drops the names that have finished falling; true if any did.
    pub fn finish_falls(&mut self, now: f64) -> bool {
        let before = self.dying.len();
        self.dying.retain(|(_, t)| now - t < FALL_SECS);
        before != self.dying.len()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        id: usize,
        rect: Rect,
        active: bool,
        menu: &EndpointMenu,
        motion: &MotionPolicy,
        now: f64,
        dt: f32,
        actions: &mut Vec<PaneAction>,
    ) {
        let glitching = now < self.glitch_until;
        let rect = if glitching && motion.effects {
            rect.translate(vec2(fastrand::f32() * 6.0 - 3.0, 0.0))
        } else {
            rect
        };
        let border = if glitching {
            theme::p().amber
        } else if active {
            theme::p().green
        } else {
            theme::p().line
        };
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, theme::p().panel);

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 40.0));
        let head = Rect::from_min_size(bar.left_bottom(), vec2(rect.width(), 24.0));
        let foot = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 26.0), rect.max);
        let list = Rect::from_min_max(head.left_bottom(), foot.right_top());

        // A click anywhere in the pane makes it the active one.
        let bg = ui.interact(rect, Id::unique(("pane-bg", id)), Sense::click());
        if bg.clicked() {
            actions.push(PaneAction::Focus);
        }

        // Top bar: endpoint, path, filter.
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(bar.shrink2(vec2(10.0, 7.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let label = format!("[ {} ▾ ]", menu.label(&self.endpoint));
                ui.menu_button(egui::RichText::new(label).color(theme::p().bright), |ui| {
                    let mut choices = vec![
                        (Endpoint::Xbins, "XBINS".to_string()),
                        (Endpoint::Local, t!("pane-local")),
                    ];
                    choices.extend(
                        menu.servers
                            .iter()
                            .map(|(id, name)| (Endpoint::Ftp(id.clone()), name.to_uppercase())),
                    );
                    for (e, name) in choices {
                        if ui.button(name).clicked() {
                            actions.push(PaneAction::SetEndpoint(e));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button(t!("pane-add-server")).clicked() {
                        actions.push(PaneAction::AddServer);
                        ui.close();
                    }
                    if !menu.servers.is_empty() && ui.button(t!("pane-manage-servers")).clicked() {
                        actions.push(PaneAction::ManageServers);
                        ui.close();
                    }
                });
                if self.endpoint == Endpoint::Local
                    && ui
                        .button("…")
                        .on_hover_text(t!("pane-choose-folder"))
                        .clicked()
                {
                    actions.push(PaneAction::PickFolder);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let edit = TextEdit::singleline(&mut self.filter)
                        .id(Id::unique(("filter", id)))
                        .hint_text(egui::RichText::new(t!("pane-filter")).color(theme::p().dim))
                        .desired_width(120.0)
                        .text_color(theme::p().green);
                    let r = ui.add(edit);
                    if self.focus_filter {
                        r.request_focus();
                        self.focus_filter = false;
                    }
                    if r.changed() {
                        self.selected = 0;
                        self.scroll_to_selected = true;
                    }
                    if r.has_focus() {
                        actions.push(PaneAction::Focus);
                    }
                    // The path fills the space left, start-aligned; a long one
                    // keeps its end (the part that matters) and loses its start.
                    let space = ui.available_rect_before_wrap();
                    let font = theme::font(13.0);
                    let mut text = self.path_label();
                    let fits = |t: &str| {
                        ui.painter()
                            .layout_no_wrap(t.to_string(), font.clone(), theme::p().mid)
                            .size()
                            .x
                            <= space.width() - 12.0
                    };
                    if !fits(&text) {
                        let chars: Vec<char> = text.chars().collect();
                        let mut start = 1;
                        while start < chars.len() {
                            let candidate: String = std::iter::once('…')
                                .chain(chars[start..].iter().copied())
                                .collect();
                            if fits(&candidate) {
                                text = candidate;
                                break;
                            }
                            start += 1;
                        }
                    }
                    ui.painter().with_clip_rect(space).text(
                        Pos2::new(space.left() + 4.0, space.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        font,
                        theme::p().mid,
                    );
                });
            },
        );
        painter.hline(
            bar.x_range(),
            bar.bottom(),
            Stroke::new(1.0, theme::p().line),
        );

        // Column header.
        let cols = Columns::new(head);
        let small = theme::font(11.0);
        painter.text(
            Pos2::new(cols.name.left(), head.center().y),
            Align2::LEFT_CENTER,
            format!("{} ▲", t!("pane-col-name")),
            small.clone(),
            theme::p().dim,
        );
        painter.text(
            Pos2::new(cols.size.right(), head.center().y),
            Align2::RIGHT_CENTER,
            t!("pane-col-size"),
            small.clone(),
            theme::p().dim,
        );
        painter.text(
            Pos2::new(cols.date.left(), head.center().y),
            Align2::LEFT_CENTER,
            t!("pane-col-date"),
            small,
            theme::p().dim,
        );
        painter.hline(
            head.x_range(),
            head.bottom(),
            Stroke::new(1.0, theme::p().line),
        );

        // The listing, or rain while it loads.
        if let Some(path) = &self.loading {
            if motion.rain {
                if motion.animate {
                    self.rain.step(list, dt, 1.0);
                }
                self.rain.paint(&painter, list, 0.55 * motion.strength);
            }
            let msg = t!("pane-listing", path = path.clone());
            let t = ((now % 1.2) / 1.2) as f32;
            let text = if motion.effects {
                rain::decode(&msg, t * 1.6)
            } else {
                msg
            };
            let cursor = if (now * 2.0) as i64 % 2 == 0 {
                "█"
            } else {
                " "
            };
            let r = painter.text(
                list.center(),
                Align2::CENTER_CENTER,
                format!("{text} {cursor}"),
                theme::bold(13.0),
                theme::p().bright,
            );
            painter.rect_filled(r.expand(6.0), 0.0, theme::p().bg.gamma_multiply(0.85));
            painter.text(
                list.center(),
                Align2::CENTER_CENTER,
                format!("{text} {cursor}"),
                theme::bold(13.0),
                theme::p().bright,
            );
        } else {
            self.show_list(ui, id, list, active, motion, now, actions);
        }

        // Footer.
        painter.hline(
            foot.x_range(),
            foot.top(),
            Stroke::new(1.0, theme::p().line),
        );
        let (text, color) = match &self.error {
            Some(e) => (format!("⚠ {e}"), theme::p().amber),
            None => (self.footer(), theme::p().dim),
        };
        painter.with_clip_rect(foot).text(
            Pos2::new(foot.left() + 12.0, foot.center().y),
            Align2::LEFT_CENTER,
            text,
            theme::font(12.0),
            color,
        );
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, border), StrokeKind::Inside);
    }

    fn footer(&self) -> String {
        let n = self.rows.len();
        let mut s = t!("pane-items", n = n);
        if !self.marked.is_empty() {
            s += &format!(" · {}", t!("pane-marked", n = self.marked.len()));
        }
        if !self.filter.is_empty() {
            s += &format!(" · {}", t!("pane-shown", n = self.visible().len()));
        }
        match self.endpoint {
            Endpoint::Ftp(_) => {}
            Endpoint::Xbins => {
                s += &format!(" · {}", t!("pane-read-only"));
                if let Some(at) = self.listed_at {
                    let secs = at.elapsed().as_secs();
                    let listed = if secs < 60 {
                        t!("pane-listed-now")
                    } else if secs < 3600 {
                        let minutes: u64 = secs / 60;
                        t!("pane-listed-ago", minutes = minutes)
                    } else if secs < 2 * 86_400 {
                        let hours: u64 = secs / 3600;
                        t!("pane-listed-hours", hours = hours)
                    } else {
                        let days: u64 = secs / 86_400;
                        t!("pane-listed-days", days = days)
                    };
                    s += &format!(" · {listed}");
                }
            }
            Endpoint::Local => {}
        }
        if let Some(free) = self.free_space {
            s += &format!(" · {}", crate::goto::free_label(free));
        }
        s
    }

    #[allow(clippy::too_many_arguments)]
    fn show_list(
        &mut self,
        ui: &mut egui::Ui,
        id: usize,
        list: Rect,
        active: bool,
        motion: &MotionPolicy,
        now: f64,
        actions: &mut Vec<PaneAction>,
    ) {
        let items = self.visible();
        if self.selected >= items.len() {
            self.selected = items.len().saturating_sub(1);
        }
        let mut area = ScrollArea::vertical()
            .id_salt(("list", id))
            .auto_shrink([false, false]);
        if self.scroll_to_selected {
            self.scroll_to_selected = false;
            let top = self.selected as f32 * ROW_H;
            let view_h = list.height() - 8.0;
            let mut off = self.scroll_offset;
            if top < off {
                off = top;
            } else if top + ROW_H > off + view_h {
                off = top + ROW_H - view_h;
            }
            area = area.vertical_scroll_offset(off.max(0.0));
        }
        let decode_t = now - self.decode_start;
        let mut child = ui.new_child(UiBuilder::new().max_rect(list.shrink2(vec2(0.0, 4.0))));
        child.spacing_mut().item_spacing.y = 0.0;
        let out = area.show_rows(&mut child, ROW_H, items.len(), |ui, range| {
            let first = range.start;
            for idx in range {
                let item = items[idx];
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                if resp.clicked() {
                    self.selected = idx;
                    actions.push(PaneAction::Focus);
                }
                if resp.double_clicked() {
                    actions.push(PaneAction::Open(item));
                }
                if let Item::Row(i) = item {
                    let name = &self.rows[i].name;
                    let mut tip = Vec::new();
                    if let Some(t) = self.titles.get(name) {
                        tip.push(t!(
                            "pane-title-id",
                            title = t.title.clone(),
                            id = t.title_id_text()
                        ));
                    }
                    if let Some(target) = &self.fatx_target
                        && let Some(why) = fatx::problem(name)
                    {
                        tip.push(t!(
                            "pane-fatx-becomes",
                            why = why.to_string(),
                            name = fatx::name(name),
                            target = target.clone()
                        ));
                    }
                    if let Some(icon) = self.icons.get(name) {
                        let large = icon.large.id();
                        resp.on_hover_ui(|ui| {
                            ui.image((large, vec2(ICON_TIP, ICON_TIP)));
                            for line in &tip {
                                ui.label(line);
                            }
                        });
                    } else if !tip.is_empty() {
                        resp.on_hover_text(tip.join(
                            "
",
                        ));
                    }
                }
                self.paint_row(
                    ui,
                    rect,
                    item,
                    idx == self.selected,
                    active,
                    motion,
                    {
                        let stagger = (idx - first) as f64 * 0.012;
                        ((decode_t - stagger) / DECODE_SECS) as f32
                    },
                    now,
                );
            }
        });
        self.scroll_offset = out.state.clamped_offset().y;
        self.view_h = out.inner_rect.height();
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        item: Item,
        selected: bool,
        active: bool,
        motion: &MotionPolicy,
        progress: f32,
        now: f64,
    ) {
        let painter = ui.painter();
        let cols = Columns::new(rect);
        let (name, size, date, is_dir) = match item {
            Item::Up => ("../".to_string(), "<UP>".to_string(), String::new(), true),
            Item::Row(i) => {
                let r = &self.rows[i];
                let name = if r.is_dir {
                    format!("{}/", r.name)
                } else {
                    r.name.clone()
                };
                let size = if r.is_dir {
                    "<DIR>".into()
                } else {
                    theme::size(r.size)
                };
                (
                    name,
                    size,
                    r.modified.map(date).unwrap_or_default(),
                    r.is_dir,
                )
            }
        };
        let marked = matches!(item, Item::Row(i) if self.marked.contains(&self.rows[i].name));
        let misfit = self.fatx_target.is_some()
            && matches!(item, Item::Row(i) if fatx::problem(&self.rows[i].name).is_some());
        let (bg, fg) = if selected && active {
            (theme::p().xbox, theme::p().bg)
        } else if selected {
            (theme::p().sel_bg, theme::p().bright)
        } else if marked || misfit {
            (Color32::TRANSPARENT, theme::p().amber)
        } else if is_dir {
            (Color32::TRANSPARENT, theme::p().green)
        } else {
            (Color32::TRANSPARENT, theme::p().mid)
        };
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, 0.0, bg);
        }
        let font = theme::font(13.0);
        let name_pos = Pos2::new(cols.name.left(), rect.center().y - 8.0);

        // A name being deleted falls away instead of being drawn.
        if let Item::Row(i) = item
            && let Some((_, start)) = self.dying.iter().find(|(n, _)| n == &self.rows[i].name)
        {
            let t = ((now - start) / FALL_SECS) as f32;
            rain::paint_fall(painter, name_pos, &name, font, fg, t);
            return;
        }

        let shown = if motion.effects {
            rain::decode(&name, progress)
        } else {
            name
        };
        let prefix = if marked {
            "+"
        } else if misfit {
            "⚠"
        } else {
            " "
        };
        let name_clip = painter.with_clip_rect(cols.name.expand2(vec2(14.0, 0.0)));
        let drawn = name_clip.text(
            Pos2::new(cols.name.left() - 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("{prefix} {shown}"),
            font.clone(),
            fg,
        );
        // The program's icon and title, dimmed, after the name.
        let mut after = drawn.right() + 16.0;
        if let Item::Row(i) = item
            && let Some(icon) = self.icons.get(&self.rows[i].name)
        {
            let at = Rect::from_center_size(
                Pos2::new(after + ICON_ROW / 2.0, rect.center().y),
                vec2(ICON_ROW, ICON_ROW),
            );
            // Fades in with the names decoding.
            let alpha = if motion.effects {
                progress.clamp(0.0, 1.0)
            } else {
                1.0
            };
            name_clip.image(
                icon.small.id(),
                at,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE.gamma_multiply(alpha),
            );
            after = at.right() + 8.0;
        }
        if let Item::Row(i) = item
            && let Some(t) = self.titles.get(&self.rows[i].name)
            && !t.title.is_empty()
        {
            let title = if motion.effects {
                rain::decode(&t.title, progress)
            } else {
                t.title.clone()
            };
            name_clip.text(
                Pos2::new(after, rect.center().y),
                Align2::LEFT_CENTER,
                title,
                font.clone(),
                if selected { fg } else { theme::p().dim },
            );
        }
        painter.text(
            Pos2::new(cols.size.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            size,
            font.clone(),
            fg,
        );
        painter.with_clip_rect(cols.date).text(
            Pos2::new(cols.date.left(), rect.center().y),
            Align2::LEFT_CENTER,
            date,
            font,
            if selected { fg } else { theme::p().dim },
        );
    }
}

/// An XBE's title image as textures: shrunk for rows, full for tooltips.
#[derive(Clone)]
pub struct ProgramIcon {
    pub small: TextureHandle,
    pub large: TextureHandle,
}

impl ProgramIcon {
    pub fn new(ctx: &egui::Context, name: &str, icon: &larnax_core::xbe::Icon) -> Self {
        let texture = |tag: &str, i: &larnax_core::xbe::Icon| {
            ctx.load_texture(
                format!("xbe-icon:{tag}:{name}"),
                egui::ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.rgba),
                egui::TextureOptions::LINEAR,
            )
        };
        // Twice the row size, so linear filtering averages it cleanly.
        let small = larnax_core::xbe::shrink(icon, (ICON_ROW * 2.0) as usize);
        Self {
            small: texture("small", &small),
            large: texture("large", icon),
        }
    }
}

/// Where the name, size and date columns sit in a row.
struct Columns {
    name: Rect,
    size: Rect,
    date: Rect,
}

impl Columns {
    fn new(row: Rect) -> Self {
        let inner = row.shrink2(vec2(12.0, 0.0));
        let date = Rect::from_min_max(Pos2::new(inner.right() - 96.0, inner.top()), inner.max);
        let size = Rect::from_min_max(
            Pos2::new(date.left() - 12.0 - 96.0, inner.top()),
            Pos2::new(date.left() - 12.0, inner.bottom()),
        );
        let name = Rect::from_min_max(
            Pos2::new(inner.left() + 12.0, inner.top()),
            Pos2::new(size.left() - 12.0, inner.bottom()),
        );
        Self { name, size, date }
    }
}

fn date(t: SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%Y-%m-%d").to_string()
}

pub fn sort_rows(rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// The parent of a remote path; `/` stays `/`.
pub fn remote_parent(path: &str) -> (String, Option<String>) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rsplit_once('/') {
        Some((parent, name)) if !name.is_empty() => (
            if parent.is_empty() {
                "/".into()
            } else {
                parent.into()
            },
            Some(name.into()),
        ),
        _ => ("/".into(), None),
    }
}

/// Lists a local folder, or the drives when `dir` is `None` on Windows.
pub fn read_local(dir: Option<&Path>) -> Result<Vec<Row>, String> {
    let Some(dir) = dir else {
        return Ok(drives());
    };
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let Ok(entry) = entry else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        rows.push(Row {
            name: entry.file_name().to_string_lossy().into_owned(),
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        });
    }
    Ok(rows)
}

fn drives() -> Vec<Row> {
    if !cfg!(windows) {
        return read_local(Some(Path::new("/"))).unwrap_or_default();
    }
    // A: and B: are skipped: probing an empty floppy drive can hang.
    ('C'..='Z')
        .filter(|c| Path::new(&format!("{c}:\\")).exists())
        .map(|c| Row {
            name: format!("{c}:"),
            is_dir: true,
            size: 0,
            modified: None,
        })
        .collect()
}

/// The local folder `name` inside `dir` (`None` = drive list).
pub fn local_child(dir: Option<&Path>, name: &str) -> PathBuf {
    match dir {
        Some(d) => d.join(name),
        None if cfg!(windows) => PathBuf::from(format!("{name}\\")),
        None => PathBuf::from("/").join(name),
    }
}

/// The parent of a local folder, and the name to select there.
pub fn local_parent(dir: &Path) -> (Option<PathBuf>, Option<String>) {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .or_else(|| {
            // A drive root: select the drive in the drive list.
            let s = dir.to_string_lossy();
            Some(s.trim_end_matches('\\').to_string())
        });
    (dir.parent().map(Path::to_path_buf), name)
}

/// What the endpoint menu offers: the saved FTP servers, by id and name.
pub struct EndpointMenu {
    pub servers: Vec<(ServerId, String)>,
}

impl EndpointMenu {
    pub fn label(&self, e: &Endpoint) -> String {
        match e {
            Endpoint::Xbins => "XBINS".into(),
            Endpoint::Local => t!("pane-local"),
            Endpoint::Ftp(id) => self
                .servers
                .iter()
                .find(|(i, _)| i == id)
                .map(|(_, n)| n.to_uppercase())
                .unwrap_or_else(|| "FTP?".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_parents() {
        assert_eq!(
            remote_parent("/XBOX/Emulators"),
            ("/XBOX".into(), Some("Emulators".into()))
        );
        assert_eq!(remote_parent("/XBOX/"), ("/".into(), Some("XBOX".into())));
        assert_eq!(remote_parent("/"), ("/".into(), None));
    }

    #[test]
    fn dirs_sort_first() {
        let mut rows = vec![
            Row {
                name: "b.zip".into(),
                is_dir: false,
                size: 1,
                modified: None,
            },
            Row {
                name: "Zed".into(),
                is_dir: true,
                size: 0,
                modified: None,
            },
            Row {
                name: "apps".into(),
                is_dir: true,
                size: 0,
                modified: None,
            },
        ];
        sort_rows(&mut rows);
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["apps", "Zed", "b.zip"]);
    }

    #[cfg(windows)]
    #[test]
    fn drive_root_goes_up_to_drive_list() {
        let (parent, name) = local_parent(Path::new("C:\\"));
        assert_eq!(parent, None);
        assert_eq!(name.as_deref(), Some("C:"));
        assert_eq!(local_child(None, "C:"), PathBuf::from("C:\\"));
    }
}
