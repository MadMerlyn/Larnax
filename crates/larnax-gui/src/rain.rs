//! Code rain, text that decodes into place, and the motion setting.

use std::sync::Arc;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use eframe::egui::{
    self, Align2, Color32, ColorImage, Id, Mesh, Painter, Pos2, Rect, Shape, TextureHandle,
    TextureOptions, vec2,
};
use serde::{Deserialize, Serialize};

use crate::theme;

/// What the rain is made of: katakana (drawn mirrored), digits and a few
/// symbols, from M PLUS 1 Code (subset to just these).
const RAIN_CHARS: &str = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン0123456789:.=*+-<>|Z";
const KATAKANA: usize = 46;
/// Atlas slot size and the glyph size inside it, in pixels.
const SLOT: usize = 64;
const GLYPH_PX: f32 = 40.0;

/// Characters the decode effect flickers through. JetBrains Mono has all of
/// them, so decoding text keeps its width.
const GLYPHS: &[char] = &[
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'C', 'E', 'F', 'K', 'M', 'R', 'X', 'Z',
    ':', '=', '*', '+', '<', '>', '|', '¦', 'Σ', 'Δ', 'Ξ', 'Ψ', 'Ω', 'λ', 'Ж', 'Я', 'Ю', 'Б', 'Д',
    'Л', 'Ф', 'Ш', 'ʎ', 'Ɐ', 'ƨ', '╎', '┼',
];

pub fn glyph() -> char {
    GLYPHS[fastrand::usize(..GLYPHS.len())]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    Full,
    Subtle,
    Off,
}

impl Motion {
    pub const ALL: [Motion; 3] = [Motion::Full, Motion::Subtle, Motion::Off];

    pub fn label(self) -> String {
        match self {
            Motion::Full => t!("motion-full"),
            Motion::Subtle => t!("motion-subtle"),
            Motion::Off => t!("motion-off"),
        }
    }
}

/// What the motion setting and the system's reduce-motion option allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionPolicy {
    /// Draw rain at all.
    pub rain: bool,
    /// Animate it (otherwise it is a still frame).
    pub animate: bool,
    /// How bright the rain is.
    pub strength: f32,
    /// Names decode in, deleted names fall away, errors glitch.
    pub effects: bool,
}

impl MotionPolicy {
    pub fn new(motion: Motion, system_reduce: bool) -> Self {
        let p = match motion {
            Motion::Full => Self {
                rain: true,
                animate: true,
                strength: 1.0,
                effects: true,
            },
            Motion::Subtle => Self {
                rain: true,
                animate: true,
                strength: 0.45,
                effects: false,
            },
            Motion::Off => Self {
                rain: false,
                animate: false,
                strength: 0.0,
                effects: false,
            },
        };
        if system_reduce {
            Self {
                animate: false,
                effects: false,
                ..p
            }
        } else {
            p
        }
    }
}

/// The rain glyphs drawn once into a texture, with a blurred copy for glow.
pub struct Atlas {
    tex: TextureHandle,
    glow: TextureHandle,
    cols: usize,
    rows: usize,
}

impl Atlas {
    fn count() -> usize {
        RAIN_CHARS.chars().count()
    }

    fn uv(&self, i: usize) -> Rect {
        let (cx, cy) = (i % self.cols, i / self.cols);
        let (w, h) = (self.cols as f32, self.rows as f32);
        let r = Rect::from_min_size(
            Pos2::new(cx as f32 / w, cy as f32 / h),
            vec2(1.0 / w, 1.0 / h),
        );
        if i < KATAKANA {
            // Mirrored, as code rain traditionally is.
            Rect::from_min_max(Pos2::new(r.max.x, r.min.y), Pos2::new(r.min.x, r.max.y))
        } else {
            r
        }
    }
}

fn atlas_id() -> Id {
    Id::unique("rain-atlas")
}

