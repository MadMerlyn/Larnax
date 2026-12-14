//! The connect screen's sounds, synthesised at run time: a phone line
//! dialling in and a modem handshake, then a whoosh as the rain parts.
//! No recorded audio is used.

use std::f32::consts::TAU;
use std::num::NonZero;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};

const RATE: u32 = 44_100;

/// Plays the sounds; does nothing if there's no audio device.
#[derive(Default)]
pub struct Sound {
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    failed: bool,
}

impl Sound {
    fn player(&mut self) -> Option<&Player> {
        if self.sink.is_none() && !self.failed {
            match DeviceSinkBuilder::open_default_sink() {
                Ok(mut sink) => {
                    sink.log_on_drop(false);
                    self.player = Some(Player::connect_new(sink.mixer()));
                    self.sink = Some(sink);
                }
                Err(_) => self.failed = true,
            }
        }
        self.player.as_ref()
    }

    fn play(&mut self, samples: Vec<f32>) {
        if let Some(p) = self.player() {
            p.clear();
            p.append(SamplesBuffer::new(
                NonZero::new(1).expect("1 channel"),
                NonZero::new(RATE).expect("rate"),
                samples
                    .into_iter()
                    .map(|s| s as rodio::Sample)
                    .collect::<Vec<_>>(),
            ));
            p.play();
        }
    }

    pub fn dial_in(&mut self) {
        self.play(dial_in());
    }

    pub fn reveal(&mut self) {
        self.play(whoosh());
    }

    pub fn stop(&mut self) {
        if let Some(p) = &self.player {
            p.clear();
        }
    }
}

