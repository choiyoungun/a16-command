use crate::config::{load_config, save_config, AppConfig};
use crate::error::{AppError, AppResult};
use crate::hid::{apply_rgb, hid_status, HidStatus, RgbRequest};
use crate::modes::{PerfMode, SAFE_EXIT_MODE};
use crate::hardware::CimClient;
use crate::power;
use crate::wmi_acpi::WmiClient;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub struct AppState {
    pub config_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    pub wmi: WmiClient,
    pub cim: CimClient,
    pub current_mode: Mutex<PerfMode>,
    pub window_visible: AtomicBool,
    pub last_tick: Mutex<Instant>,
    pub last_ac_online: Mutex<Option<bool>>,
    pub exiting: AtomicBool,
    pub color_cycle: crate::rgb_cycle::ColorCycle,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        let config = load_config(&config_dir);
        Self {
            config_dir,
            config: Mutex::new(config),
            wmi: WmiClient::connect(),
            cim: CimClient::connect(),
            // The last exit left the BIOS in this mode. The saved mode is shown
            // only once `restore_startup_mode` has applied it.
            current_mode: Mutex::new(SAFE_EXIT_MODE),
            window_visible: AtomicBool::new(true),
            last_tick: Mutex::new(Instant::now()),
            last_ac_online: Mutex::new(None),
            exiting: AtomicBool::new(false),
            color_cycle: crate::rgb_cycle::ColorCycle::new(),
        }
    }

    pub fn persist(&self) -> AppResult<()> {
        let cfg = self.config.lock().clone();
        save_config(&self.config_dir, &cfg)
    }

    pub fn gigabyte_wmi_present(&self) -> bool {
        let status = self.wmi.status();
        status.connected && !status.mock
    }

    /// Fails without changing the current or saved mode when the BIOS cannot be
    /// reached, so the app never shows a mode that was not applied.
    pub fn apply_mode(&self, mode: PerfMode) -> AppResult<()> {
        let status = self.wmi.status();
        if !status.connected {
            return Err(AppError::msg(status.message));
        }
        self.wmi.apply_mode(mode)?;
        *self.current_mode.lock() = mode;
        self.config.lock().last_mode = mode;
        self.persist()
    }

    pub fn maybe_auto_switch_power_source(&self) {
        let cfg = self.config.lock().clone();
        if !cfg.auto_switch_on_power_source {
            return;
        }
        let battery = power::battery_status();
        if !battery.has_battery {
            return;
        }
        let mut last = self.last_ac_online.lock();
        if *last == Some(battery.ac_online) {
            return;
        }
        *last = Some(battery.ac_online);
        drop(last);
        let mode = if battery.ac_online {
            cfg.ac_mode
        } else {
            cfg.battery_mode
        };
        if let Err(err) = self.apply_mode(mode) {
            log::warn!("AC/battery auto-switch failed: {err}");
        }
    }

    pub fn restore_startup_mode(&self) {
        let cfg = self.config.lock().clone();
        if cfg.restore_mode_on_startup {
            if let Err(err) = self.apply_mode(cfg.last_mode) {
                log::warn!("startup mode restore failed: {err}");
            }
        }
    }

    pub fn handle_resume(&self) {
        self.wmi.reconnect();
        let mode = *self.current_mode.lock();
        if let Err(err) = self.wmi.apply_mode(mode) {
            log::warn!("resume mode re-apply failed: {err}");
        }
        self.restore_charge_limit();
        if self.color_cycle.is_running() {
            // Re-open the LampArray handle after resume.
            let saved = self.config.lock().rgb.clone();
            self.color_cycle.stop();
            if let Some(req) = saved {
                if let Err(err) = self.color_cycle.start(&req) {
                    log::warn!("resume color cycle restart failed: {err}");
                }
            }
        }
    }

    pub fn detect_resume_jump(&self) -> bool {
        let mut last = self.last_tick.lock();
        let now = Instant::now();
        let jumped = now.duration_since(*last).as_secs() >= 12;
        *last = now;
        jumped
    }

    /// Put the hardware back in Gaming. The saved mode stays as the user chose
    /// it, so the next launch can re-apply it.
    pub fn safe_exit(&self) {
        if self.exiting.swap(true, Ordering::SeqCst) {
            return;
        }
        self.color_cycle.stop();
        if self.wmi.status().connected {
            if let Err(err) = self.wmi.apply_mode(SAFE_EXIT_MODE) {
                log::warn!("safe exit restore to Gaming failed: {err}");
            }
        }
        *self.current_mode.lock() = SAFE_EXIT_MODE;
        let _ = self.persist();
    }

    pub fn set_rgb(&self, req: RgbRequest) -> Result<HidStatus, String> {
        let status = if req.mode == crate::hid::RgbMode::Cycle {
            self.color_cycle.start(&req)?;
            let mut status = hid_status();
            status.message = "Color cycle running (HID LampArray)".into();
            status
        } else {
            let was_cycling = self.color_cycle.is_running();
            self.color_cycle.stop();
            if was_cycling {
                // Give the keyboard a moment to settle back into autonomous mode.
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            apply_rgb(&req)?
        };
        self.config.lock().rgb = Some(req);
        let _ = self.persist();
        Ok(status)
    }

    /// Resume a persisted color cycle after launch. Other RGB modes are left
    /// to the keyboard firmware, which keeps its last state.
    pub fn restore_startup_rgb(&self) {
        let saved = self.config.lock().rgb.clone();
        if let Some(req) = saved {
            if req.mode == crate::hid::RgbMode::Cycle {
                if let Err(err) = self.color_cycle.start(&req) {
                    log::warn!("startup color cycle restore failed: {err}");
                }
            }
        }
    }

    pub fn rgb_status(&self) -> HidStatus {
        hid_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn app_state_is_send_sync() {
        assert_send_sync::<AppState>();
    }

    #[test]
    fn mode_is_kept_when_it_cannot_be_applied() {
        let dir = std::env::temp_dir().join(format!("a16-mode-test-{}", std::process::id()));
        let state = AppState::new(dir.clone());
        if state.wmi.status().connected {
            // Never switch modes on a real GIGABYTE laptop (or the Linux mock).
            return;
        }
        let before = *state.current_mode.lock();
        let other = if before == PerfMode::Quiet { PerfMode::Maximum } else { PerfMode::Quiet };
        assert!(state.apply_mode(other).is_err());
        assert_eq!(*state.current_mode.lock(), before);
        assert_eq!(state.config.lock().last_mode, before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exit_keeps_the_saved_mode_for_the_next_launch() {
        let dir = std::env::temp_dir().join(format!("a16-exit-test-{}", std::process::id()));
        let state = AppState::new(dir.clone());
        if state.gigabyte_wmi_present() {
            // Never switch modes on a real GIGABYTE laptop.
            return;
        }
        state.config.lock().last_mode = PerfMode::Quiet;
        state.safe_exit();
        assert_eq!(load_config(&dir).last_mode, PerfMode::Quiet);
        // Until the restore has run, the next launch shows what the BIOS has.
        let next = AppState::new(dir.clone());
        assert_eq!(next.config.lock().last_mode, PerfMode::Quiet);
        assert_eq!(*next.current_mode.lock(), SAFE_EXIT_MODE);
        let _ = std::fs::remove_dir_all(dir);
    }
}
