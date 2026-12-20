//! The homebrew store popup (Ctrl+B): browses the Xbox Homebrew Store, a
//! service by Team Resurgent, and installs a program on an Xbox. Talking
//! to the store and getting a version's files ready are
//! `larnax_core::store`; the copy goes through the queue. This shows what
//! the store has and says what the user picked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Color32, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    vec2,
};
use larnax_core::engine::{Job, Loc, ServerId};
use larnax_core::folders::{Found, Kind};
use larnax_core::store::{App, Install, Phase, Version};

use crate::goto::Folders;
use crate::theme;

const ROW_H: f32 = 36.0;

/// The store's list of programs, read once per run.
#[derive(Default)]
pub enum List {
    #[default]
    NotLoaded,
    Loading,
    Ready(Vec<App>),
    Failed(String),
}

/// One program's versions, read when it is first picked.
pub enum Versions {
    Loading,
    Ready(Vec<Version>),
    Failed(String),
}

/// The install under way, if any (only one at a time).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Work {
    #[default]
    Idle,
    /// Looking whether the program is already on the Xbox.
    Checking(String),
    /// Downloading or unpacking: the program's name, `got` bytes of `size`
    /// (0 when the store doesn't say).
    Preparing {
        name: String,
        phase: Phase,
        got: u64,
        size: u64,
    },
}

impl Work {
    pub fn busy(&self) -> bool {
        *self != Work::Idle
    }
}

/// What the app keeps between openings of the popup.
#[derive(Default)]
pub struct StoreData {
    pub list: List,
    pub versions: HashMap<String, Versions>,
    pub work: Work,
    /// The last install's outcome: text, and whether it's a warning.
    pub note: Option<(String, bool)>,
}

/// The Xbox an install would go to.
pub struct Target {
    pub server: ServerId,
    pub name: String,
    pub folders: Option<Folders>,
}

/// An install the user asked for.
#[derive(Clone, Debug)]
pub struct Request {
    pub server: ServerId,
    pub name: String,
    pub version: Version,
    /// The folder it goes in, such as `/E/Apps`.
    pub target: String,
    /// The program's own folder inside it, as the Xbox will name it.
    pub folder: String,
}

impl Request {
    /// "/E/Apps/Cool".
    pub fn path(&self) -> String {
        larnax_core::ftp::join(&self.target, &self.folder)
    }
}

/// What the user asked the popup to do.
pub enum StoreAction {
    /// Read the list again (RETRY or REFRESH).
    Reload,
    /// Read this program's versions again.
    RetryVersions(String),
    /// INSTALL TO XBOX: look first whether it is already there.
    Install(Request),
    /// Yes to REPLACE FILES?
    Replace(Request),
    Close,
}

// ------------------------------------------------------------ pure logic

/// Whether a program matches every word of `query` (in its name, author
/// or description, ignoring case).
pub fn matches(app: &App, query: &str) -> bool {
    let hay = format!("{}\n{}\n{}", app.name, app.author, app.description).to_lowercase();
    query
        .split_whitespace()
        .all(|w| hay.contains(&w.to_lowercase()))
}

/// Whether a program is in `category` (`None` is ALL).
fn in_category(app: &App, category: Option<&str>) -> bool {
    category.is_none_or(|c| app.category.trim().eq_ignore_ascii_case(c.trim()))
}

/// The programs shown, by their place in `apps`.
pub fn filter(apps: &[App], query: &str, category: Option<&str>) -> Vec<usize> {
    apps.iter()
        .enumerate()
        .filter(|(_, a)| in_category(a, category) && matches(a, query))
        .map(|(i, _)| i)
        .collect()
}

/// The categories in the list, each once (ignoring case), by name.
pub fn categories(apps: &[App]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in apps {
        let c = a.category.trim();
        if !c.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(c)) {
            out.push(c.to_string());
        }
    }
    out.sort_by_key(|c| c.to_lowercase());
    out
}

