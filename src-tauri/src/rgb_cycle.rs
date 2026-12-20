//! Software keyboard color cycle (`색 순환` / Color Cycle).
//!
//! The A16 CVH keyboard (`0414:8104`) is a single RGB zone. Its firmware
//! effect report on usage page FF01 only offers Static, Breathing and Wave
//! with an 8-color palette, so there is no verified native smooth color
//! cycle. Instead a low-CPU background thread steps the hue and writes full
//! RGB through the keyboard's standard Microsoft HID LampArray interface
//! (usage page 0x59, LampRangeUpdate feature report), the same host-driven
//! path used by the community A16 Linux keyboard tools. No EC, WMI or
//! firmware-effect commands are involved.

use crate::hid::{map_brightness, RgbRequest};
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const LAMP_USAGE_PAGE: u16 = 0x59;
const LAMP_RANGE_REPORT_ID: u8 = 0x05;
const LAMP_CONTROL_REPORT_ID: u8 = 0x06;
const LAMP_UPDATE_COMPLETE: u8 = 0x01;
/// Frame interval bounds (ms). Speed 1 (fastest) .. 10 (slowest).
const MIN_STEP_MS: u64 = 80;
const MAX_STEP_MS: u64 = 200;

/// Convert HSV (hue in degrees, s/v in 0..=1) to 8-bit RGB.
pub fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> (u8, u8, u8) {
    let h = hue.rem_euclid(360.0) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = value.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to_u8(r), to_u8(g), to_u8(b))
}

/// Milliseconds between frames: 80 ms at speed 1 up to 200 ms at speed 10.
pub fn step_interval_ms(speed: u8) -> u64 {
    let speed = u64::from(speed.clamp(1, 10));
    MIN_STEP_MS + (MAX_STEP_MS - MIN_STEP_MS) * (speed - 1) / 9
}

/// Seconds for one full hue rotation: ~6 s at speed 1 up to ~33 s at speed 10.
pub fn cycle_period_secs(speed: u8) -> f32 {
    let speed = f32::from(speed.clamp(1, 10));
    6.0 + (speed - 1.0) * 3.0
}

/// Hue (degrees) at `elapsed` seconds for the given speed.
pub fn hue_at(elapsed_secs: f32, speed: u8) -> f32 {
    (elapsed_secs / cycle_period_secs(speed) * 360.0).rem_euclid(360.0)
}

/// LampArray LampRangeUpdateReport (report 0x05): set every lamp to one RGBA.
pub fn lamp_range_report(red: u8, green: u8, blue: u8) -> [u8; 10] {
    [
        LAMP_RANGE_REPORT_ID,
        LAMP_UPDATE_COMPLETE,
        0,
        0, // LampIdStart = 0
        0,
        0, // LampIdEnd = 0 (single-zone keyboard: one lamp)
        red,
        green,
        blue,
        255, // Intensity (keyboard reports on/off only; brightness is scaled into RGB)
    ]
}

/// LampArray LampArrayControlReport (report 0x06): autonomous mode on/off.
pub fn lamp_control_report(autonomous: bool) -> [u8; 2] {
    [LAMP_CONTROL_REPORT_ID, u8::from(autonomous)]
}

/// Scale an RGB triple by 0-100 brightness.
pub fn scale_brightness(rgb: (u8, u8, u8), brightness: u8) -> (u8, u8, u8) {
    let pct = u16::from(map_brightness(brightness));
    let s = |c: u8| ((u16::from(c) * pct + 50) / 100) as u8;
    (s(rgb.0), s(rgb.1), s(rgb.2))
}

#[derive(Clone, Copy)]
struct CycleParams {
    brightness: u8,
    speed: u8,
}

