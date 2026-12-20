use crate::config::{load_config, save_config, AppConfig};
use crate::error::AppResult;
use crate::hid::{apply_rgb, hid_status, HidStatus, RgbRequest};
use crate::modes::{PerfMode, SAFE_EXIT_MODE};
use crate::wmi_acpi::WmiClient;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub struct AppState {
    pub config_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    pub wmi: WmiClient,
    pub current_mode: Mutex<PerfMode>,
    pub window_visible: AtomicBool,
    pub last_tick: Mutex<Instant>,
    pub exiting: AtomicBool,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        let config = load_config(&config_dir);
        let mode = config.last_mode;
        Self {
            config_dir,
            config: Mutex::new(config),
            wmi: WmiClient::connect(),
            current_mode: Mutex::new(mode),
            window_visible: AtomicBool::new(true),
            last_tick: Mutex::new(Instant::now()),
            exiting: AtomicBool::new(false),
        }
    }

    pub fn persist(&self) -> AppResult<()> {
        let cfg = self.config.lock().clone();
        save_config(&self.config_dir, &cfg)
    }

    pub fn apply_mode(&self, mode: PerfMode) -> AppResult<()> {
        self.wmi.apply_mode(mode)?;
        *self.current_mode.lock() = mode;
        self.config.lock().last_mode = mode;
        self.persist()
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
    }

    pub fn detect_resume_jump(&self) -> bool {
        let mut last = self.last_tick.lock();
        let now = Instant::now();
        let jumped = now.duration_since(*last).as_secs() >= 12;
        *last = now;
        jumped
    }

    pub fn safe_exit(&self) {
        if self.exiting.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Err(err) = self.wmi.apply_mode(SAFE_EXIT_MODE) {
            log::warn!("safe exit restore to Gaming failed: {err}");
        }
        *self.current_mode.lock() = SAFE_EXIT_MODE;
        self.config.lock().last_mode = SAFE_EXIT_MODE;
        let _ = self.persist();
    }

    pub fn set_rgb(&self, req: RgbRequest) -> Result<HidStatus, String> {
        apply_rgb(&req)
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
}
