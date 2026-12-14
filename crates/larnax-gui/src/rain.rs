//! Code rain, text that decodes into place, and the motion setting.

use eframe::egui::{Align2, Color32, Painter, Pos2, Rect};
use serde::{Deserialize, Serialize};

use crate::theme;

/// Characters the rain and the decode effect draw from. JetBrains Mono has
/// all of them.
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

    pub fn label(self) -> &'static str {
        match self {
            Motion::Full => "FULL",
            Motion::Subtle => "SUBTLE",
            Motion::Off => "OFF",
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

struct Column {
    head: f32,
    speed: f32,
    len: usize,
    glyphs: Vec<char>,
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
                c.glyphs.resize_with(rows + 1, glyph);
            }
        }
        while self.cols.len() < n_cols {
            let mut c = Column {
                head: 0.0,
                speed: 1.0,
                len: 8,
                glyphs: (0..=rows).map(|_| glyph()).collect(),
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
                c.glyphs[i] = glyph();
            }
        }
    }

    /// Paints the rain into `rect`, faded by `alpha`.
    pub fn paint(&mut self, painter: &Painter, rect: Rect, alpha: f32) {
        self.fit(rect);
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        let font = theme::font(self.cell * 0.92);
        for (i, c) in self.cols.iter().enumerate() {
            let x = rect.left() + i as f32 * self.cell;
            let head = c.head.floor() as isize;
            for k in 0..c.len {
                let row = head - k as isize;
                if row < 0 || row as usize >= self.rows {
                    continue;
                }
                let y = rect.top() + row as f32 * self.cell;
                let color = if k == 0 {
                    theme::HEAD
                } else {
                    theme::GREEN.gamma_multiply(0.85 * (1.0 - k as f32 / c.len as f32))
                };
                painter.text(
                    Pos2::new(x, y),
                    Align2::LEFT_TOP,
                    c.glyphs[row as usize],
                    font.clone(),
                    color.gamma_multiply(alpha),
                );
            }
        }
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
