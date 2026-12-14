//! The phosphor-green terminal look: colours, fonts and widget styling.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};

pub const BG: Color32 = Color32::from_rgb(0x02, 0x06, 0x04);
pub const PANEL: Color32 = Color32::from_rgb(0x04, 0x0d, 0x07);
pub const BAR: Color32 = Color32::from_rgb(0x03, 0x0a, 0x06);
pub const GREEN: Color32 = Color32::from_rgb(0x33, 0xff, 0x66);
pub const BRIGHT: Color32 = Color32::from_rgb(0x9d, 0xff, 0xb8);
pub const MID: Color32 = Color32::from_rgb(0x5f, 0xd1, 0x7f);
pub const DIM: Color32 = Color32::from_rgb(0x3c, 0x9e, 0x5c);
pub const LINE: Color32 = Color32::from_rgb(0x0e, 0x3d, 0x1e);
pub const XBOX: Color32 = Color32::from_rgb(0x10, 0x7c, 0x10);
pub const SEL_BG: Color32 = Color32::from_rgb(0x0a, 0x2a, 0x13);
pub const HEAD: Color32 = Color32::from_rgb(0xd4, 0xff, 0xe0);
pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xb0, 0x00);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x8a, 0x3d);

pub const BOLD: &str = "bold";

pub fn font(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn install(ctx: &egui::Context) {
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
        v.dark_mode = true;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, XBOX);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.extreme_bg_color = BG;
        v.text_edit_bg_color = Some(BG);
        v.faint_bg_color = PANEL;
        v.hyperlink_color = GREEN;
        v.warn_fg_color = AMBER;
        v.error_fg_color = ORANGE;
        v.selection.bg_fill = XBOX;
        v.selection.stroke = Stroke::new(1.0, BRIGHT);
        v.text_cursor.stroke = Stroke::new(2.0, GREEN);

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, GREEN);
        w.inactive.bg_fill = BG;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::new(1.0, XBOX);
        w.inactive.fg_stroke = Stroke::new(1.0, GREEN);
        w.hovered.bg_fill = SEL_BG;
        w.hovered.weak_bg_fill = SEL_BG;
        w.hovered.bg_stroke = Stroke::new(1.0, GREEN);
        w.hovered.fg_stroke = Stroke::new(1.0, BRIGHT);
        w.active.bg_fill = XBOX;
        w.active.weak_bg_fill = XBOX;
        w.active.bg_stroke = Stroke::new(1.0, GREEN);
        w.active.fg_stroke = Stroke::new(1.0, BG);
        w.open.bg_fill = SEL_BG;
        w.open.weak_bg_fill = SEL_BG;
        w.open.bg_stroke = Stroke::new(1.0, GREEN);
        w.open.fg_stroke = Stroke::new(1.0, BRIGHT);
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
    fn durations() {
        assert_eq!(duration(42), "0:42");
        assert_eq!(duration(130), "2:10");
        assert_eq!(duration(3909), "1:05:09");
    }
}