/// "1.2.10" as numbers; `None` if it isn't a dotted number.
fn dotted(v: &str) -> Option<Vec<u64>> {
    let v = v.trim();
    let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// The version picked at first: the highest dotted number when every
/// version is one, else the first the store lists.
pub fn newest(versions: &[Version]) -> usize {
    let numbers: Option<Vec<Vec<u64>>> = versions.iter().map(|v| dotted(&v.version)).collect();
    let Some(numbers) = numbers else {
        return 0;
    };
    let mut best = 0;
    for (i, n) in numbers.iter().enumerate() {
        if *n > numbers[best] {
            best = i;
        }
    }
    best
}

fn kind_for(install: Install) -> Kind {
    match install {
        Install::Games => Kind::Games,
        Install::Apps | Install::ByHand => Kind::Apps,
    }
}

/// Where a program goes when the user hasn't said: the Xbox's Games (or
/// Apps) folder, one that is there before a suggestion, else `/E/Games`
/// (or `/E/Apps`), which is made when needed.
pub fn default_folder(install: Install, found: Option<&Found>) -> String {
    let kind = kind_for(install);
    let of_kind = |exists: bool| {
        found?
            .folders
            .iter()
            .find(|f| f.kind == kind && (f.exists || !exists))
            .map(|f| f.path.clone())
    };
    of_kind(true).or_else(|| of_kind(false)).unwrap_or_else(|| {
        match kind {
            Kind::Games => "/E/Games",
            _ => "/E/Apps",
        }
        .to_string()
    })
}

/// The folders offered in the dropdown: every one found, and the default.
pub fn folder_choices(install: Install, found: Option<&Found>) -> Vec<String> {
    let mut out: Vec<String> = found
        .map(|f| f.folders.iter().map(|x| x.path.clone()).collect())
        .unwrap_or_default();
    let default = default_folder(install, found);
    if !out.iter().any(|p| p.eq_ignore_ascii_case(&default)) {
        out.insert(0, default);
    }
    out
}

/// What the INSTALL button can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Dashboards and BIOS files: no button at all.
    ByHand,
    /// Another install is under way.
    Busy,
    NoXbox,
    /// No version to install (still loading, none, or nothing to download).
    NoVersion,
    Ready,
}

pub fn button(install: Install, busy: bool, has_xbox: bool, version: Option<&Version>) -> Button {
    if install == Install::ByHand {
        Button::ByHand
    } else if busy {
        Button::Busy
    } else if !has_xbox {
        Button::NoXbox
    } else if version.is_none_or(|v| v.files.is_empty()) {
        Button::NoVersion
    } else {
        Button::Ready
    }
}

/// Whether a download's progress is worth a message to the window: a new
/// phase, every half percent but at least 256 KB apart, and at the end.
pub fn progress_due(last: Option<(Phase, u64)>, phase: Phase, got: u64, size: u64) -> bool {
    let Some((last_phase, sent)) = last else {
        return true;
    };
    last_phase != phase
        || (size > 0 && got >= size && sent < size)
        || got.saturating_sub(sent) >= (size / 200).max(256 * 1024)
}

/// Folders in the staging area that no transfer in the queue still needs.
pub fn leftovers(children: &[PathBuf], jobs: &[Job]) -> Vec<PathBuf> {
    children
        .iter()
        .filter(|c| {
            !jobs.iter().any(|j| {
                j.cleanup.as_deref() == Some(c.as_path())
                    || matches!(&j.src, Loc::Local(p) if p.starts_with(c))
            })
        })
        .cloned()
        .collect()
}

