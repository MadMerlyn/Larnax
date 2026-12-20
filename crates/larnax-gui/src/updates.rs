//! Telling the user about a newer Larnax, and (where `larnax_core::update`
//! can) installing it: the rules for when to look and what to show, the
//! header badge, and the update dialog. The app does the work on its own
//! threads (see `App::check_for_update` and `App::install_update`).

use eframe::egui::{
    self, Align2, FontId, Painter, Pos2, Rect, RichText, ScrollArea, Stroke, StrokeKind,
    vec2,
};
use larnax_core::update::{self, Release};

use crate::theme;

/// How long a successful check counts for before the next start looks again.
pub const CHECK_EVERY_SECS: u64 = 20 * 3600;

/// Whether to look for a newer release at start: the setting is on, the app
/// isn't offline, and the last successful check is old (or in the future,
/// when the clock has been put back).
pub fn check_due(enabled: bool, offline: bool, last_check: u64, now: u64) -> bool {
    enabled && !offline && (now < last_check || now - last_check >= CHECK_EVERY_SECS)
}

/// Whether the header shows the badge for `release`: not when the user
/// skipped this version (or a later one).
pub fn badge_shows(release: Option<&Release>, skipped: Option<&str>) -> bool {
    let Some(r) = release else {
        return false;
    };
    match skipped {
        None => true,
        Some(s) => s.trim_start_matches('v') != r.version && !update::newer(s, &r.version),
    }
}

/// Whether INSTALL AND RESTART is offered: this system can put a new
/// version in place, and the release has a file for it with a checksum.
pub fn install_offered(system_can_install: bool, release: &Release) -> bool {
    system_can_install && release.asset.is_some()
}

/// Where the badge and the status box go in the header. The title box ends
/// at `title_right`, the header's content ends at `right`; `status_w` and
/// `badge_w` are their widths. Returns whether the status box is drawn and
/// the badge's left edge, if it's drawn. The badge, when there is one, wins
/// over the status box when both don't fit; neither ever covers the title.
pub fn header_slots(
    title_right: f32,
    right: f32,
    status_w: f32,
    badge_w: Option<f32>,
) -> (bool, Option<f32>) {
    const GAP: f32 = 12.0;
    let status_fits = right - status_w > title_right + GAP;
    let Some(badge_w) = badge_w else {
        return (status_fits, None);
    };
    if status_fits {
        let left = right - status_w - GAP - badge_w;
        if left > title_right + GAP {
            return (true, Some(left));
        }
    }
    let left = right - badge_w;
    if left > title_right + GAP {
        (false, Some(left))
    } else {
        (status_fits, None)
    }
}

/// The badge's text and size.
pub struct Badge {
    galley: std::sync::Arc<egui::Galley>,
}

const BADGE_PAD: f32 = 8.0;
pub const BADGE_H: f32 = 22.0;

impl Badge {
    pub fn new(painter: &Painter, version: &str) -> Self {
        let text = t!("update-badge", version = version.to_string()).to_uppercase();
        let galley = painter.layout_no_wrap(text, theme::bold(12.0), theme::p().bg);
        Self { galley }
    }

    pub fn width(&self) -> f32 {
        self.galley.size().x + 2.0 * BADGE_PAD
    }

    /// Draws it in `rect`: the accent colour, brighter while hovered.
    pub fn paint(&self, painter: &Painter, rect: Rect, hovered: bool) {
        let p = theme::p();
        painter.rect_filled(rect, 0.0, if hovered { p.bright } else { p.xbox });
        let size = self.galley.size();
        painter.galley(
            Pos2::new(rect.left() + BADGE_PAD, rect.center().y - size.y / 2.0),
            self.galley.clone(),
            p.bg,
        );
    }
}

/// Where the update dialog is.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Showing the release and the buttons.
    Ready,
    /// INSTALL was pressed with transfers in the queue: asks once more.
    Confirm { transfers: usize },
    /// Downloading `got` bytes of `size` (then checking and installing).
    Downloading { got: u64, size: u64 },
    /// Installed: the app is closing and starting the new version.
    Restarting,
    /// Something went wrong; the buttons are back.
    Failed(String),
}

impl Stage {
    /// Busy: the dialog can't be closed or started again until it's done.
    pub fn busy(&self) -> bool {
        matches!(self, Stage::Downloading { .. } | Stage::Restarting)
    }
}