/// Renders the rain glyphs into textures. Call once at start-up.
pub fn install_atlas(ctx: &egui::Context) {
    let font = FontRef::try_from_slice(include_bytes!("../assets/fonts/MPLUS1Code-Rain.ttf"))
        .expect("bundled rain font");
    let scaled = font.as_scaled(PxScale::from(GLYPH_PX));
    let n = Atlas::count();
    let cols = 10;
    let rows = n.div_ceil(cols);
    let (w, h) = (cols * SLOT, rows * SLOT);
    let mut alpha = vec![0f32; w * h];
    for (i, ch) in RAIN_CHARS.chars().enumerate() {
        let Some(outline) = font.outline_glyph(scaled.scaled_glyph(ch)) else {
            continue;
        };
        let b = outline.px_bounds();
        let ox = (i % cols) * SLOT + ((SLOT as f32 - b.width()) / 2.0).max(0.0) as usize;
        let oy = (i / cols) * SLOT + ((SLOT as f32 - b.height()) / 2.0).max(0.0) as usize;
        outline.draw(|x, y, c| {
            let (px, py) = (ox + x as usize, oy + y as usize);
            if px < w && py < h {
                let a = &mut alpha[py * w + px];
                *a = a.max(c);
            }
        });
    }
    let glow = blur(&alpha, w, h, 4, 3);
    let to_image = |a: &[f32], gain: f32| {
        let pixels = a
            .iter()
            .map(|v| Color32::from_white_alpha(((v * gain).min(1.0) * 255.0) as u8))
            .collect();
        ColorImage::new([w, h], pixels)
    };
    let atlas = Atlas {
        tex: ctx.load_texture("rain-glyphs", to_image(&alpha, 1.0), TextureOptions::LINEAR),
        glow: ctx.load_texture("rain-glow", to_image(&glow, 2.2), TextureOptions::LINEAR),
        cols,
        rows,
    };
    ctx.data_mut(|d| d.insert_temp(atlas_id(), Arc::new(atlas)));
}

/// A box blur, `passes` times over (close to a Gaussian).
fn blur(src: &[f32], w: usize, h: usize, radius: usize, passes: usize) -> Vec<f32> {
    let mut a = src.to_vec();
    let mut tmp = vec![0f32; a.len()];
    let norm = 1.0 / (2 * radius + 1) as f32;
    for _ in 0..passes {
        for y in 0..h {
            for x in 0..w {
                let lo = x.saturating_sub(radius);
                let hi = (x + radius).min(w - 1);
                let sum: f32 = a[y * w + lo..=y * w + hi].iter().sum();
                tmp[y * w + x] = sum * norm;
            }
        }
        for x in 0..w {
            for y in 0..h {
                let lo = y.saturating_sub(radius);
                let hi = (y + radius).min(h - 1);
                let sum: f32 = (lo..=hi).map(|yy| tmp[yy * w + x]).sum();
                a[y * w + x] = sum * norm;
            }
        }
    }
    a
}

struct Column {
    head: f32,
    speed: f32,
    len: usize,
    glyphs: Vec<u8>,
}

fn rain_glyph() -> u8 {
    fastrand::usize(..Atlas::count()) as u8
}

/// One patch of falling characters. Each place that shows rain owns one.
pub struct Rain {
    cell: f32,
    cols: Vec<Column>,
    rows: usize,
}

impl Rain {
    pub fn new(cell: f32) -> Self {
        Self {
            cell,
            cols: Vec::new(),
            rows: 0,
        }
    }

    fn fit(&mut self, rect: Rect) {
        let n_cols = (rect.width() / self.cell).ceil().max(1.0) as usize;
        let rows = (rect.height() / self.cell).ceil().max(1.0) as usize;
        if rows != self.rows {
            self.rows = rows;
            for c in &mut self.cols {
                c.glyphs.resize_with(rows + 1, rain_glyph);
            }
        }
        while self.cols.len() < n_cols {
            let mut c = Column {
                head: 0.0,
                speed: 1.0,
                len: 8,
                glyphs: (0..=rows).map(|_| rain_glyph()).collect(),
            };
            Self::reset(&mut c, rows, true);
            self.cols.push(c);
        }
        self.cols.truncate(n_cols);
    }

    fn reset(c: &mut Column, rows: usize, anywhere: bool) {
        c.len = fastrand::usize(6..=24);
        c.speed = 0.6 + fastrand::f32() * 0.9;
        c.head = if anywhere {
            fastrand::f32() * (rows + c.len) as f32
        } else {
            -(fastrand::f32() * rows as f32 * 0.6)
        };
    }

    /// Moves the rain on by `dt` seconds; `speed` 1.0 is the resting pace.
    pub fn step(&mut self, rect: Rect, dt: f32, speed: f32) {
        self.fit(rect);
        let rows = self.rows;
        for c in &mut self.cols {
            c.head += c.speed * speed * dt * 14.0;
            if c.head - c.len as f32 > rows as f32 {
                Self::reset(c, rows, false);
            }
            if fastrand::f32() < 0.25 {
                let i = fastrand::usize(..c.glyphs.len());
                c.glyphs[i] = rain_glyph();
            }
        }
    }

