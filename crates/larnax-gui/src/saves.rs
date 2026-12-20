//! The saved-games popup (Ctrl+S): the saves on an Xbox and in a library
//! on this computer, side by side, with their games' names and pictures.
//! Copies go through the queue. Reading, copying and deleting are
//! `larnax_core::saves`; this shows them and says what the user picked.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use eframe::egui::{
    self, Color32, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, vec2,
};
use larnax_core::engine::{Loc, Remote, ServerId};
use larnax_core::saves::{Found, Save, SaveRef, Title, Udata, is_title_id};
use larnax_core::xbe::{self, Icon};

use crate::theme;

const ROW_H: f32 = 40.0;
/// Pictures are drawn this many pixels across.
const PIC: f32 = 32.0;
/// Names listed in a confirm dialog before "…and N more".
const LIST_MAX: usize = 8;

/// The two libraries: this computer's on the left, the Xbox's on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Pc,
    Xbox,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Pc, Side::Xbox];

    fn idx(self) -> usize {
        match self {
            Side::Pc => 0,
            Side::Xbox => 1,
        }
    }

    pub fn other(self) -> Side {
        match self {
            Side::Pc => Side::Xbox,
            Side::Xbox => Side::Pc,
        }
    }
}

/// Where a library is at.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// No Xbox to show.
    NoXbox,
    /// Being read: games read so far and in all (0 of 0 while the saves
    /// folder is still being found).
    Loading(usize, usize),
    Ready,
    /// The Xbox has no saves folder yet.
    NoUdata,
    Failed(String),
}

/// One line of a library's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowRef {
    Title(usize),
    Save(usize, usize),
}

/// A save by its game's ID and its own.
pub type SaveKey = (String, String);

fn key(t: &Title, s: &Save) -> SaveKey {
    (t.id.clone(), s.id.clone())
}

/// "Halo 2 · Level 4", for lists of what will change.
fn label(t: &Title, s: &Save) -> String {
    format!("{} · {}", t.name, s.name)
}

/// Games, each followed by its saves.
pub fn flatten(titles: &[Title]) -> Vec<RowRef> {
    let mut rows = Vec::new();
    for (i, t) in titles.iter().enumerate() {
        rows.push(RowRef::Title(i));
        rows.extend((0..t.saves.len()).map(|j| RowRef::Save(i, j)));
    }
    rows
}

pub struct Library {
    pub status: Status,
    pub titles: Vec<Title>,
    rows: Vec<RowRef>,
    pub selected: BTreeSet<SaveKey>,
    /// Where a Shift-click range starts.
    anchor: Option<usize>,
    /// Bumped for every read started; older results are dropped.
    pub generation: u64,
    /// The Xbox's saves folder, once found.
    pub udata: Option<Udata>,
    /// A copy into this library finished: read it again once the queue
    /// has nothing more on its way here.
    pub reload_after_queue: bool,
}

impl Library {
    fn new(status: Status) -> Self {
        Self {
            status,
            titles: Vec::new(),
            rows: Vec::new(),
            selected: BTreeSet::new(),
            anchor: None,
            generation: 0,
            udata: None,
            reload_after_queue: false,
        }
    }

    /// New contents; the selection keeps what is still there.
    pub fn set_titles(&mut self, titles: Vec<Title>) {
        self.rows = flatten(&titles);
        let there: BTreeSet<SaveKey> = titles
            .iter()
            .flat_map(|t| t.saves.iter().map(move |s| key(t, s)))
            .collect();
        self.selected.retain(|k| there.contains(k));
        self.titles = titles;
        self.anchor = None;
    }

    fn save_keys(&self, t: usize) -> Vec<SaveKey> {
        let title = &self.titles[t];
        title.saves.iter().map(|s| key(title, s)).collect()
    }

    /// A click on list row `row`. A game's row picks all its saves; Ctrl
    /// adds or takes away; Shift picks the run from the last click.
    pub fn click(&mut self, row: usize, ctrl: bool, shift: bool) {
        let Some(&r) = self.rows.get(row) else {
            return;
        };
        if shift && let Some(a) = self.anchor.filter(|&a| a < self.rows.len()) {
            if !ctrl {
                self.selected.clear();
            }
            let (lo, hi) = (a.min(row), a.max(row));
            for r in lo..=hi {
                if let RowRef::Save(t, s) = self.rows[r] {
                    let k = key(&self.titles[t], &self.titles[t].saves[s]);
                    self.selected.insert(k);
                }
            }
            return;
        }
        self.anchor = Some(row);
        let keys = match r {
            RowRef::Title(t) => self.save_keys(t),
            RowRef::Save(t, s) => vec![key(&self.titles[t], &self.titles[t].saves[s])],
        };
        if ctrl {
            if keys.iter().all(|k| self.selected.contains(k)) {
                for k in &keys {
                    self.selected.remove(k);
                }
            } else {
                self.selected.extend(keys);
            }
        } else {
            self.selected.clear();
            self.selected.extend(keys);
        }
    }

