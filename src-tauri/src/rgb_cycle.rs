//! Draws keyboard lighting effects (`rgb_effects.rs`) from a background thread.
//!
//! The A16 CVH keyboard (`0414:8104`) is a single RGB zone. Its firmware
//! effect report on usage page FF01 only offers Static, Breathing and Wave
//! with an 8-color palette, so exact colors and smooth effects go through the
//! keyboard's standard Microsoft HID LampArray interface (usage page 0x59,
//! LampRangeUpdate feature report). The keyboard reports a minimum update
//! interval of 0.1 ms and takes about 1 ms per write, so 30 updates per second
//! are well within its limits. No EC, WMI or firmware-effect commands here.

use crate::hid::{RgbMode, RgbRequest};
use crate::rgb_effects::{
    blends_colors, is_animated, led_duty, mix, period_secs, sample, to_bytes, Color,
};
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const LAMP_USAGE_PAGE: u16 = 0x59;
const LAMP_RANGE_REPORT_ID: u8 = 0x05;
const LAMP_CONTROL_REPORT_ID: u8 = 0x06;
const LAMP_UPDATE_COMPLETE: u8 = 0x01;
/// Fixed frame time for every speed, so slow effects are as smooth as fast ones.
const FRAME: Duration = Duration::from_millis(30);
/// Wait between checks while the color does not change.
const IDLE: Duration = Duration::from_millis(500);
/// Resend an unchanged color this often, in case something else changed it.
const KEEP_ALIVE: Duration = Duration::from_secs(2);
/// Crossfade when the effect, color or brightness changes.
const FADE_SECS: f64 = 0.35;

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

#[derive(Clone)]
struct Params {
    request: RgbRequest,
    version: u64,
}