pub struct UpdateDialog {
    pub release: Release,
    pub stage: Stage,
}

pub enum UpdateAction {
    /// INSTALL AND RESTART; `confirmed` once the transfers warning was seen.
    Install { confirmed: bool },
    /// Back from the transfers warning.
    Back,
    OpenPage,
    Skip,
    Later,
}

impl UpdateDialog {
    pub fn new(release: Release) -> Self {
        Self {
            release,
            stage: Stage::Ready,
        }
    }

    /// Draws the dialog; `current` is this version, `can_install` whether
    /// this system can install by itself.
    pub fn ui(&self, ui: &mut egui::Ui, current: &str, can_install: bool) -> Option<UpdateAction> {
        let p = theme::p();
        let small = theme::font(12.0);
        let mut action = None;
        crate::app::title(ui, &t!("update-title"));
        ui.label(
            RichText::new(
                t!(
                    "update-available",
                    version = self.release.version.clone(),
                    current = current.to_string()
                )
                .to_uppercase(),
            )
            .color(p.bright),
        );
        ui.add_space(6.0);
        let frame = egui::Frame::NONE
            .stroke(Stroke::new(1.0, p.line))
            .inner_margin(egui::Margin::same(6));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.4).clamp(80.0, 280.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let notes = self.release.notes.trim();
                    let (text, color) = if notes.is_empty() {
                        (t!("update-no-notes"), p.dim)
                    } else {
                        (notes.replace('\r', ""), p.mid)
                    };
                    ui.add(egui::Label::new(RichText::new(text).color(color).font(small.clone())).wrap());
                });
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t!("update-trust")).color(p.dim).font(small.clone()));
        let offered = install_offered(can_install, &self.release);
        if !offered {
            let why = if can_install {
                t!("update-no-file")
            } else {
                t!("update-no-install")
            };
            ui.label(RichText::new(why).color(p.dim).font(small.clone()));
        }
        ui.add_space(10.0);
        match &self.stage {
            Stage::Confirm { transfers } => {
                ui.label(
                    RichText::new(t!("update-transfers", n = { *transfers })).color(p.amber),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t!("update-install")).clicked() {
                        action = Some(UpdateAction::Install { confirmed: true });
                    }
                    if ui.button(t!("dialog-cancel")).clicked() {
                        action = Some(UpdateAction::Back);
                    }
                });
            }
            Stage::Downloading { got, size } => {
                let text = if got >= size {
                    t!("update-installing")
                } else {
                    t!(
                        "update-downloading",
                        got = theme::size(*got),
                        size = theme::size(*size)
                    )
                };
                progress(ui, *got, *size, &text.to_uppercase(), small.clone());
            }
            Stage::Restarting => {
                ui.label(RichText::new(t!("update-restarting").to_uppercase()).color(p.green));
            }
            Stage::Ready | Stage::Failed(_) => {
                if let Stage::Failed(e) = &self.stage {
                    ui.add(egui::Label::new(RichText::new(format!("⚠ {e}")).color(p.amber)).wrap());
                    ui.add_space(6.0);
                }
                ui.horizontal_wrapped(|ui| {
                    if offered && ui.button(t!("update-install")).clicked() {
                        action = Some(UpdateAction::Install { confirmed: false });
                    }
                    if ui.button(t!("update-open-page")).clicked() {
                        action = Some(UpdateAction::OpenPage);
                    }
                    if ui.button(t!("update-skip")).clicked() {
                        action = Some(UpdateAction::Skip);
                    }
                    if ui.button(t!("update-later")).clicked() {
                        action = Some(UpdateAction::Later);
                    }
                });
            }
        }
        action
    }
}

/// A bar in the queue's style with `text` under it (also the store's).
pub fn progress(ui: &mut egui::Ui, got: u64, size: u64, text: &str, font: FontId) {
    let p = theme::p();
    let frac = if size == 0 {
        0.0
    } else {
        (got as f32 / size as f32).clamp(0.0, 1.0)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, p.bg);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
    if frac > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
        painter.rect_filled(fill, 0.0, p.green);
    }
    ui.add_space(4.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), egui::Sense::hover());
    ui.painter().text(
        Pos2::new(row.left(), row.center().y),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        p.mid,
    );
    ui.painter().text(
        Pos2::new(row.right(), row.center().y),
        Align2::RIGHT_CENTER,
        format!("{}%", (frac * 100.0) as u32),
        font,
        p.mid,
    );
}