    /// The selected saves, in list order.
    pub fn chosen(&self) -> Vec<(&Title, &Save)> {
        self.titles
            .iter()
            .flat_map(|t| t.saves.iter().map(move |s| (t, s)))
            .filter(|(t, s)| self.selected.contains(&key(t, s)))
            .collect()
    }

    /// Whether this library has a save with these IDs.
    pub fn has(&self, title: &str, save: &str) -> bool {
        self.titles.iter().any(|t| {
            t.id.eq_ignore_ascii_case(title)
                && t.saves.iter().any(|s| s.id.eq_ignore_ascii_case(save))
        })
    }

    /// Games, saves and bytes in all.
    pub fn totals(&self) -> (usize, usize, u64) {
        let saves = self.titles.iter().map(|t| t.saves.len()).sum();
        let bytes = self
            .titles
            .iter()
            .flat_map(|t| &t.saves)
            .map(|s| s.size)
            .sum();
        (self.titles.len(), saves, bytes)
    }

    /// Ready to take copies: read (or known to be empty).
    pub fn usable(&self) -> bool {
        matches!(self.status, Status::Ready | Status::NoUdata)
    }

    fn loading(&self) -> bool {
        matches!(self.status, Status::Loading(..))
    }
}

/// Copying the selected saves of one library into the other.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyPlan {
    pub to: Side,
    pub items: Vec<SaveRef>,
    /// Saves the target already has (by ID), which the copy replaces.
    pub replace: Vec<String>,
    /// Saves their game marks NO COPY.
    pub no_copy: Vec<String>,
}

impl CopyPlan {
    /// Whether to ask first, rather than just queue it.
    pub fn needs_asking(&self) -> bool {
        !self.replace.is_empty() || !self.no_copy.is_empty()
    }
}

/// Something the user is asked to confirm.
pub enum Confirm {
    Copy(CopyPlan),
    Delete {
        side: Side,
        items: Vec<SaveRef>,
        names: Vec<String>,
    },
    /// Saves found in a folder, to add to the library. `game` is typed in
    /// for those whose game the folder doesn't say.
    Import {
        from: PathBuf,
        found: Vec<Found>,
        game: String,
    },
}

/// What the user asked the popup to do.
pub enum SavesAction {
    Refresh,
    /// Copy the selection on this side to the other.
    Copy(Side),
    Delete(Side),
    AddFromFolder,
    /// Yes to the confirm dialog.
    Go(Confirm),
    Close,
}

/// Whether a queue job's destination is in one of the libraries.
pub fn side_of(loc: &Loc, pc_dir: Option<&Path>, xbox: Option<(&Remote, &str)>) -> Option<Side> {
    match loc {
        Loc::Local(p) => pc_dir.filter(|d| p.starts_with(d)).map(|_| Side::Pc),
        Loc::Remote(at, path) => {
            let (x, udata) = xbox?;
            (at == x && remote_under(path, udata)).then_some(Side::Xbox)
        }
        Loc::Image(..) => None,
    }
}

/// Whether an Xbox path is `dir` or inside it (FATX ignores case).
fn remote_under(path: &str, dir: &str) -> bool {
    let p = path.trim_end_matches('/').to_ascii_lowercase();
    let d = dir.trim_end_matches('/').to_ascii_lowercase();
    p == d || p.starts_with(&format!("{d}/"))
}

/// "2026-12-20 14:03" in local time, or a dash when unknown.
pub fn save_date(t: Option<SystemTime>) -> String {
    match t {
        Some(t) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        }
        None => "—".into(),
    }
}

/// Up to [`LIST_MAX`] names, then how many more.
fn short_list(names: &[String]) -> (Vec<&str>, usize) {
    let shown = names.iter().take(LIST_MAX).map(String::as_str).collect();
    (shown, names.len().saturating_sub(LIST_MAX))
}

/// The popup's state.
pub struct Saves {
    libs: [Library; 2],
    /// The library folder on this computer, if there is a settings folder.
    pub pc_dir: Option<PathBuf>,
    /// The Xbox shown: its server and name.
    pub xbox: Option<(ServerId, String)>,
    pub confirm: Option<Confirm>,
    /// Pictures as textures, by the picture they came from (held, so the
    /// pointer isn't reused while it is a key).
    textures: HashMap<usize, (Arc<Icon>, TextureHandle)>,
}

impl Saves {
    pub fn new(pc_dir: Option<PathBuf>, xbox: Option<(ServerId, String)>) -> Self {
        let xbox_status = if xbox.is_some() {
            Status::Loading(0, 0)
        } else {
            Status::NoXbox
        };
        Self {
            libs: [Library::new(Status::Loading(0, 0)), Library::new(xbox_status)],
            pc_dir,
            xbox,
            confirm: None,
            textures: HashMap::new(),
        }
    }

