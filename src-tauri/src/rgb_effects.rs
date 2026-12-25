//! Keyboard lighting math: which color to show at a given moment.
//!
//! Pure functions, no I/O. `src/rgbEffects.ts` mirrors this file for the
//! on-screen preview, so change both together.

use crate::hid::{RgbMode, RgbRequest};
use std::f64::consts::TAU;

/// Color with channels in 0..=1.
pub type Color = [f64; 3];

const AURORA: &[[u8; 3]] = &[[0, 255, 140], [0, 200, 255], [90, 70, 255], [190, 60, 255], [0, 150, 255]];
const SUNSET: &[[u8; 3]] = &[[255, 70, 30], [255, 140, 20], [255, 60, 110], [170, 50, 220], [255, 50, 80]];
const OCEAN: &[[u8; 3]] = &[[0, 60, 255], [0, 150, 255], [0, 235, 220], [0, 120, 255]];
const FOREST: &[[u8; 3]] = &[[20, 200, 60], [130, 230, 30], [0, 190, 120], [60, 220, 50]];
const CANDLE: [u8; 3] = [255, 130, 35];

/// Convert HSV (hue in degrees, s/v in 0..=1) to RGB.
pub fn hsv(hue: f64, saturation: f64, value: f64) -> Color {
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

pub fn mix(a: Color, b: Color, amount: f64) -> Color {
    let k = amount.clamp(0.0, 1.0);
    [0usize, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k)
}

pub fn smoothstep(value: f64) -> f64 {
    let x = value.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn unit(rgb: [u8; 3]) -> Color {
    rgb.map(|c| f64::from(c) / 255.0)
}

/// Walk around a closed ring of colors; `cycles` = 1 is one full lap.
fn palette(colors: &[[u8; 3]], cycles: f64) -> Color {
    let position = cycles.rem_euclid(1.0) * colors.len() as f64;
    let index = position as usize % colors.len();
    let next = (index + 1) % colors.len();
    mix(unit(colors[index]), unit(colors[next]), position.fract())
}

/// Seconds for one lap: speed 1 is the fastest, 10 the slowest.
pub fn period_secs(mode: RgbMode, speed: u8) -> f64 {
    let (fast, slow): (f64, f64) = match mode {
        RgbMode::Cycle => (5.0, 45.0),
        RgbMode::Breathing => (2.0, 10.0),
        RgbMode::Heartbeat => (1.2, 3.0),
        RgbMode::Duo => (3.0, 20.0),
        RgbMode::Candle => (1.5, 6.0),
        _ => (8.0, 60.0),
    };
    let step = f64::from(speed.clamp(1, 10) - 1) / 9.0;
    fast * (slow / fast).powf(step)
}

pub fn is_animated(mode: RgbMode) -> bool {
    !matches!(mode, RgbMode::Static | RgbMode::Off)
}

/// Effects that move through several colors.
pub fn blends_colors(mode: RgbMode) -> bool {
    !matches!(
        mode,
        RgbMode::Static | RgbMode::Breathing | RgbMode::Heartbeat | RgbMode::Candle | RgbMode::Off
    )
}

fn beat(phase: f64, center: f64, width: f64) -> f64 {
    let x = (phase - center) / width;
    (-x * x).exp()
}

/// Color and perceived level (0..=1) after `cycles` laps of the effect.
pub fn sample(req: &RgbRequest, cycles: f64) -> (Color, f64) {
    let first = unit([req.red, req.green, req.blue]);
    let phase = cycles.rem_euclid(1.0);
    let wave = 0.5 - 0.5 * (phase * TAU).cos();
    match req.mode {
        RgbMode::Off => ([0.0; 3], 0.0),
        RgbMode::Static => (first, 1.0),
        RgbMode::Breathing => (first, 0.15 + 0.85 * wave),
        RgbMode::Heartbeat => {
            let pulse = beat(phase, 0.22, 0.1) + 0.6 * beat(phase, 0.52, 0.12);
            (first, 0.3 + 0.7 * pulse.min(1.0))
        }
        RgbMode::Duo => (mix(first, unit(req.second), smoothstep(wave)), 1.0),
        RgbMode::Aurora => (palette(AURORA, cycles), 1.0),
        RgbMode::Sunset => (palette(SUNSET, cycles), 1.0),
        RgbMode::Ocean => (palette(OCEAN, cycles), 0.86 + 0.14 * (cycles * 3.0 * TAU).cos()),
        RgbMode::Forest => (palette(FOREST, cycles), 1.0),
        RgbMode::Candle => {
            let t = cycles * TAU;
            let flicker = 0.09 * (t * 1.3).sin() + 0.06 * (t * 2.9 + 1.3).sin() + 0.03 * (t * 5.1 + 0.7).sin();
            (unit(CANDLE), 0.82 + flicker)
        }
        RgbMode::Cycle | RgbMode::Wave => (hsv(cycles.rem_euclid(1.0) * 360.0, 1.0, 1.0), 1.0),
    }
}

/// Turn a screen color into LED duty (0..=1 per channel).
///
/// LEDs are linear while screen colors are gamma encoded, so raw values look
/// washed out. The strongest channel keeps its value and the others follow a
/// square curve, which restores the hue without dimming the keyboard.
///
/// Mixed colors light several LEDs at once. With `even`, they are eased so the
/// light output does not jump between, for example, red and yellow.
pub fn led_duty(color: Color, level: f64, brightness: u8, even: bool) -> Color {
    let peak = color.iter().copied().fold(0.0, f64::max);
    if peak <= 0.0 {
        return [0.0; 3];
    }
    let shaped = color.map(|c| c * c / peak);
    let sum: f64 = shaped.iter().sum();
    let ease = if even { (peak / sum).powf(0.3) } else { 1.0 };
    let scale = ease * level.clamp(0.0, 1.0).powf(2.2) * f64::from(brightness.min(100)) / 100.0;
    shaped.map(|c| c * scale)
}

pub fn to_bytes(duty: Color) -> [u8; 3] {
    duty.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [RgbMode; 11] = [
        RgbMode::Static,
        RgbMode::Breathing,
        RgbMode::Heartbeat,
        RgbMode::Duo,
        RgbMode::Cycle,
        RgbMode::Aurora,
        RgbMode::Sunset,
        RgbMode::Ocean,
        RgbMode::Forest,
        RgbMode::Candle,
        RgbMode::Off,
    ];

    fn request(mode: RgbMode) -> RgbRequest {
        RgbRequest { mode, red: 255, green: 0, blue: 0, second: [0, 0, 255], ..RgbRequest::default() }
    }

    #[test]
    fn hsv_hits_primary_and_secondary_colors() {
        assert_eq!(to_bytes(hsv(0.0, 1.0, 1.0)), [255, 0, 0]);
        assert_eq!(to_bytes(hsv(60.0, 1.0, 1.0)), [255, 255, 0]);
        assert_eq!(to_bytes(hsv(120.0, 1.0, 1.0)), [0, 255, 0]);
        assert_eq!(to_bytes(hsv(240.0, 1.0, 1.0)), [0, 0, 255]);
        assert_eq!(to_bytes(hsv(-60.0, 1.0, 1.0)), [255, 0, 255]);
        assert_eq!(to_bytes(hsv(200.0, 0.0, 1.0)), [255, 255, 255]);
    }

    #[test]
    fn slower_speed_means_longer_laps() {
        for mode in ALL {
            for speed in 1..10 {
                assert!(period_secs(mode, speed) < period_secs(mode, speed + 1));
            }
            assert_eq!(period_secs(mode, 0), period_secs(mode, 1));
            assert_eq!(period_secs(mode, 99), period_secs(mode, 10));
        }
    }

    #[test]
    fn every_effect_is_smooth_at_the_real_frame_rate() {
        // Largest jump of any channel between two frames at the fastest speed.
        for mode in ALL {
            let req = request(mode);
            let step = 0.033 / period_secs(mode, 1);
            // A heartbeat is meant to be quick, the rest must glide.
            let limit = if mode == RgbMode::Heartbeat { 0.4 } else { 0.15 };
            let frame = |n: usize| {
                let (color, level) = sample(&req, n as f64 * step);
                led_duty(color, level, 100, blends_colors(mode))
            };
            for n in 0..2000 {
                let (a, b) = (frame(n), frame(n + 1));
                for i in 0..3 {
                    assert!((0.0..=1.0).contains(&a[i]), "{mode:?} out of range");
                    assert!((a[i] - b[i]).abs() < limit, "{mode:?} jumps at frame {n}");
                }
            }
        }
    }

    #[test]
    fn duo_reaches_both_colors() {
        let req = request(RgbMode::Duo);
        assert_eq!(to_bytes(sample(&req, 0.0).0), [255, 0, 0]);
        assert_eq!(to_bytes(sample(&req, 0.5).0), [0, 0, 255]);
    }

    #[test]
    fn led_duty_keeps_pure_colors_and_honors_brightness() {
        assert_eq!(to_bytes(led_duty([1.0, 0.0, 0.0], 1.0, 100, true)), [255, 0, 0]);
        assert_eq!(to_bytes(led_duty([1.0, 0.0, 0.0], 1.0, 50, true)), [128, 0, 0]);
        assert_eq!(to_bytes(led_duty([1.0, 1.0, 1.0], 1.0, 0, false)), [0, 0, 0]);
        assert_eq!(to_bytes(led_duty([1.0, 1.0, 1.0], 1.0, 100, false)), [255, 255, 255]);
        // No special meaning for very low percentages.
        assert_eq!(to_bytes(led_duty([1.0, 0.0, 0.0], 1.0, 4, false)), [10, 0, 0]);
        assert_eq!(led_duty([0.0; 3], 1.0, 100, true), [0.0; 3]);
    }
}