fn len(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

/// Adds a tone (one or more frequencies) with short fades so it doesn't click.
fn tone(buf: &mut [f32], start: f32, dur: f32, freqs: &[f32], amp: f32) {
    let (s, n) = (len(start), len(dur));
    let fade = len(0.005).min(n / 2).max(1);
    for i in 0..n {
        let Some(out) = buf.get_mut(s + i) else { break };
        let t = i as f32 / RATE as f32;
        let env = (i.min(n - i) as f32 / fade as f32).min(1.0);
        let v: f32 = freqs.iter().map(|f| (TAU * f * t).sin()).sum::<f32>() / freqs.len() as f32;
        *out += v * amp * env;
    }
}

fn noise(buf: &mut [f32], start: f32, dur: f32, amp: f32) {
    let (s, n) = (len(start), len(dur));
    for i in 0..n {
        let Some(out) = buf.get_mut(s + i) else { break };
        *out += (fastrand::f32() * 2.0 - 1.0) * amp;
    }
}

/// Telephone band: roughly 300 Hz to 3.4 kHz.
fn phone_line(buf: &mut [f32]) {
    let a_lp = 1.0 - (-TAU * 3400.0 / RATE as f32).exp();
    let a_hp = (-TAU * 300.0 / RATE as f32).exp();
    let (mut lp, mut hp, mut prev) = (0.0f32, 0.0f32, 0.0f32);
    for s in buf.iter_mut() {
        lp += a_lp * (*s - lp);
        hp = a_hp * (hp + lp - prev);
        prev = lp;
        *s = hp;
    }
}

/// Off the hook, dial tone, a number dialled, the far end answers, and the
/// two modems shriek at each other. About six seconds.
pub fn dial_in() -> Vec<f32> {
    let total = 6.4;
    let mut b = vec![0.0f32; len(total)];

    // Receiver lifted: a click, then dial tone.
    noise(&mut b, 0.0, 0.004, 0.8);
    tone(&mut b, 0.08, 0.7, &[350.0, 440.0], 0.35);

    // Touch-tone digits.
    const ROWS: [f32; 4] = [697.0, 770.0, 852.0, 941.0];
    const COLS: [f32; 3] = [1209.0, 1336.0, 1477.0];
    let mut t = 0.9;
    for _ in 0..10 {
        let f = [ROWS[fastrand::usize(..4)], COLS[fastrand::usize(..3)]];
        tone(&mut b, t, 0.075, &f, 0.4);
        t += 0.075 + 0.045;
    }

    // A ring, then the answer tone with its phase flips.
    tone(&mut b, 2.25, 0.45, &[440.0, 480.0], 0.25);
    let (s, n) = (len(2.85), len(0.9));
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let flip = if (t / 0.45) as u32 % 2 == 1 { 0.5 } else { 0.0 };
        let am = 1.0 - 0.2 * (TAU * 15.0 * t).sin().abs();
        let env = (i.min(n - i) as f32 / len(0.01) as f32).min(1.0);
        b[s + i] += (TAU * (2100.0 * t + flip)).sin() * 0.35 * am * env;
    }

    // Both ends chirp bits at each other.
    let (s, n) = (len(3.8), len(0.7));
    let bit = len(1.0 / 300.0);
    let mut phase = 0.0f32;
    let mut f = 1180.0;
    for i in 0..n {
        if i % bit == 0 {
            f = if fastrand::bool() { 980.0 } else { 1180.0 };
        }
        phase += TAU * f / RATE as f32;
        let hi = if (i / (bit * 6)).is_multiple_of(2) {
            1750.0
        } else {
            1650.0
        };
        let v = phase.sin() * 0.5 + (TAU * hi * i as f32 / RATE as f32).sin() * 0.25;
        b[s + i] += v * 0.4;
    }

    // Training: a carrier whose phase jumps at random, over hiss, fading out.
    let (s, n) = (len(4.5), len(1.9));
    let sym = len(1.0 / 2400.0);
    let mut jump = 0.0f32;
    for i in 0..n {
        if i % sym == 0 {
            jump = fastrand::u8(..4) as f32 * TAU / 4.0;
        }
        let t = i as f32 / RATE as f32;
        let fade = 1.0 - (i as f32 / n as f32).powf(2.0);
        let carrier = (TAU * 1800.0 * t + jump).sin();
        let hiss = fastrand::f32() * 2.0 - 1.0;
        b[s + i] += (carrier * 0.3 + hiss * 0.25) * fade * 0.6;
    }

    phone_line(&mut b);
    // A little line crackle all through.
    for _ in 0..40 {
        let at = fastrand::f32() * total;
        noise(&mut b, at, 0.002, 0.15);
    }
    normalise(&mut b, 0.5);
    b
}

/// Filtered noise and a falling tone, for the rain parting. About a second.
pub fn whoosh() -> Vec<f32> {
    let n = len(1.0);
    let mut b = vec![0.0f32; n];
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for (i, s) in b.iter_mut().enumerate() {
        let x = i as f32 / n as f32;
        let cutoff = 6000.0 * (1.0 - x).powf(2.0) + 120.0;
        let a = 1.0 - (-TAU * cutoff / RATE as f32).exp();
        lp += a * ((fastrand::f32() * 2.0 - 1.0) - lp);
        let f = 900.0 * (1.0 - x) + 60.0;
        phase += TAU * f / RATE as f32;
        let env = (x * 12.0).min(1.0) * (1.0 - x).powf(1.5);
        *s = (lp * 0.8 + phase.sin() * 0.25) * env;
    }
    normalise(&mut b, 0.35);
    b
}

fn normalise(b: &mut [f32], peak: f32) {
    let max = b.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if max > 0.0 {
        let g = peak / max;
        b.iter_mut().for_each(|s| *s *= g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_the_right_length_and_never_clip() {
        for (b, secs) in [(dial_in(), 6.4), (whoosh(), 1.0)] {
            assert_eq!(b.len(), len(secs));
            let peak = b.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.1 && peak <= 0.5 + 1e-6, "peak {peak}");
            assert!(b.iter().all(|s| s.is_finite()));
        }
    }
}