    pub fn lib(&self, side: Side) -> &Library {
        &self.libs[side.idx()]
    }

    pub fn lib_mut(&mut self, side: Side) -> &mut Library {
        &mut self.libs[side.idx()]
    }

    /// The Xbox's server and saves folder, once known.
    pub fn xbox_target(&self) -> Option<(Remote, String)> {
        let (id, _) = self.xbox.as_ref()?;
        let udata = self.lib(Side::Xbox).udata.as_ref()?;
        Some((Remote::Ftp(id.clone()), udata.path.clone()))
    }

    /// Pictures are made again after a refresh.
    pub fn forget_pictures(&mut self) {
        self.textures.clear();
    }

    /// A read of `side` made progress.
    pub fn progress(&mut self, side: Side, generation: u64, done: usize, total: usize) {
        let lib = self.lib_mut(side);
        if lib.generation == generation && lib.loading() {
            lib.status = Status::Loading(done, total);
        }
    }

    /// A read of `side` finished. False if it was an old one.
    pub fn loaded(
        &mut self,
        side: Side,
        generation: u64,
        result: Result<(Option<Udata>, Vec<Title>), String>,
    ) -> bool {
        let lib = self.lib_mut(side);
        if lib.generation != generation {
            return false;
        }
        match result {
            Ok((udata, titles)) => {
                lib.status = match &udata {
                    Some(u) if !u.exists => Status::NoUdata,
                    _ => Status::Ready,
                };
                if udata.is_some() {
                    lib.udata = udata;
                }
                lib.set_titles(titles);
            }
            Err(e) => lib.status = Status::Failed(e),
        }
        true
    }

    /// What copying the selection on `from` would do; `None` if nothing
    /// is selected.
    pub fn plan_copy(&self, from: Side) -> Option<CopyPlan> {
        let (src, dst) = (self.lib(from), self.lib(from.other()));
        let chosen = src.chosen();
        if chosen.is_empty() {
            return None;
        }
        let mut plan = CopyPlan {
            to: from.other(),
            items: Vec::new(),
            replace: Vec::new(),
            no_copy: Vec::new(),
        };
        for (t, s) in chosen {
            plan.items.push(SaveRef {
                title: t.id.clone(),
                save: s.id.clone(),
            });
            if dst.has(&t.id, &s.id) {
                plan.replace.push(label(t, s));
            }
            if s.no_copy {
                plan.no_copy.push(label(t, s));
            }
        }
        Some(plan)
    }

    /// Deleting the selection on `side`; `None` if nothing is selected.
    pub fn plan_delete(&self, side: Side) -> Option<Confirm> {
        let chosen = self.lib(side).chosen();
        if chosen.is_empty() {
            return None;
        }
        Some(Confirm::Delete {
            side,
            items: chosen
                .iter()
                .map(|(t, s)| SaveRef {
                    title: t.id.clone(),
                    save: s.id.clone(),
                })
                .collect(),
            names: chosen.iter().map(|(t, s)| label(t, s)).collect(),
        })
    }

    /// Whether a copy from `from` can start now.
    pub fn can_copy(&self, from: Side) -> bool {
        let x = self.lib(Side::Xbox);
        !self.lib(from).selected.is_empty()
            && self.lib(from).usable()
            && self.lib(from.other()).usable()
            && self.pc_dir.is_some()
            && self.xbox.is_some()
            && x.udata.is_some()
            // Saves can only be read off an Xbox that has a saves folder.
            && (from == Side::Pc || x.status == Status::Ready)
    }

