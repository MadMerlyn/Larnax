//! The look: palettes (phosphor dark, paper, LCD), fonts and widget styling.

use std::cell::Cell;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};

/// The colours of one look. The rain and every widget draw from the
/// current palette, so switching theme recolours everything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Window background.
    pub bg: Color32,
    /// Panes and dialogs.
    pub panel: Color32,
    /// The function-key bar.
    pub bar: Color32,
    /// Main text, folders.
    pub green: Color32,
    /// Emphasis: titles, selected text.
    pub bright: Color32,
    /// Files, secondary text.
    pub mid: Color32,
    /// Labels, hints, dates.
    pub dim: Color32,
    /// Rules and borders.
    pub line: Color32,
    /// The accent: selection, keys, buttons. Text on it uses `bg`.
    pub xbox: Color32,
    pub sel_bg: Color32,
    /// The leading character of each rain column.
    pub head: Color32,
    pub amber: Color32,
    pub orange: Color32,
    /// How strongly the rain shows behind things (1.0 in the dark theme).
    pub rain: f32,
    /// Leading characters glow (on a dark screen) or not (on a light one).
    pub glow: bool,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Phosphor green on black.
pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x020604),
    panel: rgb(0x040d07),
    bar: rgb(0x030a06),
    green: rgb(0x33ff66),
    bright: rgb(0x9dffb8),
    mid: rgb(0x5fd17f),
    dim: rgb(0x3c9e5c),
    line: rgb(0x0e3d1e),
    xbox: rgb(0x107c10),
    sel_bg: rgb(0x0a2a13),
    head: rgb(0xd4ffe0),
    amber: rgb(0xffb000),
    orange: rgb(0xff8a3d),
    rain: 1.0,
    glow: true,
};

/// Ink on paper: dark green on warm off-white, the rain faint as a watermark.
pub const PAPER: Palette = Palette {
    dark: false,
    bg: rgb(0xf3f0e6),
    panel: rgb(0xfaf8f2),
    bar: rgb(0xe9e4d6),
    green: rgb(0x1c5a2a),
    bright: rgb(0x0b3416),
    mid: rgb(0x2f5f3a),
    dim: rgb(0x566b58),
    line: rgb(0xd2d8c6),
    xbox: rgb(0x107c10),
    sel_bg: rgb(0xd6e8cf),
    head: rgb(0x0b3416),
    amber: rgb(0x8a5200),
    orange: rgb(0xa8401a),
    rain: 0.35,
    glow: false,
};

/// A handheld's LCD: near-black ink on grey-green, rain like LCD segments.
pub const LCD: Palette = Palette {
    dark: false,
    bg: rgb(0xb9c49f),
    panel: rgb(0xc4ceab),
    bar: rgb(0xaab694),
    green: rgb(0x1f2c12),
    bright: rgb(0x0e1607),
    mid: rgb(0x2f3d1f),
    dim: rgb(0x3d4a2b),
    line: rgb(0x94a27c),
    xbox: rgb(0x24461a),
    sel_bg: rgb(0xa8b78c),
    head: rgb(0x0e1607),
    amber: rgb(0x5c3d00),
    orange: rgb(0x6e2410),
    rain: 0.6,
    glow: false,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dark,
    Paper,
    Lcd,
    /// Dark or light as the system is set; light is the last light theme chosen.
    System,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Dark, Theme::Paper, Theme::Lcd, Theme::System];

    pub fn is_light(self) -> bool {
        matches!(self, Theme::Paper | Theme::Lcd)
    }

    /// The theme to show: `System` becomes Dark or `light`, following the
    /// system's setting (Dark when it's unknown).
    pub fn resolve(self, system: Option<egui::Theme>, light: Theme) -> Theme {
        match self {
            Theme::System if system == Some(egui::Theme::Light) && light.is_light() => light,
            Theme::System if system == Some(egui::Theme::Light) => Theme::Lcd,
            Theme::System => Theme::Dark,
            t => t,
        }
    }

    pub fn label(self) -> String {
        match self {
            Theme::Dark => t!("theme-dark"),
            Theme::Paper => t!("theme-paper"),
            Theme::Lcd => t!("theme-lcd"),
            Theme::System => t!("theme-system"),
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            Theme::Dark => DARK,
            Theme::Paper => PAPER,
            Theme::Lcd => LCD,
            Theme::System => DARK,
        }
    }
}

thread_local! {
    static CURRENT: Cell<Palette> = const { Cell::new(DARK) };
}