pub struct ColorCycle {
    params: Arc<Mutex<CycleParams>>,
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    wake: Arc<(Mutex<()>, Condvar)>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for ColorCycle {
    fn default() -> Self {
        Self::new()
    }
}

impl ColorCycle {
    pub fn new() -> Self {
        Self {
            params: Arc::new(Mutex::new(CycleParams {
                brightness: 80,
                speed: 5,
            })),
            running: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            wake: Arc::new((Mutex::new(()), Condvar::new())),
            worker: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Start (or re-parameterize) the cycle.
    pub fn start(&self, req: &RgbRequest) -> Result<(), String> {
        if !lamp_array_present() {
            return Err("Keyboard LampArray interface (0414:8104, usage page 0059) was not found".into());
        }
        *self.params.lock() = CycleParams {
            brightness: req.brightness,
            speed: req.speed,
        };
        if self.running.swap(true, Ordering::SeqCst) {
            self.wake.1.notify_all();
            return Ok(());
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let params = Arc::clone(&self.params);
        let running = Arc::clone(&self.running);
        let current = Arc::clone(&self.generation);
        let wake = Arc::clone(&self.wake);
        let handle = std::thread::Builder::new()
            .name("a16-color-cycle".into())
            .spawn(move || run_loop(generation, params, running, current, wake))
            .map_err(|e| {
                self.running.store(false, Ordering::SeqCst);
                e.to_string()
            })?;
        if let Some(old) = self.worker.lock().replace(handle) {
            let _ = old.join();
        }
        Ok(())
    }

    /// Stop the cycle and wait for the worker to hand control back.
    pub fn stop(&self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.wake.1.notify_all();
        if let Some(handle) = self.worker.lock().take() {
            let _ = handle.join();
        }
    }
}

fn run_loop(
    generation: u64,
    params: Arc<Mutex<CycleParams>>,
    running: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    wake: Arc<(Mutex<()>, Condvar)>,
) {
    let mut lamp = match LampArray::open() {
        Ok(lamp) => lamp,
        Err(err) => {
            log::warn!("color cycle: {err}");
            if current.load(Ordering::SeqCst) == generation {
                running.store(false, Ordering::SeqCst);
            }
            return;
        }
    };
    if let Err(err) = lamp.set_autonomous(false) {
        log::warn!("color cycle: host mode failed: {err}");
    }
    let started = Instant::now();
    let mut failures = 0u32;
    let alive = || running.load(Ordering::SeqCst) && current.load(Ordering::SeqCst) == generation;
    while alive() {
        let p = *params.lock();
        let hue = hue_at(started.elapsed().as_secs_f32(), p.speed);
        let (r, g, b) = scale_brightness(hsv_to_rgb(hue, 1.0, 1.0), p.brightness);
        match lamp.set_color(r, g, b) {
            Ok(()) => failures = 0,
            Err(err) => {
                failures += 1;
                if failures >= 5 {
                    log::warn!("color cycle stopped after repeated HID errors: {err}");
                    break;
                }
            }
        }
        let wait = Duration::from_millis(step_interval_ms(p.speed));
        let mut guard = wake.0.lock();
        if alive() {
            wake.1.wait_for(&mut guard, wait);
        }
    }
    // Return the keyboard to firmware/autonomous control so the vendor FF01
    // effects (Static/Breathing/Wave) and Fn shortcuts behave as before.
    if let Err(err) = lamp.set_autonomous(true) {
        log::warn!("color cycle: restoring autonomous mode failed: {err}");
    }
    if current.load(Ordering::SeqCst) == generation {
        running.store(false, Ordering::SeqCst);
    }
}

#[cfg(windows)]
fn lamp_array_present() -> bool {
    LampArray::open().is_ok()
}

#[cfg(not(windows))]
fn lamp_array_present() -> bool {
    false
}

#[cfg(windows)]
struct LampArray {
    device: hidapi::HidDevice,
}

#[cfg(windows)]
impl LampArray {
    fn open() -> Result<Self, String> {
        let api = hidapi::HidApi::new().map_err(|e| format!("HidApi init failed: {e}"))?;
        let mut fallback = None;
        for info in api.device_list() {
            if info.vendor_id() != crate::hid::VID
                || (info.product_id() != crate::hid::PID_PRIMARY
                    && info.product_id() != crate::hid::PID_FALLBACK)
                || info.usage_page() != LAMP_USAGE_PAGE
            {
                continue;
            }
            if let Ok(device) = info.open_device(&api) {
                if info.product_id() == crate::hid::PID_PRIMARY {
                    return Ok(Self { device });
                }
                fallback = Some(Self { device });
            }
        }
        fallback.ok_or_else(|| "Keyboard LampArray HID interface was not found".to_string())
    }

    fn set_autonomous(&mut self, autonomous: bool) -> Result<(), String> {
        self.device
            .send_feature_report(&lamp_control_report(autonomous))
            .map_err(|e| e.to_string())
    }

    fn set_color(&mut self, red: u8, green: u8, blue: u8) -> Result<(), String> {
        self.device
            .send_feature_report(&lamp_range_report(red, green, blue))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::RgbMode;

    #[test]
    fn hsv_primary_and_secondary_hues() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(60.0, 1.0, 1.0), (255, 255, 0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), (0, 255, 0));
        assert_eq!(hsv_to_rgb(180.0, 1.0, 1.0), (0, 255, 255));
        assert_eq!(hsv_to_rgb(240.0, 1.0, 1.0), (0, 0, 255));
        assert_eq!(hsv_to_rgb(300.0, 1.0, 1.0), (255, 0, 255));
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(-60.0, 1.0, 1.0), (255, 0, 255));
        assert_eq!(hsv_to_rgb(30.0, 1.0, 1.0), (255, 128, 0));
        assert_eq!(hsv_to_rgb(200.0, 0.0, 1.0), (255, 255, 255));
        assert_eq!(hsv_to_rgb(200.0, 1.0, 0.0), (0, 0, 0));
    }

    #[test]
    fn speed_maps_to_safe_intervals_and_periods() {
        assert_eq!(step_interval_ms(1), 80);
        assert_eq!(step_interval_ms(10), 200);
        assert_eq!(step_interval_ms(0), 80);
        assert_eq!(step_interval_ms(99), 200);
        for s in 1..=10 {
            let ms = step_interval_ms(s);
            assert!((80..=200).contains(&ms));
        }
        assert!(cycle_period_secs(1) < cycle_period_secs(10));
        assert!((hue_at(cycle_period_secs(5), 5)).abs() < 0.01);
        assert!((hue_at(cycle_period_secs(5) / 2.0, 5) - 180.0).abs() < 0.01);
    }

    #[test]
    fn lamparray_reports_match_hid_spec() {
        assert_eq!(
            lamp_range_report(1, 2, 3),
            [0x05, 0x01, 0, 0, 0, 0, 1, 2, 3, 255]
        );
        assert_eq!(lamp_control_report(false), [0x06, 0x00]);
        assert_eq!(lamp_control_report(true), [0x06, 0x01]);
        assert_eq!(scale_brightness((200, 100, 50), 50), (100, 50, 25));
        assert_eq!(scale_brightness((200, 100, 50), 0), (0, 0, 0));
    }

    #[test]
    fn cycle_mode_serializes_as_camel_case() {
        let json = serde_json::to_string(&RgbMode::Cycle).unwrap();
        assert_eq!(json, "\"cycle\"");
        let mode: RgbMode = serde_json::from_str("\"cycle\"").unwrap();
        assert_eq!(mode, RgbMode::Cycle);
        let req: RgbRequest = serde_json::from_str(
            r#"{"mode":"cycle","red":1,"green":2,"blue":3,"brightness":70,"speed":3}"#,
        )
        .unwrap();
        assert_eq!(req.mode, RgbMode::Cycle);
        let round: RgbRequest =
            serde_json::from_str(&serde_json::to_string(&req).unwrap()).unwrap();
        assert_eq!(round.mode, RgbMode::Cycle);
        assert_eq!(round.brightness, 70);
    }
}
