//! The search dialog (Alt+F7): finds files and folders in the Xbins index
//! as you type. The search itself runs on a worker thread (a big index
//! takes a moment), shortly after typing stops.

use eframe::egui::{
    self, Align2, Color32, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, vec2,
};
use larnax_core::index::{Hit, Stats};

use crate::theme;

/// The most results shown.
pub const LIMIT: usize = 500;
/// "New" means first seen within this many days.
pub const NEW_DAYS: u64 = 14;
/// Typing must stop this long before a search starts.
const SETTLE_SECS: f64 = 0.15;
const ROW_H: f32 = 20.0;

pub struct Search {
    pub query: String,
    /// Only what turned up in the last [`NEW_DAYS`] days.
    pub new_only: bool,
    pub hits: Vec<Hit>,
    pub selected: usize,
    /// Bumped for every search started; older results are dropped.
    pub generation: u64,
    /// When the query last changed and hasn't been searched for yet.
    pub edited_at: Option<f64>,
    pub searching: bool,
    scroll_to_selected: bool,
}

/// What the user asked the dialog to do.
pub enum SearchAction {
    /// Show the selected hit in an Xbins pane.
    GoTo(Hit),
    /// Queue the selected hit, to the pane that isn't Xbins.
    Copy(Hit),
    Close,
}

/// What the dialog needs to know about the index.
pub struct IndexView {
    pub loaded: bool,
    pub stats: Stats,
    pub crawling: bool,
    pub crawl_on: bool,
    pub now: u64,
}

impl Search {
    pub fn new(now: f64) -> Self {
        Self {
            query: String::new(),
            new_only: false,
            hits: Vec::new(),
            selected: 0,
            generation: 0,
            edited_at: Some(now),
            searching: false,
            scroll_to_selected: false,
        }
    }

    /// True when a search should start now (typing has settled).
    pub fn due(&self, now: f64) -> bool {
        self.edited_at.is_some_and(|t| now - t >= SETTLE_SECS)
    }

    /// Results for search `generation` arrived.
    pub fn results(&mut self, generation: u64, hits: Vec<Hit>) {
        if generation != self.generation {
            return;
        }
        self.hits = hits;
        self.selected = 0;
        self.searching = false;
        self.scroll_to_selected = true;
    }

    fn move_selection(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let last = self.hits.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
        self.scroll_to_selected = true;
    }

    /// Draws the dialog's contents. `focus`: put the cursor in the box.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        focus: bool,
        index: &IndexView,
        now: f64,
    ) -> Option<SearchAction> {
        let mut action = None;
        // The list keys work while typing; take them before the text box does.
        let (up, down, page_up, page_down, enter, copy) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::PageUp),
                i.consume_key(Modifiers::NONE, Key::PageDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::F5),
            )
        });
        let page = 12;
        if up {
            self.move_selection(-1);
        }
        if down {
            self.move_selection(1);
        }
        if page_up {
            self.move_selection(-page);
        }
        if page_down {
            self.move_selection(page);
        }
        let chosen = self.hits.get(self.selected).cloned();
        if enter && let Some(h) = &chosen {
            action = Some(SearchAction::GoTo(h.clone()));
        }
        if copy && let Some(h) = &chosen {
            action = Some(SearchAction::Copy(h.clone()));
        }

        crate::app::title(ui, &t!("search-title"));
        let r = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text(RichText::new(t!("search-hint")).color(theme::p().line))
                .desired_width(f32::INFINITY),
        );
        if focus {
            r.request_focus();
        }
        if r.changed() {
            self.edited_at = Some(now);
        }
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.new_only, t!("search-new", days = NEW_DAYS))
                .changed()
            {
                self.edited_at = Some(now);
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(stats_line(index))
                .color(theme::p().dim)
                .font(theme::font(12.0)),
        );
        ui.add_space(6.0);

        let list_h = (ui.ctx().content_rect().height() * 0.55).clamp(160.0, 560.0);
        let frame = egui::Frame::NONE
            .stroke(Stroke::new(1.0, theme::p().line))
            .inner_margin(egui::Margin::same(4));
        frame.show(ui, |ui| {
            ui.set_min_height(list_h);
            ui.set_width(ui.available_width());
            if self.hits.is_empty() {
                let text = if !index.loaded {
                    t!("search-loading")
                } else if index.stats.folders == 0 {
                    t!("search-empty-index")
                } else if self.searching || self.edited_at.is_some() {
                    String::new()
                } else if self.query.trim().is_empty() && !self.new_only {
                    t!("search-type")
                } else {
                    t!("search-none")
                };
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(text).color(theme::p().dim)).wrap());
                return;
            }
            ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show_rows(ui, ROW_H, self.hits.len(), |ui, range| {
                    for i in range {
                        let selected = i == self.selected;
                        let resp = hit_row(ui, &self.hits[i], selected, index.now);
                        if selected && self.scroll_to_selected {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() {
                            self.selected = i;
                        }
                        if resp.double_clicked() {
                            action = Some(SearchAction::GoTo(self.hits[i].clone()));
                        }
                    }
                });
            self.scroll_to_selected = false;
        });
        if self.hits.len() >= LIMIT {
            ui.label(
                RichText::new(t!("search-more", n = LIMIT))
                    .color(theme::p().dim)
                    .font(theme::font(12.0)),
            );
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let some = chosen.is_some();
            if ui
                .add_enabled(some, egui::Button::new(t!("search-go")))
                .clicked()
                && let Some(h) = &chosen
            {
                action = Some(SearchAction::GoTo(h.clone()));
            }
            if ui
                .add_enabled(some, egui::Button::new(t!("search-copy")))
                .clicked()
                && let Some(h) = &chosen
            {
                action = Some(SearchAction::Copy(h.clone()));
            }
            if ui.button(t!("dialog-close")).clicked() {
                action = Some(SearchAction::Close);
            }
        });
        action
    }
}