/// The palette in use. The UI draws on one thread, which owns it.
pub fn p() -> Palette {
    CURRENT.with(Cell::get)
}

pub const BOLD: &str = "bold";

pub fn font(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn install(ctx: &egui::Context, theme: Theme) {
    install_fonts(ctx);
    apply(ctx, theme);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "jbm".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMonoNL-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jbm-bold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMonoNL-ExtraBold.ttf"
        ))),
    );
    // JetBrains Mono first everywhere; egui's own fonts stay as fallbacks.
    for family in [FontFamily::Monospace, FontFamily::Proportional] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "jbm".into());
    }
    let mut bold_list = vec!["jbm-bold".to_string()];
    bold_list.extend(fonts.families[&FontFamily::Monospace].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_list);
    ctx.set_fonts(fonts);
}

/// Switches to `theme`: the palette and every widget's colours.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    let c = theme.palette();
    CURRENT.with(|cur| cur.set(c));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, font(20.0)),
            (TextStyle::Body, font(13.0)),
            (TextStyle::Button, font(13.0)),
            (TextStyle::Monospace, font(13.0)),
            (TextStyle::Small, font(11.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 24.0;

        let v = &mut style.visuals;
        v.dark_mode = c.dark;
        v.panel_fill = c.bg;
        v.window_fill = c.panel;
        v.window_stroke = Stroke::new(1.0, c.xbox);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.extreme_bg_color = c.bg;
        v.text_edit_bg_color = Some(c.bg);
        v.faint_bg_color = c.panel;
        v.hyperlink_color = c.green;
        v.warn_fg_color = c.amber;
        v.error_fg_color = c.orange;
        v.selection.bg_fill = c.xbox;
        v.selection.stroke = Stroke::new(1.0, c.bright);
        v.text_cursor.stroke = Stroke::new(2.0, c.green);

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c.panel;
        w.noninteractive.weak_bg_fill = c.panel;
        w.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
        w.noninteractive.fg_stroke = Stroke::new(1.0, c.green);
        w.inactive.bg_fill = c.bg;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::new(1.0, c.xbox);
        w.inactive.fg_stroke = Stroke::new(1.0, c.green);
        w.hovered.bg_fill = c.sel_bg;
        w.hovered.weak_bg_fill = c.sel_bg;
        w.hovered.bg_stroke = Stroke::new(1.0, c.green);
        w.hovered.fg_stroke = Stroke::new(1.0, c.bright);
        w.active.bg_fill = c.xbox;
        w.active.weak_bg_fill = c.xbox;
        w.active.bg_stroke = Stroke::new(1.0, c.green);
        w.active.fg_stroke = Stroke::new(1.0, c.bg);
        w.open.bg_fill = c.sel_bg;
        w.open.weak_bg_fill = c.sel_bg;
        w.open.bg_stroke = Stroke::new(1.0, c.green);
        w.open.fg_stroke = Stroke::new(1.0, c.bright);
        for wv in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            wv.corner_radius = CornerRadius::ZERO;
            wv.expansion = 0.0;
        }
    });
}

/// "4.1 KB", "2.8 MB": sizes as the panes and queue show them.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    format!("{v:.1} {}", UNITS[unit])
}

pub fn rate(bytes_per_sec: f64) -> String {
    format!("{}/s", size(bytes_per_sec.max(0.0) as u64))
}

/// "0:42", "2:10", "1:05:09".
pub fn duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_the_mockup() {
        assert_eq!(size(512), "512 B");
        assert_eq!(size(4198), "4.1 KB");
        assert_eq!(size(2_936_013), "2.8 MB");
    }

    #[test]
    fn system_follows_the_os() {
        use eframe::egui::Theme as Os;
        assert_eq!(
            Theme::System.resolve(Some(Os::Dark), Theme::Paper),
            Theme::Dark
        );
        assert_eq!(
            Theme::System.resolve(Some(Os::Light), Theme::Paper),
            Theme::Paper
        );
        assert_eq!(
            Theme::System.resolve(Some(Os::Light), Theme::Dark),
            Theme::Lcd
        );
        assert_eq!(Theme::System.resolve(None, Theme::Lcd), Theme::Dark);
        assert_eq!(
            Theme::Paper.resolve(Some(Os::Dark), Theme::Lcd),
            Theme::Paper
        );
    }

    #[test]
    fn durations() {
        assert_eq!(duration(42), "0:42");
        assert_eq!(duration(130), "2:10");
        assert_eq!(duration(3909), "1:05:09");
    }
}