    fn texture(
        textures: &mut HashMap<usize, (Arc<Icon>, TextureHandle)>,
        ctx: &egui::Context,
        icon: &Arc<Icon>,
    ) -> egui::TextureId {
        let k = Arc::as_ptr(icon) as usize;
        textures
            .entry(k)
            .or_insert_with(|| {
                // Twice the drawn size, so linear filtering averages it cleanly.
                let small = xbe::shrink(icon, (PIC * 2.0) as usize);
                let handle = ctx.load_texture(
                    format!("save-pic:{k:x}"),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [small.width, small.height],
                        &small.rgba,
                    ),
                    egui::TextureOptions::LINEAR,
                );
                (icon.clone(), handle)
            })
            .1
            .id()
    }

    /// Draws the popup's contents.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<SavesAction> {
        let mut action = None;
        if self.confirm.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)) {
            action = Some(SavesAction::Refresh);
        }
        crate::app::title(ui, &t!("saves-title"));
        let list_h = (ui.ctx().content_rect().height() - 300.0).max(160.0);
        let xbox_heading = match &self.xbox {
            Some((_, name)) => t!("saves-xbox", name = name.to_uppercase()),
            None => t!("saves-xbox-none"),
        };
        let pc_place = self
            .pc_dir
            .as_ref()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let xbox_place = self
            .lib(Side::Xbox)
            .udata
            .as_ref()
            .map(|u| u.path.clone())
            .unwrap_or_default();
        let can_copy = [self.can_copy(Side::Pc), self.can_copy(Side::Xbox)];
        let can_add = self.pc_dir.is_some() && !self.lib(Side::Pc).loading();
        let Saves { libs, textures, .. } = &mut *self;
        let [pc, xbox] = libs;
        ui.columns(2, |cols| {
            column(
                &mut cols[0],
                Side::Pc,
                pc,
                textures,
                &t!("saves-pc"),
                &pc_place,
                list_h,
            );
            cols[0].horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_copy[0], egui::Button::new(t!("saves-copy-to-xbox")))
                    .clicked()
                {
                    action = Some(SavesAction::Copy(Side::Pc));
                }
                if ui
                    .add_enabled(!pc.selected.is_empty(), egui::Button::new(t!("saves-delete")))
                    .clicked()
                {
                    action = Some(SavesAction::Delete(Side::Pc));
                }
                if ui
                    .add_enabled(can_add, egui::Button::new(t!("saves-add")))
                    .clicked()
                {
                    action = Some(SavesAction::AddFromFolder);
                }
            });
            column(
                &mut cols[1],
                Side::Xbox,
                xbox,
                textures,
                &xbox_heading,
                &xbox_place,
                list_h,
            );
            cols[1].horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_copy[1], egui::Button::new(t!("saves-copy-to-pc")))
                    .clicked()
                {
                    action = Some(SavesAction::Copy(Side::Xbox));
                }
                if ui
                    .add_enabled(
                        !xbox.selected.is_empty() && xbox.udata.is_some(),
                        egui::Button::new(t!("saves-delete")),
                    )
                    .clicked()
                {
                    action = Some(SavesAction::Delete(Side::Xbox));
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("saves-help"))
                .color(theme::p().dim)
                .font(theme::font(12.0)),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let busy = self.libs.iter().any(Library::loading);
            if ui
                .add_enabled(!busy, egui::Button::new(t!("saves-refresh")))
                .clicked()
            {
                action = Some(SavesAction::Refresh);
            }
            if ui.button(t!("dialog-close")).clicked() {
                action = Some(SavesAction::Close);
            }
        });
        action
    }

    /// Draws the confirm dialog, if one is open, over the popup.
    pub fn confirm_ui(&mut self, ctx: &egui::Context) -> Option<SavesAction> {
        let confirm = self.confirm.as_mut()?;
        let p = theme::p();
        let danger = matches!(
            confirm,
            Confirm::Delete {
                side: Side::Xbox,
                ..
            }
        );
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .stroke(Stroke::new(1.0, if danger { p.amber } else { p.green }))
            .inner_margin(egui::Margin::same(18));
        let pc_lib = &self.libs[Side::Pc.idx()];
        let xbox_name = self
            .xbox
            .as_ref()
            .map(|(_, n)| n.to_uppercase())
            .unwrap_or_default();
        let (mut ok, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("saves-confirm"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(120))
            .show(ctx, |ui| {
                ui.set_width(480.0);
                #[allow(clippy::needless_late_init)]
                let ok_text;
                let mut allowed = true;
                match confirm {
                    Confirm::Copy(plan) => {
                        let replacing = !plan.replace.is_empty();
                        crate::app::title(
                            ui,
                            &if replacing {
                                t!("saves-replace-title")
                            } else {
                                t!("saves-copy-title")
                            },
                        );
                        let target = match plan.to {
                            Side::Pc => t!("saves-pc"),
                            Side::Xbox => xbox_name.clone(),
                        };
                        ui.label(
                            RichText::new(t!(
                                "saves-copy-confirm",
                                n = plan.items.len(),
                                target = target
                            ))
                            .color(p.green),
                        );
                        if replacing {
                            ui.add_space(4.0);
                            ui.label(RichText::new(t!("saves-replace")).color(p.amber));
                            names(ui, &plan.replace, p.amber);
                        }
                        if !plan.no_copy.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "⚠ {}",
                                    t!("saves-no-copy-warn", n = plan.no_copy.len())
                                ))
                                .color(p.amber),
                            );
                        }
                        ok_text = if replacing {
                            t!("saves-replace-button")
                        } else {
                            t!("saves-copy")
                        };
                    }
                    Confirm::Delete { side, names: list, .. } => {
                        crate::app::title(ui, &t!("saves-delete-title"));
                        let place = match side {
                            Side::Pc => t!("saves-pc"),
                            Side::Xbox => xbox_name.clone(),
                        };
                        let color = if *side == Side::Xbox { p.amber } else { p.green };
                        ui.label(
                            RichText::new(t!(
                                "saves-delete-confirm",
                                n = list.len(),
                                place = place
                            ))
                            .color(color),
                        );
                        names(ui, list, color);
                        if *side == Side::Xbox {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("⚠ {}", t!("saves-delete-xbox-warn")))
                                    .color(p.amber),
                            );
                        }
                        ok_text = t!("saves-delete");
                    }
                    Confirm::Import { from, found, game } => {
                        crate::app::title(ui, &t!("saves-import-title"));
                        ui.label(
                            RichText::new(t!(
                                "saves-import-found",
                                n = found.len(),
                                path = from.display().to_string()
                            ))
                            .color(p.green),
                        );
                        let typed = game.trim().to_uppercase();
                        let list: Vec<String> = found
                            .iter()
                            .map(|f| {
                                let game = f.title.clone().unwrap_or_else(|| {
                                    if typed.is_empty() { "????????".into() } else { typed.clone() }
                                });
                                format!("{game} · {}", f.name.clone().unwrap_or_else(|| f.save.clone()))
                            })
                            .collect();
                        names(ui, &list, p.mid);
                        let unknown = found.iter().filter(|f| f.title.is_none()).count();
                        if unknown > 0 {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(t!("saves-import-game-why", n = unknown))
                                    .color(p.amber),
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t!("saves-import-game")).color(p.dim));
                                ui.add(
                                    egui::TextEdit::singleline(game)
                                        .hint_text(
                                            RichText::new(t!("saves-import-game-hint"))
                                                .color(p.line),
                                        )
                                        .char_limit(8)
                                        .desired_width(160.0),
                                );
                            });
                            allowed = is_title_id(game.trim());
                        }
                        let replace: Vec<String> = found
                            .iter()
                            .filter(|f| {
                                let title = f.title.as_deref().unwrap_or(typed.as_str());
                                pc_lib.has(title, &f.save)
                            })
                            .map(|f| f.name.clone().unwrap_or_else(|| f.save.clone()))
                            .collect();
                        if !replace.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(t!("saves-replace")).color(p.amber));
                            names(ui, &replace, p.amber);
                        }
                        ok_text = t!("saves-import");
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ok = ui.add_enabled(allowed, egui::Button::new(ok_text)).clicked();
                    cancel = ui.button(t!("dialog-cancel")).clicked();
                });
            });
        if cancel || resp.should_close() {
            self.confirm = None;
            return None;
        }
        if ok {
            return self.confirm.take().map(SavesAction::Go);
        }
        None
    }
}