    /// Paints the rain into `rect`, faded by `alpha`.
    pub fn paint(&mut self, painter: &Painter, rect: Rect, alpha: f32) {
        self.fit(rect);
        let Some(atlas) = painter.ctx().data(|d| d.get_temp::<Arc<Atlas>>(atlas_id())) else {
            return;
        };
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        // The quad covers the whole atlas slot; the glyph fills ~85% of a cell.
        let quad = self.cell * 0.85 * SLOT as f32 / GLYPH_PX;
        let pal = theme::p();
        let glowing = pal.glow;
        let alpha = alpha * pal.rain;
        let mut glyphs = Mesh::with_texture(atlas.tex.id());
        let mut glow = Mesh::with_texture(atlas.glow.id());
        for (i, c) in self.cols.iter().enumerate() {
            let x = rect.left() + (i as f32 + 0.5) * self.cell;
            let head = c.head.floor() as isize;
            for k in 0..c.len {
                let row = head - k as isize;
                if row < 0 || row as usize >= self.rows {
                    continue;
                }
                let y = rect.top() + (row as f32 + 0.5) * self.cell;
                let r = Rect::from_center_size(Pos2::new(x, y), vec2(quad, quad));
                let uv = atlas.uv(c.glyphs[row as usize] as usize);
                let fade = 1.0 - k as f32 / c.len as f32;
                let color = if k == 0 {
                    theme::p().head
                } else {
                    theme::p().green.gamma_multiply(0.85 * fade)
                };
                glyphs.add_rect_with_uv(r, uv, color.gamma_multiply(alpha));
                // The leading characters glow (on a dark screen).
                if glowing && k < 3 {
                    let g = [0.7, 0.35, 0.15][k];
                    glow.add_rect_with_uv(r, uv, theme::p().green.gamma_multiply(g * alpha));
                }
            }
        }
        painter.add(Shape::mesh(glow));
        painter.add(Shape::mesh(glyphs));
    }
}

/// `text` part-way through decoding: the first `progress` of it is real,
/// the rest flickers through random glyphs (spaces stay spaces).
pub fn decode(text: &str, progress: f32) -> String {
    if progress >= 1.0 {
        return text.to_string();
    }
    let n = text.chars().count();
    let real = (progress.max(0.0) * n as f32) as usize;
    text.chars()
        .enumerate()
        .map(|(i, ch)| {
            if i < real || ch.is_whitespace() {
                ch
            } else {
                glyph()
            }
        })
        .collect()
}

/// Paints `text` with its characters falling away and fading, `t` from 0 to 1.
pub fn paint_fall(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    font: eframe::egui::FontId,
    color: Color32,
    t: f32,
) {
    let advance = painter
        .layout_no_wrap("M".into(), font.clone(), color)
        .size()
        .x;
    for (i, ch) in text.chars().enumerate() {
        // Each character starts falling a little after the one before it.
        let local = (t * 1.6 - i as f32 * 0.02).clamp(0.0, 1.0);
        let drift = ((i * 7919) % 13) as f32 - 6.0;
        let p = Pos2::new(
            pos.x + i as f32 * advance + drift * local,
            pos.y + local * local * 60.0,
        );
        let c = if local > 0.0 { glyph() } else { ch };
        painter.text(
            p,
            Align2::LEFT_TOP,
            c,
            font.clone(),
            color.gamma_multiply(1.0 - local),
        );
    }
}

/// Whether Windows is set to turn off animations.
pub fn system_reduce_motion() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut on: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && on == 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_keeps_the_decoded_part_and_spaces() {
        let s = decode("ABCD EFGH", 0.5);
        assert!(s.starts_with("ABCD"));
        assert_eq!(s.chars().nth(4), Some(' '));
        assert_eq!(s.chars().count(), 9);
        assert_eq!(decode("ABCD", 1.0), "ABCD");
    }

    #[test]
    fn reduce_motion_freezes_but_keeps_rain() {
        let p = MotionPolicy::new(Motion::Full, true);
        assert!(p.rain && !p.animate && !p.effects);
        assert!(!MotionPolicy::new(Motion::Off, false).rain);
    }
}
