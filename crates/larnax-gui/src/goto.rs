//! The go-to-folder popup (Ctrl+G) for a pane showing an Xbox: the folders
//! where games and apps live on its drives, found once per server (see
//! `larnax_core::folders`), with the free space on each drive.

use eframe::egui::{
    self, Align2, Color32, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, vec2,
};
use larnax_core::engine::ServerId;
use larnax_core::folders::{Folder, Found, Kind};

use crate::theme;

const ROW_H: f32 = 20.0;

/// What is known about an Xbox's folders.
#[derive(Clone)]
pub enum Folders {
    Searching,
    Failed(String),
    Found(Found),
}

impl Folders {
    /// Bytes free on the drive `path` is on, if known.
    pub fn free_at(&self, path: &str) -> Option<u64> {
        match self {
            Folders::Found(f) => drive_of(path).and_then(|d| f.free.get(&d).copied()),
            _ => None,
        }
    }
}

/// The popup: which pane and server it's for, and the selected row.
pub struct GoTo {
    pub pane: usize,
    pub server: ServerId,
    pub selected: usize,
    scroll_to_selected: bool,
}

/// What the user asked the popup to do.
pub enum GoAction {
    /// Open this folder in the pane (making it first if it's a suggestion).
    Open(Folder),
    /// Look for the folders again.
    Refresh,
    Close,
}

impl GoTo {
    pub fn new(pane: usize, server: ServerId) -> Self {
        Self {
            pane,
            server,
            selected: 0,
            scroll_to_selected: true,
        }
    }

    fn move_selection(&mut self, delta: isize, n: usize) {
        if n == 0 {
            return;
        }
        let last = n as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
        self.scroll_to_selected = true;
    }

    /// Draws the popup's contents for `server_name`'s `state`.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        server_name: &str,
        state: Option<&Folders>,
    ) -> Option<GoAction> {
        let mut action = None;
        let folders: &[Folder] = match state {
            Some(Folders::Found(f)) => &f.folders,
            _ => &[],
        };
        let n = folders.len();
        if self.selected >= n {
            self.selected = n.saturating_sub(1);
        }
        let (up, down, page_up, page_down, home, end, enter, refresh) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::PageUp),
                i.consume_key(Modifiers::NONE, Key::PageDown),
                i.consume_key(Modifiers::NONE, Key::Home),
                i.consume_key(Modifiers::NONE, Key::End),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::R),
            )
        });
        let page = 12;
        if up {
            self.move_selection(-1, n);
        }
        if down {
            self.move_selection(1, n);
        }
        if page_up {
            self.move_selection(-page, n);
        }
        if page_down {
            self.move_selection(page, n);
        }
        if home {
            self.move_selection(-(n as isize), n);
        }
        if end {
            self.move_selection(n as isize, n);
        }
        let chosen = folders.get(self.selected).cloned();
        if enter && let Some(f) = &chosen {
            action = Some(GoAction::Open(f.clone()));
        }
        if refresh && !matches!(state, Some(Folders::Searching)) {
            action = Some(GoAction::Refresh);
        }

        crate::app::title(ui, &t!("goto-title", server = server_name.to_uppercase()));
        let list_h = (ROW_H * n.max(4) as f32 + 8.0).min(ui.ctx().content_rect().height() * 0.55);
        let frame = egui::Frame::NONE
            .stroke(Stroke::new(1.0, theme::p().line))
            .inner_margin(egui::Margin::same(4));
        frame.show(ui, |ui| {
            ui.set_min_height(list_h);
            ui.set_width(ui.available_width());
            if folders.is_empty() {
                let (text, color) = match state {
                    None | Some(Folders::Searching) => {
                        (t!("goto-searching").to_uppercase(), theme::p().dim)
                    }
                    Some(Folders::Failed(e)) => (format!("⚠ {e}"), theme::p().amber),
                    Some(Folders::Found(_)) => (t!("goto-none"), theme::p().dim),
                };
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                return;
            }
            ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show_rows(ui, ROW_H, n, |ui, range| {
                    for i in range {
                        let selected = i == self.selected;
                        let resp = folder_row(ui, &folders[i], selected);
                        if selected && self.scroll_to_selected {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() {
                            self.selected = i;
                        }
                        if resp.double_clicked() {
                            action = Some(GoAction::Open(folders[i].clone()));
                        }
                    }
                });
            self.scroll_to_selected = false;
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(chosen.is_some(), egui::Button::new(t!("goto-open")))
                .clicked()
                && let Some(f) = &chosen
            {
                action = Some(GoAction::Open(f.clone()));
            }
            let searching = matches!(state, Some(Folders::Searching));
            if ui
                .add_enabled(!searching, egui::Button::new(t!("goto-refresh")))
                .clicked()
            {
                action = Some(GoAction::Refresh);
            }
            if ui.button(t!("dialog-close")).clicked() {
                action = Some(GoAction::Close);
            }
        });
        action
    }
}