/// A short list of names, one per line.
fn names(ui: &mut egui::Ui, list: &[String], color: Color32) {
    let (shown, more) = short_list(list);
    for n in shown {
        ui.add(
            egui::Label::new(
                RichText::new(format!("  {n}"))
                    .color(color)
                    .font(theme::font(12.0)),
            )
            .truncate(),
        );
    }
    if more > 0 {
        ui.label(
            RichText::new(format!("  {}", t!("saves-and-more", n = more)))
                .color(theme::p().dim)
                .font(theme::font(12.0)),
        );
    }
}

/// The line under a library's heading: how far a read is, or what is there.
fn status_line(lib: &Library) -> (String, Color32) {
    let p = theme::p();
    match &lib.status {
        Status::Loading(_, 0) => (t!("saves-finding").to_uppercase(), p.bright),
        &Status::Loading(done, total) => (
            t!("saves-reading", done = done, total = total).to_uppercase(),
            p.bright,
        ),
        Status::Failed(_) => (t!("saves-failed").to_uppercase(), p.amber),
        Status::NoXbox | Status::NoUdata => (String::new(), p.dim),
        Status::Ready => {
            let (games, saves, bytes) = lib.totals();
            let mut line = t!(
                "saves-count",
                games = games,
                saves = saves,
                size = theme::size(bytes)
            );
            if !lib.selected.is_empty() {
                line += &format!(" · {}", t!("saves-selected", n = lib.selected.len()));
            }
            (line, p.dim)
        }
    }
}