pub struct ColorCycle {
    params: Arc<Mutex<Params>>,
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
            params: Arc::new(Mutex::new(Params {
                request: RgbRequest::default(),
                version: 0,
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

    /// Start an effect, or fade to it if another one is already running.
    pub fn start(&self, req: &RgbRequest) -> Result<(), String> {
        // Looking the device up is slow, so skip it while sliders are dragged.
        if !self.is_running() && !lamp_array_present() {
            return Err("Keyboard LampArray interface (0414:8104, usage page 0059) was not found".into());
        }
        {
            let mut params = self.params.lock();
            params.request = req.clone();
            params.version += 1;
        }
        if self.running.swap(true, Ordering::SeqCst) {
            self.notify();
            return Ok(());
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let params = Arc::clone(&self.params);
        let running = Arc::clone(&self.running);
        let current = Arc::clone(&self.generation);
        let wake = Arc::clone(&self.wake);
        let handle = std::thread::Builder::new()
            .name("a16-keyboard-rgb".into())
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

    /// Taking the lock first means the worker cannot miss this between its last
    /// check and going to sleep.
    fn notify(&self) {
        let _guard = self.wake.0.lock();
        self.wake.1.notify_all();
    }

    /// Stop drawing and wait for the worker to hand control back.
    pub fn stop(&self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.notify();
        if let Some(handle) = self.worker.lock().take() {
            let _ = handle.join();
        }
    }
}

fn run_loop(
    generation: u64,
    params: Arc<Mutex<Params>>,
    running: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    wake: Arc<(Mutex<()>, Condvar)>,
) {
    let mut lamp = match LampArray::open() {
        Ok(lamp) => lamp,
        Err(err) => {
            log::warn!("keyboard rgb: {err}");
            if current.load(Ordering::SeqCst) == generation {
                running.store(false, Ordering::SeqCst);
            }
            return;
        }
    };
    if let Err(err) = lamp.set_autonomous(false) {
        log::warn!("keyboard rgb: host mode failed: {err}");
    }
    let mut failures = 0u32;
    let mut painter = Painter::new(params.lock().clone());
    let mut last_frame = Instant::now();
    let mut last_sent: Option<([u8; 3], Instant)> = None;
    let alive = || running.load(Ordering::SeqCst) && current.load(Ordering::SeqCst) == generation;
    while alive() {
        let now = Instant::now();
        // Cap the step so a stall or sleep does not make the effect jump.
        let elapsed = now.duration_since(last_frame).as_secs_f64().min(0.1);
        last_frame = now;
        let latest = params.lock().clone();
        let color = to_bytes(painter.next(&latest, elapsed));
        let due = last_sent.map_or(true, |(sent, at)| sent != color || now.duration_since(at) >= KEEP_ALIVE);
        if due {
            match lamp.set_color(color[0], color[1], color[2]) {
                Ok(()) => {
                    failures = 0;
                    last_sent = Some((color, now));
                }
                Err(err) => {
                    failures += 1;
                    if failures >= 5 {
                        log::warn!("keyboard rgb stopped after repeated HID errors: {err}");
                        break;
                    }
                }
            }
        }
        let wait = if painter.is_moving() { FRAME } else { IDLE };
        let mut guard = wake.0.lock();
        // A change that arrived while drawing must not wait for the next tick.
        if alive() && params.lock().version == latest.version {
            wake.1.wait_for(&mut guard, wait);
        }
    }
    // Return the keyboard to firmware/autonomous control so the vendor FF01
    // effects (Static/Breathing/Wave) and Fn shortcuts behave as before.
    if let Err(err) = lamp.set_autonomous(true) {
        log::warn!("keyboard rgb: restoring autonomous mode failed: {err}");
    }
    if current.load(Ordering::SeqCst) == generation {
        running.store(false, Ordering::SeqCst);
    }
}

/// Tracks the running effect and fades from the color on screen to a new one.
struct Painter {
    version: u64,
    mode: RgbMode,
    cycles: f64,
    shown: Color,
    fade_from: Color,
    fade_elapsed: f64,
}

impl Painter {
    fn new(params: Params) -> Self {
        Self {
            version: params.version,
            mode: params.request.mode,
            cycles: 0.0,
            shown: [0.0; 3],
            fade_from: [0.0; 3],
            fade_elapsed: 0.0,
        }
    }

    fn next(&mut self, params: &Params, mut elapsed: f64) -> Color {
        let req = &params.request;
        if params.version != self.version {
            self.version = params.version;
            self.fade_from = self.shown;
            self.fade_elapsed = 0.0;
            // The worker may have been resting: start the fade with one frame.
            elapsed = elapsed.min(FRAME.as_secs_f64());
            if req.mode != self.mode {
                self.mode = req.mode;
                self.cycles = 0.0;
            }
        }
        // Accumulating laps keeps the color in place when the speed changes.
        self.cycles += elapsed / period_secs(req.mode, req.speed);
        self.fade_elapsed += elapsed;
        let (color, level) = sample(req, self.cycles);
        let target = led_duty(color, level, req.brightness, blends_colors(req.mode));
        // Fast start, soft landing: the color keeps up while a slider moves.
        let left = (1.0 - self.fade_elapsed / FADE_SECS).max(0.0);
        self.shown = mix(self.fade_from, target, 1.0 - left * left);
        self.shown
    }

    fn is_moving(&self) -> bool {
        is_animated(self.mode) || self.fade_elapsed < FADE_SECS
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

    fn params(version: u64, mode: RgbMode, speed: u8) -> Params {
        Params {
            request: RgbRequest { mode, red: 255, green: 0, blue: 0, brightness: 100, speed, ..RgbRequest::default() },
            version,
        }
    }

    #[test]
    fn static_color_fades_in_then_rests() {
        let p = params(1, RgbMode::Static, 5);
        let mut painter = Painter::new(p.clone());
        assert!(painter.next(&p, 0.03)[0] < 0.2);
        for _ in 0..20 {
            painter.next(&p, 0.03);
        }
        assert_eq!(to_bytes(painter.next(&p, 0.03)), [255, 0, 0]);
        assert!(!painter.is_moving());
    }

    #[test]
    fn changing_speed_or_effect_never_jumps() {
        let mut painter = Painter::new(params(1, RgbMode::Cycle, 1));
        let mut before: Color = [0.0; 3];
        for n in 0..900 {
            let p = match n / 300 {
                0 => params(1, RgbMode::Cycle, 1),
                1 => params(2, RgbMode::Cycle, 10),
                _ => params(3, RgbMode::Aurora, 5),
            };
            let after = painter.next(&p, 0.03);
            for i in 0..3 {
                assert!((after[i] - before[i]).abs() < 0.2, "jump at frame {n}");
            }
            before = after;
        }
    }

    #[test]
    fn lamparray_reports_match_hid_spec() {
        assert_eq!(
            lamp_range_report(1, 2, 3),
            [0x05, 0x01, 0, 0, 0, 0, 1, 2, 3, 255]
        );
        assert_eq!(lamp_control_report(false), [0x06, 0x00]);
        assert_eq!(lamp_control_report(true), [0x06, 0x01]);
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
        // Settings saved before v0.6.0 have no second color.
        assert_eq!(req.second, RgbRequest::default().second);
    }
}