/// At start: removes what an earlier run left in the staging area (after
/// a crash, say), keeping what the saved queue still has to send.
pub fn clean_stage(stage: &Path, queue_file: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(stage) else {
        return;
    };
    let children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    let jobs: Vec<Job> = queue_file
        .and_then(|q| std::fs::read_to_string(q).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let gone = leftovers(&children, &jobs);
    for p in &gone {
        if p.is_dir() {
            let _ = std::fs::remove_dir_all(p);
        } else {
            let _ = std::fs::remove_file(p);
        }
    }
    if gone.len() == children.len() {
        let _ = std::fs::remove_dir(stage);
    }
}

// ------------------------------------------------------------ the popup

/// The popup's own state, kept while it is closed.
#[derive(Default)]
pub struct Store {
    pub query: String,
    pub category: Option<String>,
    /// The program shown on the right, by id.
    pub selected: Option<String>,
    /// The version picked for each program, by place in its list.
    picked_version: HashMap<String, usize>,
    /// A folder picked from the dropdown, for this Xbox and kind of program.
    picked_folder: Option<(ServerId, Kind, String)>,
    /// REPLACE FILES? is showing for this install.
    pub confirm: Option<Request>,
    scroll_to_selected: bool,
}

impl Store {
    fn version<'a>(&self, app: &App, versions: &'a [Version]) -> Option<(usize, &'a Version)> {
        let i = self
            .picked_version
            .get(&app.id)
            .copied()
            .filter(|&i| i < versions.len())
            .unwrap_or_else(|| newest(versions));
        versions.get(i).map(|v| (i, v))
    }

    /// The folder this program would go in on `target`.
    fn folder_for(&self, install: Install, target: &Target) -> String {
        let kind = kind_for(install);
        if let Some((server, k, path)) = &self.picked_folder
            && *server == target.server
            && *k == kind
        {
            return path.clone();
        }
        default_folder(install, found(target))
    }

    /// Draws the popup's contents.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        data: &StoreData,
        target: Option<&Target>,
        focus: bool,
    ) -> Option<StoreAction> {
        let p = theme::p();
        let mut action = None;
        let apps: &[App] = match &data.list {
            List::Ready(a) => a,
            _ => &[],
        };
        let shown = filter(apps, &self.query, self.category.as_deref());
        if self.confirm.is_none() {
            let (refresh, up, down) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::R),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                )
            });
            if refresh && !matches!(data.list, List::Loading) {
                action = Some(StoreAction::Reload);
            }
            if (up || down) && !shown.is_empty() {
                let at = self
                    .selected
                    .as_ref()
                    .and_then(|id| shown.iter().position(|&i| &apps[i].id == id));
                let next = match (at, down) {
                    (None, _) => 0,
                    (Some(a), true) => (a + 1).min(shown.len() - 1),
                    (Some(a), false) => a.saturating_sub(1),
                };
                self.selected = Some(apps[shown[next]].id.clone());
                self.scroll_to_selected = true;
            }
        }

        crate::app::title(ui, &t!("store-title"));
        let list_h = (ui.ctx().content_rect().height() - 360.0).max(160.0);
        ui.columns(2, |cols| {
            // Left: search, categories, the list.
            let ui = &mut cols[0];
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(RichText::new(t!("store-search-hint")).color(p.line))
                    .desired_width(f32::INFINITY),
            );
            if focus {
                r.request_focus();
            }
            let cats = categories(apps);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.category.is_none(), t!("store-all"))
                    .clicked()
                {
                    self.category = None;
                }
                for c in &cats {
                    let on = self
                        .category
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(c));
                    if ui.selectable_label(on, c.to_uppercase()).clicked() {
                        self.category = Some(c.clone());
                    }
                }
            });
            let count = if apps.is_empty() {
                String::new()
            } else {
                t!("store-count", shown = shown.len(), total = apps.len())
            };
            ui.label(RichText::new(count).color(p.dim).font(theme::font(12.0)));
            let frame = egui::Frame::NONE
                .stroke(Stroke::new(1.0, p.line))
                .inner_margin(egui::Margin::same(4));
            frame.show(ui, |ui| {
                ui.set_min_height(list_h);
                ui.set_width(ui.available_width());
                if shown.is_empty() {
                    ui.add_space(8.0);
                    match &data.list {
                        List::NotLoaded | List::Loading => {
                            ui.label(
                                RichText::new(t!("store-loading").to_uppercase()).color(p.bright),
                            );
                        }
                        List::Failed(e) => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("⚠ {}", t!("store-failed", error = e.clone())))
                                        .color(p.amber),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            if ui.button(t!("store-retry")).clicked() {
                                action = Some(StoreAction::Reload);
                            }
                        }
                        List::Ready(_) => {
                            ui.label(RichText::new(t!("store-none")).color(p.dim));
                        }
                    }
                    return;
                }
                ScrollArea::vertical()
                    .id_salt("store-list")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show_rows(ui, ROW_H, shown.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for i in range {
                            let app = &apps[shown[i]];
                            let on = self.selected.as_deref() == Some(app.id.as_str());
                            let resp = app_row(ui, app, on);
                            if on && self.scroll_to_selected {
                                resp.scroll_to_me(None);
                            }
                            if resp.clicked() {
                                self.selected = Some(app.id.clone());
                            }
                        }
                    });
                self.scroll_to_selected = false;
            });

            // Right: the program picked.
            let ui = &mut cols[1];
            let app = self
                .selected
                .as_ref()
                .and_then(|id| apps.iter().find(|a| &a.id == id));
            match app {
                None => {
                    ui.add_space(8.0);
                    ui.label(RichText::new(t!("store-pick")).color(p.dim));
                }
                Some(app) => {
                    if let Some(a) = self.details(ui, app, data, target, list_h) {
                        action = Some(a);
                    }
                }
            }
        });

        // The install under way, and how the last one went.
        ui.add_space(6.0);
        match &data.work {
            Work::Idle => {}
            Work::Checking(name) => {
                crate::updates::progress(
                    ui,
                    0,
                    0,
                    &t!("store-checking", name = name.clone()).to_uppercase(),
                    theme::font(12.0),
                );
            }
            Work::Preparing {
                name,
                phase,
                got,
                size,
            } => {
                let text = match phase {
                    Phase::Unpacking => t!("store-unpacking", name = name.clone()),
                    Phase::Downloading if *size > 0 => t!(
                        "store-downloading",
                        name = name.clone(),
                        got = theme::size(*got),
                        size = theme::size(*size)
                    ),
                    Phase::Downloading => t!(
                        "store-downloading-unknown",
                        name = name.clone(),
                        got = theme::size(*got)
                    ),
                };
                let (got, size) = if *phase == Phase::Unpacking {
                    (1, 1)
                } else {
                    (*got, *size)
                };
                crate::updates::progress(ui, got, size, &text.to_uppercase(), theme::font(12.0));
            }
        }
        if !data.work.busy()
            && let Some((text, warn)) = &data.note
        {
            let (text, color) = if *warn {
                (format!("⚠ {text}"), p.amber)
            } else {
                (text.to_uppercase(), p.green)
            };
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        }
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                RichText::new(t!("store-footer"))
                    .color(p.dim)
                    .font(theme::font(12.0)),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !matches!(data.list, List::Loading),
                    egui::Button::new(t!("store-refresh")),
                )
                .clicked()
            {
                action = Some(StoreAction::Reload);
            }
            if ui.button(t!("dialog-close")).clicked() {
                action = Some(StoreAction::Close);
            }
        });
        action
    }

    /// The right-hand side: the program, its versions, and INSTALL.
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        app: &App,
        data: &StoreData,
        target: Option<&Target>,
        list_h: f32,
    ) -> Option<StoreAction> {
        let p = theme::p();
        let small = theme::font(12.0);
        let mut action = None;
        let install = app.install();
        let versions: &[Version] = match data.versions.get(&app.id) {
            Some(Versions::Ready(v)) => v,
            _ => &[],
        };
        let picked = self.version(app, versions);
        let frame = egui::Frame::NONE
            .stroke(Stroke::new(1.0, p.line))
            .inner_margin(egui::Margin::same(8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(list_h + 40.0);
            ScrollArea::vertical()
                .id_salt("store-details")
                .max_height(list_h + 40.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&app.name)
                                .font(theme::bold(15.0))
                                .color(p.bright),
                        )
                        .wrap(),
                    );
                    let mut by = Vec::new();
                    if !app.author.is_empty() {
                        by.push(t!("store-by", author = app.author.clone()));
                    }
                    if !app.category.is_empty() {
                        by.push(app.category.to_uppercase());
                    }
                    ui.label(RichText::new(by.join(" · ")).color(p.mid).font(small.clone()));
                    ui.add_space(6.0);
                    let (text, color) = if app.description.is_empty() {
                        (t!("store-no-description"), p.dim)
                    } else {
                        (app.description.replace('\r', ""), p.green)
                    };
                    ui.add(egui::Label::new(RichText::new(text).color(color).font(small.clone())).wrap());
                    ui.add_space(8.0);
                    match data.versions.get(&app.id) {
                        None | Some(Versions::Loading) => {
                            ui.label(
                                RichText::new(t!("store-versions-loading").to_uppercase())
                                    .color(p.bright)
                                    .font(small.clone()),
                            );
                        }
                        Some(Versions::Failed(e)) => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "⚠ {}",
                                        t!("store-versions-failed", error = e.clone())
                                    ))
                                    .color(p.amber),
                                )
                                .wrap(),
                            );
                            if ui.button(t!("store-retry")).clicked() {
                                action = Some(StoreAction::RetryVersions(app.id.clone()));
                            }
                        }
                        Some(Versions::Ready(_)) if versions.is_empty() => {
                            ui.label(RichText::new(t!("store-no-versions")).color(p.dim));
                        }
                        Some(Versions::Ready(_)) => {
                            if let Some((i, v)) = picked {
                                self.version_ui(ui, app, versions, i, v);
                            }
                        }
                    }
                });
        });
        ui.add_space(6.0);
        // INSTALL, and where to.
        let version = picked.map(|(_, v)| v);
        let state = button(install, data.work.busy(), target.is_some(), version);
        if state == Button::ByHand {
            ui.add(
                egui::Label::new(RichText::new(format!("⚠ {}", t!("store-by-hand"))).color(p.amber))
                    .wrap(),
            );
            return action;
        }
        let folder = target.map(|t| self.folder_for(install, t));
        let name_on_xbox = version.map(|v| larnax_core::fatx::name(&v.folder));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(state == Button::Ready, egui::Button::new(t!("store-install")))
                .clicked()
                && let (Some(t), Some(v), Some(f), Some(n)) =
                    (target, version, &folder, &name_on_xbox)
            {
                action = Some(StoreAction::Install(Request {
                    server: t.server.clone(),
                    name: app.name.clone(),
                    version: v.clone(),
                    target: f.clone(),
                    folder: n.clone(),
                }));
            }
            if let (Some(t), Some(f)) = (target, &folder) {
                let choices = folder_choices(install, found(t));
                let mut pick = None;
                egui::ComboBox::from_id_salt("store-folder")
                    .selected_text(f.clone())
                    .show_ui(ui, |ui| {
                        for c in &choices {
                            if ui.selectable_label(c == f, c.clone()).clicked() {
                                pick = Some(c.clone());
                            }
                        }
                    });
                if let Some(c) = pick {
                    self.picked_folder = Some((t.server.clone(), kind_for(install), c));
                }
                if let (Some(n), Some(f)) = (&name_on_xbox, &folder) {
                    let path = larnax_core::ftp::join(f, n);
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!("store-install-to", path = path))
                                .color(p.mid)
                                .font(small.clone()),
                        )
                        .truncate(),
                    );
                }
            }
        });
        if let Some(t) = target {
            ui.label(
                RichText::new(t!("store-xbox", name = t.name.to_uppercase()))
                    .color(p.dim)
                    .font(small.clone()),
            );
        }
        let hint = match state {
            Button::NoXbox => Some(t!("store-no-xbox")),
            Button::Busy => Some(t!("store-busy")),
            Button::NoVersion if version.is_some() => Some(t!("store-no-files")),
            _ => None,
        };
        if let Some(h) = hint {
            ui.add(egui::Label::new(RichText::new(h).color(p.dim).font(small)).wrap());
        }
        action
    }

    /// The version picker and what the store says about the version.
    fn version_ui(&mut self, ui: &mut egui::Ui, app: &App, versions: &[Version], i: usize, v: &Version) {
        let p = theme::p();
        let small = theme::font(12.0);
        let label = |v: &Version| {
            if v.date.trim().is_empty() {
                v.version.clone()
            } else {
                format!("{} · {}", v.version, v.date.trim())
            }
        };
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("store-version")).color(p.dim).font(small.clone()));
            egui::ComboBox::from_id_salt("store-version")
                .selected_text(label(v))
                .show_ui(ui, |ui| {
                    for (j, x) in versions.iter().enumerate() {
                        if ui.selectable_label(j == i, label(x)).clicked() {
                            pick = Some(j);
                        }
                    }
                });
        });
        if let Some(j) = pick {
            self.picked_version.insert(app.id.clone(), j);
        }
        let mut facts = vec![format!(
            "{} {}",
            t!("store-size"),
            if v.size > 0 { theme::size(v.size) } else { "—".into() }
        )];
        if !v.date.trim().is_empty() {
            facts.push(format!("{} {}", t!("store-date"), v.date.trim()));
        }
        if !v.title_id.trim().is_empty() {
            facts.push(format!("{} {}", t!("store-title-id"), v.title_id.trim().to_uppercase()));
        }
        ui.label(RichText::new(facts.join(" · ")).color(p.mid).font(small.clone()));
        let changes = v.changelog.trim();
        if !changes.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(t!("store-changelog")).color(p.dim).font(small.clone()));
            ui.add(
                egui::Label::new(RichText::new(changes.replace('\r', "")).color(p.mid).font(small))
                    .wrap(),
            );
        }
    }

    /// Draws REPLACE FILES?, if it is open, over the popup.
    pub fn confirm_ui(&mut self, ctx: &egui::Context) -> Option<StoreAction> {
        let req = self.confirm.as_ref()?;
        let p = theme::p();
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .stroke(Stroke::new(1.0, p.amber))
            .inner_margin(egui::Margin::same(18));
        let (mut ok, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("store-confirm"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(120))
            .show(ctx, |ui| {
                ui.set_width(480.0);
                crate::app::title(ui, &t!("store-replace-title"));
                ui.add(
                    egui::Label::new(
                        RichText::new(t!("store-replace", path = req.path())).color(p.amber),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ok = ui.button(t!("store-replace-button")).clicked();
                    cancel = ui.button(t!("dialog-cancel")).clicked();
                });
            });
        if cancel || resp.should_close() {
            self.confirm = None;
            return None;
        }
        if ok {
            return self.confirm.take().map(StoreAction::Replace);
        }
        None
    }
}