/// One library: heading, where it is, and its list.
fn column(
    ui: &mut egui::Ui,
    side: Side,
    lib: &mut Library,
    textures: &mut HashMap<usize, (Arc<Icon>, TextureHandle)>,
    heading: &str,
    place: &str,
    list_h: f32,
) {
    let p = theme::p();
    ui.label(
        RichText::new(heading)
            .font(theme::bold(14.0))
            .color(p.bright),
    );
    let (status, color) = status_line(lib);
    ui.label(RichText::new(status).color(color).font(theme::font(12.0)));
    ui.add(
        egui::Label::new(
            RichText::new(if place.is_empty() { " " } else { place })
                .color(p.dim)
                .font(theme::font(11.0)),
        )
        .truncate(),
    )
    .on_hover_text(place);
    ui.add_space(4.0);
    let frame = egui::Frame::NONE
        .stroke(Stroke::new(1.0, p.line))
        .inner_margin(egui::Margin::same(4));
    frame.show(ui, |ui| {
        ui.set_min_height(list_h);
        ui.set_width(ui.available_width());
        if lib.titles.is_empty() {
            let (text, color) = match &lib.status {
                Status::NoXbox => (t!("saves-no-xbox"), p.dim),
                Status::NoUdata => (t!("saves-none-yet"), p.dim),
                Status::Failed(e) => (format!("⚠ {e}"), p.amber),
                Status::Loading(..) => (String::new(), p.dim),
                Status::Ready => match side {
                    Side::Pc => (t!("saves-empty-pc"), p.dim),
                    Side::Xbox => (t!("saves-none-yet"), p.dim),
                },
            };
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
            return;
        }
        let n = lib.rows.len();
        let mut clicked = None;
        ScrollArea::vertical()
            .id_salt(("saves-list", side.idx()))
            .max_height(list_h)
            .auto_shrink([false, false])
            .show_rows(ui, ROW_H, n, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let (resp, on_mark) = draw_row(ui, lib, i, textures);
                    if resp.clicked() {
                        let m = ui.input(|i| i.modifiers);
                        clicked = Some((i, m.command || on_mark, m.shift));
                    }
                }
            });
        if let Some((i, ctrl, shift)) = clicked {
            lib.click(i, ctrl, shift);
        }
    });
    ui.add_space(4.0);
}