fn kind_tag(kind: Kind) -> String {
    match kind {
        Kind::Games => t!("goto-kind-games"),
        Kind::Apps => t!("goto-kind-apps"),
        Kind::Other => t!("goto-kind-other"),
    }
    .to_uppercase()
}

fn folder_row(ui: &mut egui::Ui, f: &Folder, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let painter = ui.painter_at(rect);
    let p = theme::p();
    if selected {
        painter.rect_filled(rect, 0.0, p.sel_bg);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, p.xbox), StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 0.0, p.sel_bg.gamma_multiply(0.5));
    }
    let font = theme::font(13.0);
    let y = rect.center().y;
    // The kind, as a tag in a fixed-width column.
    let tag_w = 64.0;
    painter.text(
        Pos2::new(rect.left() + 6.0, y),
        Align2::LEFT_CENTER,
        kind_tag(f.kind),
        theme::bold(11.0),
        p.dim,
    );
    // Free space (or NEW for a folder not made yet), right-aligned.
    let right = if f.exists {
        f.free.map(free_label).unwrap_or_default()
    } else {
        t!("goto-new").to_uppercase()
    };
    let mut right_w = 0.0;
    if !right.is_empty() {
        let g = painter.layout_no_wrap(right, theme::bold(11.0), p.bg);
        right_w = g.size().x + 8.0;
        let tag_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 4.0 - right_w, y - g.size().y / 2.0 - 1.0),
            g.size() + vec2(8.0, 2.0),
        );
        if f.exists {
            painter.galley(tag_rect.min + vec2(4.0, 1.0), g, p.dim);
        } else {
            painter.rect_filled(tag_rect, 0.0, p.amber);
            painter.galley(tag_rect.min + vec2(4.0, 1.0), g, p.bg);
        }
    }
    let x = rect.left() + 6.0 + tag_w;
    let room = (rect.right() - 4.0 - right_w - 10.0 - x).max(0.0);
    let color = if selected {
        p.bright
    } else if f.exists {
        p.green
    } else {
        p.mid
    };
    let mut job = egui::text::LayoutJob::single_section(
        format!("{}/", f.path.trim_end_matches('/')),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let g = painter.layout_job(job);
    painter.galley(Pos2::new(x, y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    resp
}

/// "3.7 GB FREE".
pub fn free_label(bytes: u64) -> String {
    t!("goto-free", size = theme::size(bytes)).to_uppercase()
}

/// The drive a path on an Xbox's FTP server is on: "/E/Games" → E,
/// "/f:/Apps" → F. None at the top, or when the first part isn't a letter.
pub fn drive_of(path: &str) -> Option<char> {
    let first = path.trim_start_matches('/').split('/').next()?;
    let mut chars = first.trim_end_matches(':').chars();
    let letter = chars.next()?;
    (letter.is_ascii_alphabetic() && chars.next().is_none()).then(|| letter.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_from_path() {
        assert_eq!(drive_of("/E/Games"), Some('E'));
        assert_eq!(drive_of("/e"), Some('E'));
        assert_eq!(drive_of("/F:/Apps/x"), Some('F'));
        assert_eq!(drive_of("/"), None);
        assert_eq!(drive_of(""), None);
        assert_eq!(drive_of("/Games"), None);
    }

    #[test]
    fn free_space_reads_in_gigabytes() {
        assert_eq!(theme::size(3_972_844_748), "3.7 GB");
        assert_eq!(theme::size(512 * 1024 * 1024), "512.0 MB");
    }

    #[test]
    fn free_space_by_drive() {
        let mut found = Found::default();
        found.free.insert('E', 4_000_000_000);
        let state = Folders::Found(found);
        assert_eq!(state.free_at("/E/Games"), Some(4_000_000_000));
        assert_eq!(state.free_at("/F/Games"), None);
        assert_eq!(state.free_at("/"), None);
        assert_eq!(Folders::Searching.free_at("/E"), None);
    }
}