/// Whether a download's progress is worth a message to the window: every
/// half percent but at least 256 KB apart, and at the end.
pub fn progress_step(last_sent: u64, got: u64, size: u64) -> bool {
    got >= size || got.saturating_sub(last_sent) >= (size / 200).max(256 * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use larnax_core::update::Asset;

    fn release(version: &str, asset: bool) -> Release {
        Release {
            version: version.into(),
            notes: String::new(),
            page: "https://github.com/MadMerlyn/Larnax/releases/tag/v0.6.0".into(),
            asset: asset.then(|| Asset {
                name: format!("Larnax-{version}-windows-x64.zip"),
                url: "u".into(),
                size: 1,
                sha256: "0".repeat(64),
            }),
        }
    }

    #[test]
    fn checks_at_most_every_twenty_hours() {
        let h = 3600;
        assert!(check_due(true, false, 0, 1_000_000));
        assert!(check_due(true, false, 100 * h, 120 * h));
        assert!(!check_due(true, false, 100 * h, 119 * h));
        // Off, or offline: never.
        assert!(!check_due(false, false, 0, 1_000_000));
        assert!(!check_due(true, true, 0, 1_000_000));
        // The clock was put back: check.
        assert!(check_due(true, false, 200 * h, 100 * h));
    }

    #[test]
    fn a_skipped_version_hides_the_badge_until_a_newer_one() {
        let r = release("0.6.0", true);
        assert!(!badge_shows(None, None));
        assert!(badge_shows(Some(&r), None));
        assert!(!badge_shows(Some(&r), Some("0.6.0")));
        assert!(!badge_shows(Some(&r), Some("v0.6.0")));
        // Skipped a later one (the newest went away): still hidden.
        assert!(!badge_shows(Some(&r), Some("0.7.0")));
        // Skipped an older one: this one shows.
        assert!(badge_shows(Some(&r), Some("0.5.9")));
        // Something odd stored: only that exact version is hidden.
        assert!(badge_shows(Some(&r), Some("junk")));
    }

    #[test]
    fn install_needs_a_capable_system_and_a_checked_file() {
        assert!(install_offered(true, &release("0.6.0", true)));
        assert!(!install_offered(true, &release("0.6.0", false)));
        assert!(!install_offered(false, &release("0.6.0", true)));
    }

    #[test]
    fn header_makes_room_for_the_badge() {
        // Plenty of room: both, the badge just left of the status box.
        assert_eq!(header_slots(400.0, 1260.0, 450.0, Some(110.0)), (true, Some(688.0)));
        // No badge: as before.
        assert_eq!(header_slots(400.0, 1260.0, 450.0, None), (true, None));
        assert_eq!(header_slots(400.0, 800.0, 450.0, None), (false, None));
        // Room for one: the badge, at the right.
        assert_eq!(header_slots(400.0, 900.0, 450.0, Some(110.0)), (false, Some(790.0)));
        // Room for neither: neither (the status box didn't fit either).
        assert_eq!(header_slots(400.0, 500.0, 450.0, Some(110.0)), (false, None));
    }

    #[test]
    fn progress_messages_are_spaced_out() {
        let size = 20 * 1024 * 1024;
        assert!(!progress_step(0, 64 * 1024, size));
        assert!(!progress_step(0, size / 100, size));
        assert!(progress_step(0, size / 50, size));
        assert!(progress_step(0, 300 * 1024 * 1024 / 150, 300 * 1024 * 1024));
        assert!(progress_step(size - 10, size, size));
        // Small files: at least every 256 KB.
        assert!(!progress_step(0, 100 * 1024, 1024 * 1024));
        assert!(progress_step(0, 256 * 1024, 1024 * 1024));
    }

    #[test]
    fn busy_stages_hold_the_dialog() {
        assert!(Stage::Downloading { got: 0, size: 1 }.busy());
        assert!(Stage::Restarting.busy());
        assert!(!Stage::Ready.busy());
        assert!(!Stage::Failed("x".into()).busy());
        assert!(!Stage::Confirm { transfers: 2 }.busy());
    }
}