/// Draws list row `i`; also says whether the click was on its tick box.
fn draw_row(
    ui: &mut egui::Ui,
    lib: &Library,
    i: usize,
    textures: &mut HashMap<usize, (Arc<Icon>, TextureHandle)>,
) -> (egui::Response, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let painter = ui.painter_at(rect);
    let p = theme::p();
    let y = rect.center().y;
    let (indent, image, all, some) = match lib.rows[i] {
        RowRef::Title(t) => {
            let title = &lib.titles[t];
            let picked = title
                .saves
                .iter()
                .filter(|s| lib.selected.contains(&key(title, s)))
                .count();
            (
                0.0,
                title.image.clone(),
                picked > 0 && picked == title.saves.len(),
                picked > 0,
            )
        }
        RowRef::Save(t, s) => {
            let title = &lib.titles[t];
            let save = &title.saves[s];
            let on = lib.selected.contains(&key(title, save));
            (22.0, save.image.clone(), on, on)
        }
    };
    let is_save = matches!(lib.rows[i], RowRef::Save(..));
    if is_save && all {
        painter.rect_filled(rect, 0.0, p.sel_bg);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.xbox), StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 0.0, p.sel_bg.gamma_multiply(0.5));
    }
    if !is_save && i > 0 {
        painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, p.line));
    }
    // The tick box.
    let mark = Rect::from_center_size(Pos2::new(rect.left() + indent + 12.0, y), vec2(12.0, 12.0));
    painter.rect_stroke(mark, 0.0, Stroke::new(1.0, p.green), StrokeKind::Inside);
    if all {
        painter.rect_filled(mark.shrink(2.0), 0.0, p.xbox);
    } else if some {
        painter.rect_filled(mark.shrink(4.0), 0.0, p.dim);
    }
    let on_mark = resp
        .interact_pointer_pos()
        .is_some_and(|pos| pos.x < mark.right() + 4.0);
    // The picture, or a plain box.
    let pic = Rect::from_center_size(
        Pos2::new(mark.right() + 10.0 + PIC / 2.0, y),
        vec2(PIC, PIC),
    );
    match &image {
        Some(icon) => {
            let id = Saves::texture(textures, ui.ctx(), icon);
            painter.image(
                id,
                pic,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            painter.rect_stroke(pic, 0.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        }
    }
    let x = pic.right() + 10.0;
    let truncated = |text: String, font: egui::FontId, color: Color32, room: f32| {
        let mut job =
            egui::text::LayoutJob::single_section(text, egui::TextFormat::simple(font, color));
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
        painter.layout_job(job)
    };
    match lib.rows[i] {
        RowRef::Title(t) => {
            let title = &lib.titles[t];
            let id_g = painter.layout_no_wrap(title.id.clone(), theme::font(11.0), p.dim);
            let id_w = id_g.size().x;
            painter.galley(
                Pos2::new(rect.right() - 6.0 - id_w, y - id_g.size().y / 2.0),
                id_g,
                p.dim,
            );
            let g = truncated(
                title.name.clone(),
                theme::bold(13.0),
                p.bright,
                rect.right() - 18.0 - id_w - x,
            );
            painter.galley(Pos2::new(x, y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        }
        RowRef::Save(t, s) => {
            let save = &lib.titles[t].saves[s];
            // Size above, date below, on the right.
            let size_g = painter.layout_no_wrap(theme::size(save.size), theme::font(12.0), p.mid);
            let date_g = painter.layout_no_wrap(save_date(save.modified), theme::font(11.0), p.dim);
            let right_w = size_g.size().x.max(date_g.size().x);
            painter.galley(
                Pos2::new(rect.right() - 6.0 - size_g.size().x, y - 1.0 - size_g.size().y),
                size_g,
                p.mid,
            );
            painter.galley(
                Pos2::new(rect.right() - 6.0 - date_g.size().x, y + 1.0),
                date_g,
                p.dim,
            );
            let room = rect.right() - 16.0 - right_w - x;
            // The ID below the name, then NO COPY as a tag if it fits.
            let id_g = painter.layout_no_wrap(save.id.clone(), theme::font(11.0), p.dim);
            let id_right = x + id_g.size().x;
            painter.galley(Pos2::new(x, y + 1.0), id_g, p.dim);
            if save.no_copy {
                let tag = painter.layout_no_wrap(t!("saves-no-copy"), theme::bold(10.0), p.bg);
                let tag_rect = Rect::from_min_size(
                    Pos2::new(id_right + 8.0, y + 1.0),
                    tag.size() + vec2(8.0, 2.0),
                );
                if tag_rect.right() < rect.right() - 16.0 - right_w {
                    painter.rect_filled(tag_rect, 0.0, p.amber);
                    painter.galley(tag_rect.min + vec2(4.0, 1.0), tag, p.bg);
                }
            }
            let color = if all { p.bright } else { p.green };
            let g = truncated(save.name.clone(), theme::font(13.0), color, room);
            painter.galley(Pos2::new(x, y - 1.0 - g.size().y), g, Color32::PLACEHOLDER);
        }
    }
    (resp, on_mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(id: &str, name: &str, no_copy: bool) -> Save {
        Save {
            id: id.into(),
            name: name.into(),
            no_copy,
            size: 100,
            modified: None,
            image: None,
        }
    }

    fn titles() -> Vec<Title> {
        vec![
            Title {
                id: "4D530004".into(),
                name: "Halo".into(),
                image: None,
                saves: vec![
                    save("AAAAAAAAAAAA", "Level 1", false),
                    save("BBBBBBBBBBBB", "Level 2", true),
                ],
            },
            Title {
                id: "4D530064".into(),
                name: "Halo 2".into(),
                image: None,
                saves: vec![save("CCCCCCCCCCCC", "Profile", false)],
            },
        ]
    }

    fn lib() -> Library {
        let mut l = Library::new(Status::Ready);
        l.set_titles(titles());
        l
    }

    fn picked(l: &Library) -> Vec<&str> {
        l.chosen().iter().map(|(_, s)| s.name.as_str()).collect()
    }

    #[test]
    fn games_are_followed_by_their_saves() {
        assert_eq!(
            flatten(&titles()),
            vec![
                RowRef::Title(0),
                RowRef::Save(0, 0),
                RowRef::Save(0, 1),
                RowRef::Title(1),
                RowRef::Save(1, 0),
            ]
        );
        assert_eq!(lib().totals(), (2, 3, 300));
    }

    #[test]
    fn clicks_pick_ctrl_adds_shift_runs() {
        let mut l = lib();
        l.click(1, false, false);
        assert_eq!(picked(&l), ["Level 1"]);
        // A plain click replaces.
        l.click(4, false, false);
        assert_eq!(picked(&l), ["Profile"]);
        // Ctrl adds, and takes away again.
        l.click(1, true, false);
        assert_eq!(picked(&l), ["Level 1", "Profile"]);
        l.click(1, true, false);
        assert_eq!(picked(&l), ["Profile"]);
        // Shift: everything from the last click, game rows skipped.
        l.click(1, false, false);
        l.click(4, false, true);
        assert_eq!(picked(&l), ["Level 1", "Level 2", "Profile"]);
        // The run is from the same start again, not from its end.
        l.click(2, false, true);
        assert_eq!(picked(&l), ["Level 1", "Level 2"]);
    }

    #[test]
    fn a_game_row_picks_all_its_saves() {
        let mut l = lib();
        l.click(0, false, false);
        assert_eq!(picked(&l), ["Level 1", "Level 2"]);
        l.click(3, true, false);
        assert_eq!(picked(&l), ["Level 1", "Level 2", "Profile"]);
        // Ctrl on a game whose saves are all picked takes them away.
        l.click(0, true, false);
        assert_eq!(picked(&l), ["Profile"]);
        // Out of range is ignored.
        l.click(99, false, false);
        assert_eq!(picked(&l), ["Profile"]);
    }

    #[test]
    fn the_selection_keeps_what_is_still_there() {
        let mut l = lib();
        l.click(0, false, false);
        let mut fewer = titles();
        fewer[0].saves.remove(0);
        l.set_titles(fewer);
        assert_eq!(picked(&l), ["Level 2"]);
    }

    #[test]
    fn copying_names_what_it_replaces_and_no_copy_saves() {
        let mut s = Saves::new(Some(PathBuf::from("lib")), Some(("x".into(), "Xbox".into())));
        assert!(s.plan_copy(Side::Pc).is_none());
        s.lib_mut(Side::Pc).set_titles(titles());
        s.lib_mut(Side::Pc).status = Status::Ready;
        let mut on_xbox = titles();
        on_xbox.remove(1);
        on_xbox[0].saves.remove(1);
        s.lib_mut(Side::Xbox).set_titles(on_xbox);
        s.lib_mut(Side::Pc).click(0, false, false);
        let plan = s.plan_copy(Side::Pc).unwrap();
        assert_eq!(plan.to, Side::Xbox);
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.items[0].title, "4D530004");
        assert_eq!(plan.replace, ["Halo · Level 1"]);
        assert_eq!(plan.no_copy, ["Halo · Level 2"]);
        assert!(plan.needs_asking());
        // A plain new save just goes.
        s.lib_mut(Side::Pc).click(4, false, false);
        assert!(!s.plan_copy(Side::Pc).unwrap().needs_asking());
    }

    #[test]
    fn copies_wait_for_both_libraries() {
        let mut s = Saves::new(Some(PathBuf::from("lib")), Some(("x".into(), "Xbox".into())));
        s.lib_mut(Side::Pc).set_titles(titles());
        s.lib_mut(Side::Pc).status = Status::Ready;
        s.lib_mut(Side::Pc).click(1, false, false);
        // The Xbox is still being read.
        assert!(!s.can_copy(Side::Pc));
        let udata = Udata {
            path: "/E/UDATA".into(),
            exists: false,
        };
        let generation = s.lib(Side::Xbox).generation;
        assert!(s.loaded(Side::Xbox, generation, Ok((Some(udata), Vec::new()))));
        assert_eq!(s.lib(Side::Xbox).status, Status::NoUdata);
        // An Xbox with no saves folder yet still takes copies.
        assert!(s.can_copy(Side::Pc));
        assert!(!s.can_copy(Side::Xbox));
        // An old read's result is dropped.
        assert!(!s.loaded(Side::Xbox, generation + 7, Err("late".into())));
        assert_eq!(s.lib(Side::Xbox).status, Status::NoUdata);
    }

    #[test]
    fn deleting_lists_names() {
        let mut s = Saves::new(None, None);
        assert_eq!(s.lib(Side::Xbox).status, Status::NoXbox);
        s.lib_mut(Side::Pc).set_titles(titles());
        assert!(s.plan_delete(Side::Pc).is_none());
        s.lib_mut(Side::Pc).click(3, false, false);
        match s.plan_delete(Side::Pc) {
            Some(Confirm::Delete { side, items, names }) => {
                assert_eq!(side, Side::Pc);
                assert_eq!(items[0].save, "CCCCCCCCCCCC");
                assert_eq!(names, ["Halo 2 · Profile"]);
            }
            _ => panic!("expected a delete"),
        }
    }

    #[test]
    fn jobs_are_matched_to_libraries() {
        let pc = PathBuf::from("C:/cfg/saves");
        let xbox = Remote::Ftp("x".into());
        let other = Remote::Ftp("y".into());
        let x = Some((&xbox, "/E/UDATA"));
        let local = |p: &str| Loc::Local(PathBuf::from(p));
        assert_eq!(
            side_of(&local("C:/cfg/saves/4D530004/AAAAAAAAAAAA"), Some(&pc), x),
            Some(Side::Pc)
        );
        assert_eq!(side_of(&local("C:/cfg/savesx/a"), Some(&pc), x), None);
        assert_eq!(side_of(&local("C:/cfg/saves/a"), None, x), None);
        let remote = |at: &Remote, p: &str| Loc::Remote(at.clone(), p.into());
        assert_eq!(
            side_of(&remote(&xbox, "/e/udata/4D530004"), Some(&pc), x),
            Some(Side::Xbox)
        );
        assert_eq!(side_of(&remote(&xbox, "/E/UDATAX/1"), Some(&pc), x), None);
        assert_eq!(side_of(&remote(&other, "/E/UDATA/1"), Some(&pc), x), None);
        assert_eq!(side_of(&remote(&xbox, "/E/UDATA/1"), Some(&pc), None), None);
    }

    #[test]
    fn dates_and_lists_read_well() {
        assert_eq!(save_date(None), "—");
        let d = save_date(Some(SystemTime::now()));
        assert_eq!(d.len(), "2026-12-20 14:03".len());
        assert_eq!(&d[4..5], "-");
        let many: Vec<String> = (0..11).map(|i| i.to_string()).collect();
        let (shown, more) = short_list(&many);
        assert_eq!((shown.len(), more), (LIST_MAX, 3));
        assert_eq!(short_list(&many[..2]).1, 0);
    }
}