fn found(t: &Target) -> Option<&Found> {
    match &t.folders {
        Some(Folders::Found(f)) => Some(f),
        _ => None,
    }
}

/// One line of the list: name and author, the category on the right.
fn app_row(ui: &mut egui::Ui, app: &App, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let painter = ui.painter_at(rect);
    let p = theme::p();
    if selected {
        painter.rect_filled(rect, 0.0, p.sel_bg);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.xbox), StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 0.0, p.sel_bg.gamma_multiply(0.5));
    }
    let y = rect.center().y;
    let mut right = rect.right() - 6.0;
    if !app.category.is_empty() {
        let tag = painter.layout_no_wrap(app.category.to_uppercase(), theme::bold(10.0), p.dim);
        let tag_rect = Rect::from_min_size(
            Pos2::new(right - tag.size().x - 8.0, y - tag.size().y / 2.0 - 1.0),
            tag.size() + vec2(8.0, 2.0),
        );
        painter.rect_stroke(tag_rect, 0.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        painter.galley(tag_rect.min + vec2(4.0, 1.0), tag, p.dim);
        right = tag_rect.left() - 8.0;
    }
    let x = rect.left() + 6.0;
    let truncated = |text: String, font: egui::FontId, color: Color32| {
        let mut job =
            egui::text::LayoutJob::single_section(text, egui::TextFormat::simple(font, color));
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(0.0));
        painter.layout_job(job)
    };
    let name = truncated(
        app.name.clone(),
        theme::bold(13.0),
        if selected { p.bright } else { p.green },
    );
    painter.galley(Pos2::new(x, y - 1.0 - name.size().y), name, Color32::PLACEHOLDER);
    if !app.author.is_empty() {
        let author = truncated(app.author.clone(), theme::font(11.0), p.dim);
        painter.galley(Pos2::new(x, y + 1.0), author, Color32::PLACEHOLDER);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use larnax_core::engine::{JobState, Remote};
    use larnax_core::folders::Folder;

    fn app(name: &str, author: &str, category: &str, description: &str) -> App {
        App {
            id: name.to_lowercase().replace(' ', "-"),
            name: name.into(),
            author: author.into(),
            category: category.into(),
            description: description.into(),
        }
    }

    fn apps() -> Vec<App> {
        vec![
            app("Doom", "id", "Games", "The classic shooter"),
            app("Kodi", "Team Kodi", "Applications", "Media centre"),
            app("UnleashX", "Team UnleashX", "Dashboards", "A fast dashboard"),
            app("XBMC Emu", "someone", "emulators", "Plays old games"),
            app("Quake", "id", "games", ""),
        ]
    }

    fn version(v: &str, files: usize) -> Version {
        Version {
            id: "v".into(),
            version: v.into(),
            size: 0,
            date: String::new(),
            changelog: String::new(),
            title_id: String::new(),
            folder: "Cool".into(),
            files: vec!["a.zip".into(); files],
        }
    }

    #[test]
    fn search_matches_every_word_anywhere() {
        let a = apps();
        assert_eq!(filter(&a, "", None), [0, 1, 2, 3, 4]);
        assert_eq!(filter(&a, "ID", None), [0, 4]);
        assert_eq!(filter(&a, "media  KODI", None), [1]);
        assert_eq!(filter(&a, "games old", None), [3]);
        assert!(filter(&a, "doom kodi", None).is_empty());
        // A category, ignoring case, with or without words.
        assert_eq!(filter(&a, "", Some("GAMES")), [0, 4]);
        assert_eq!(filter(&a, "quake", Some("Games")), [4]);
        assert!(filter(&a, "kodi", Some("Games")).is_empty());
    }

    #[test]
    fn categories_once_each_by_name() {
        let mut a = apps();
        a.push(app("Blank", "", "  ", ""));
        assert_eq!(
            categories(&a),
            ["Applications", "Dashboards", "emulators", "Games"]
        );
        assert!(categories(&[]).is_empty());
    }

    #[test]
    fn the_newest_version_is_picked_first() {
        let v = |list: &[&str]| list.iter().map(|s| version(s, 1)).collect::<Vec<_>>();
        assert_eq!(newest(&v(&["1.2", "1.10", "1.9"])), 1);
        assert_eq!(newest(&v(&["v2.0", "1.0.5"])), 0);
        assert_eq!(newest(&v(&["1.0", "1.0.1"])), 1);
        assert_eq!(newest(&v(&["0.9", "1.0", "1.0"])), 1);
        // Not all numbers: the store's first.
        assert_eq!(newest(&v(&["beta", "2.0"])), 0);
        assert_eq!(newest(&v(&["1.0", "2.0-rc1"])), 0);
        assert_eq!(newest(&[]), 0);
    }

    fn folder(path: &str, kind: Kind, exists: bool) -> Folder {
        Folder {
            path: path.into(),
            kind,
            exists,
            free: None,
        }
    }

    #[test]
    fn programs_go_to_the_games_or_apps_folder() {
        assert_eq!(default_folder(Install::Games, None), "/E/Games");
        assert_eq!(default_folder(Install::Apps, None), "/E/Apps");
        let found = Found {
            folders: vec![
                folder("/E/Games", Kind::Games, false),
                folder("/F/Games", Kind::Games, true),
                folder("/E/Homebrew", Kind::Apps, true),
                folder("/F/Stuff", Kind::Other, true),
            ],
            ..Found::default()
        };
        // One that is there wins over a suggestion.
        assert_eq!(default_folder(Install::Games, Some(&found)), "/F/Games");
        assert_eq!(default_folder(Install::Apps, Some(&found)), "/E/Homebrew");
        assert_eq!(
            folder_choices(Install::Apps, Some(&found)),
            ["/E/Games", "/F/Games", "/E/Homebrew", "/F/Stuff"]
        );
        // No apps folder found: /E/Apps is offered first.
        let games_only = Found {
            folders: vec![folder("/E/Games", Kind::Games, true)],
            ..Found::default()
        };
        assert_eq!(
            folder_choices(Install::Apps, Some(&games_only)),
            ["/E/Apps", "/E/Games"]
        );
        // A suggestion when that is all there is.
        let suggested = Found {
            folders: vec![folder("/E/Apps", Kind::Apps, false)],
            ..Found::default()
        };
        assert_eq!(default_folder(Install::Apps, Some(&suggested)), "/E/Apps");
        assert_eq!(folder_choices(Install::Apps, Some(&suggested)), ["/E/Apps"]);
    }

    #[test]
    fn the_install_button_says_why_not() {
        let v = version("1.0", 1);
        let empty = version("1.0", 0);
        assert_eq!(button(Install::ByHand, false, true, Some(&v)), Button::ByHand);
        assert_eq!(button(Install::Apps, true, true, Some(&v)), Button::Busy);
        assert_eq!(button(Install::Apps, false, false, Some(&v)), Button::NoXbox);
        assert_eq!(button(Install::Games, false, true, None), Button::NoVersion);
        assert_eq!(button(Install::Games, false, true, Some(&empty)), Button::NoVersion);
        assert_eq!(button(Install::Games, false, true, Some(&v)), Button::Ready);
        assert_eq!(apps()[2].install(), Install::ByHand);
    }

    #[test]
    fn progress_is_sent_now_and_then() {
        let mb = 1024 * 1024;
        assert!(progress_due(None, Phase::Downloading, 0, 0));
        assert!(!progress_due(Some((Phase::Downloading, 0)), Phase::Downloading, 1000, 100 * mb));
        assert!(progress_due(Some((Phase::Downloading, 0)), Phase::Downloading, mb, 100 * mb));
        // The size unknown: every 256 KB.
        assert!(!progress_due(Some((Phase::Downloading, 0)), Phase::Downloading, 1000, 0));
        assert!(progress_due(Some((Phase::Downloading, 0)), Phase::Downloading, 256 * 1024, 0));
        // A new phase, and the end, always.
        assert!(progress_due(Some((Phase::Downloading, 5)), Phase::Unpacking, 5, 0));
        assert!(progress_due(Some((Phase::Downloading, 99)), Phase::Downloading, 100, 100));
        assert!(!progress_due(Some((Phase::Downloading, 100)), Phase::Downloading, 100, 100));
    }

    #[test]
    fn staging_keeps_what_the_queue_still_needs() {
        let stage = PathBuf::from("C:/cfg/store-stage");
        let (a, b, c) = (stage.join("1-a"), stage.join("2-b"), stage.join("3-c"));
        let job = |src: PathBuf, cleanup: Option<PathBuf>| Job {
            id: 1,
            src: Loc::Local(src),
            dst: Loc::Remote(Remote::Ftp("x".into()), "/E/Apps/Cool".into()),
            is_dir: true,
            size: 0,
            state: JobState::Waiting,
            attempts: 0,
            staged: false,
            expanded: true,
            extracted: false,
            cleanup,
            check: Default::default(),
            bad_checks: 0,
        };
        let jobs = vec![
            job(a.join("Cool"), Some(a.clone())),
            // A file inside a folder whose own job is gone.
            job(b.join("Cool").join("default.xbe"), None),
        ];
        assert_eq!(leftovers(&[a.clone(), b.clone(), c.clone()], &jobs), vec![c.clone()]);
        assert_eq!(leftovers(&[a.clone(), c.clone()], &[]), [a, c]);
    }

    #[test]
    fn a_leftover_stage_is_removed_at_start() {
        let stage = std::env::temp_dir().join(format!("larnax-gui-stage-{}", fastrand::u64(..)));
        std::fs::create_dir_all(stage.join("1-a/Cool")).unwrap();
        std::fs::write(stage.join("1-a/Cool/default.xbe"), b"x").unwrap();
        std::fs::write(stage.join(".dl-v1-0"), b"half").unwrap();
        clean_stage(&stage, None);
        assert!(!stage.exists());
        clean_stage(&stage, None);
    }

    #[test]
    fn requests_name_the_full_path() {
        let r = Request {
            server: "x".into(),
            name: "Cool".into(),
            version: version("1.0", 1),
            target: "/E/Apps".into(),
            folder: "Cool".into(),
        };
        assert_eq!(r.path(), "/E/Apps/Cool");
        assert!(!Work::Idle.busy());
        assert!(Work::Checking("Cool".into()).busy());
    }
}