fn stats_line(index: &IndexView) -> String {
    if !index.loaded {
        return t!("search-loading");
    }
    let s = &index.stats;
    let mut line = t!(
        "search-stats",
        folders = group(s.folders as u64),
        files = group(s.files as u64),
        size = theme::size(s.bytes)
    );
    if s.unlisted > 0 {
        line += &format!(" · {}", t!("search-unlisted", n = group(s.unlisted as u64)));
    }
    if index.crawling {
        line += &format!(" · {}", t!("search-crawling"));
    } else if !index.crawl_on {
        line += &format!(" · {}", t!("search-crawl-off"));
    }
    line
}

/// 1234567 → "1,234,567".
pub fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 640123 → "640K".
pub fn compact(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..10_000 => format!("{:.1}K", n as f64 / 1e3),
        10_000..1_000_000 => format!("{}K", n / 1_000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn hit_row(ui: &mut egui::Ui, hit: &Hit, selected: bool, now: u64) -> egui::Response {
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
    let e = &hit.entry;
    let size = if e.is_dir {
        "<DIR>".to_string()
    } else {
        theme::size(e.size)
    };
    let size_w = 86.0;
    painter.text(
        Pos2::new(rect.left() + 4.0 + size_w, y),
        Align2::RIGHT_CENTER,
        size,
        font.clone(),
        p.dim,
    );
    let mut x = rect.left() + size_w + 16.0;
    let is_new = e.first_seen > 0 && e.first_seen + NEW_DAYS * 86_400 > now;
    if is_new {
        let tag = t!("search-new-tag");
        let g = painter.layout_no_wrap(tag, theme::bold(11.0), p.bg);
        let tag_rect = Rect::from_min_size(
            Pos2::new(x, y - g.size().y / 2.0 - 1.0),
            g.size() + vec2(8.0, 2.0),
        );
        painter.rect_filled(tag_rect, 0.0, p.amber);
        painter.galley(tag_rect.min + vec2(4.0, 1.0), g, p.bg);
        x = tag_rect.right() + 8.0;
    }
    let name_color = if e.is_dir { p.green } else { p.mid };
    let name = if e.is_dir {
        format!("{}/", e.name)
    } else {
        e.name.clone()
    };
    let name_g = painter.layout_no_wrap(
        name,
        font.clone(),
        if selected { p.bright } else { name_color },
    );
    let name_w = name_g.size().x.min(rect.right() - x - 4.0);
    painter
        .with_clip_rect(Rect::from_min_max(
            Pos2::new(x, rect.top()),
            Pos2::new(x + name_w, rect.bottom()),
        ))
        .galley(
            Pos2::new(x, y - name_g.size().y / 2.0),
            name_g,
            Color32::PLACEHOLDER,
        );
    x += name_w + 14.0;
    // The folder it's in, cut from the left if it doesn't fit.
    let room = rect.right() - x - 4.0;
    if room > 40.0 {
        let mut job = egui::text::LayoutJob::single_section(
            hit.folder.clone(),
            egui::TextFormat::simple(theme::font(12.0), p.dim),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let g = painter.layout_job(job);
        painter.galley(Pos2::new(x, y - g.size().y / 2.0), g, p.dim);
    }
    resp.on_hover_text(hit.path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        assert_eq!(group(0), "0");
        assert_eq!(group(1234), "1,234");
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(compact(999), "999");
        assert_eq!(compact(1500), "1.5K");
        assert_eq!(compact(640_123), "640K");
        assert_eq!(compact(2_500_000), "2.5M");
    }
}
