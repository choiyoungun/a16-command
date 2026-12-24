use crate::config::{load_config, save_config, AppConfig};
use crate::error::{AppError, AppResult};
use crate::games::{Action, GameWatch};
use crate::hid::{apply_rgb, hid_status, HidStatus, RgbRequest};
use crate::modes::{PerfMode, SAFE_EXIT_MODE};
use crate::hardware::CimClient;
use crate::power;
use crate::wmi_acpi::WmiClient;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RESTORE_TRIES: u32 = 4;
const RESTORE_RETRY_WAIT: Duration = Duration::from_secs(1);
/// How long an exit waits for a mode switch that is still running.
const EXIT_WAIT: Duration = Duration::from_secs(10);

pub struct AppState {
    pub config_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    pub wmi: WmiClient,
    pub cim: CimClient,
    pub current_mode: Mutex<PerfMode>,
    /// Held for a whole mode switch, so two switches never mix their BIOS calls.
    mode_switch: Mutex<()>,
    /// Saved mode that startup still has to re-apply. Any other switch clears it.
    pub restoring: Mutex<Option<PerfMode>>,
    pub restore_error: Mutex<Option<String>>,
    pub games: Mutex<GameWatch>,
    pub window_visible: AtomicBool,
    pub last_tick: Mutex<Instant>,
    pub last_ac_online: Mutex<Option<bool>>,
    pub exiting: AtomicBool,
    pub color_cycle: crate::rgb_cycle::ColorCycle,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        let config = load_config(&config_dir);
        let restoring = config.restore_mode_on_startup.then_some(config.last_mode);
        Self {
            config_dir,
            config: Mutex::new(config),
            wmi: WmiClient::connect(),
            cim: CimClient::connect(),
            // The last exit left the BIOS in this mode. The saved mode is shown
            // only once `restore_startup_mode` has applied it.
            current_mode: Mutex::new(SAFE_EXIT_MODE),
            mode_switch: Mutex::new(()),
            restoring: Mutex::new(restoring),
            restore_error: Mutex::new(None),
            games: Mutex::new(GameWatch::default()),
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
        self.switch_and_save(mode, true)
    }

    fn switch_and_save(&self, mode: PerfMode, by_user: bool) -> AppResult<()> {
        // A new choice replaces a startup restore that has not finished yet.
        *self.restoring.lock() = None;
        *self.restore_error.lock() = None;
        let _switch = self.mode_switch.lock();
        if self.exiting.load(Ordering::SeqCst) {
            // Too late for the BIOS, but the next launch can use the choice.
            self.config.lock().last_mode = mode;
            return self.persist();
        }
        self.switch_bios(mode)?;
        if by_user {
            self.games.lock().user_chose_mode();
        }
        self.config.lock().last_mode = mode;
        self.persist()
    }

    /// Call only while holding `mode_switch`.
    fn switch_bios(&self, mode: PerfMode) -> AppResult<()> {
        let status = self.wmi.status();
        if !status.connected {
            return Err(AppError::msg(status.message));
        }
        self.wmi.apply_mode(mode)?;
        *self.current_mode.lock() = mode;
        Ok(())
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
        // A running game keeps Gaming; the new mode follows when it ends.
        let deferred = self.games.lock().change_return(mode);
        let result = if deferred {
            self.config.lock().last_mode = mode;
            self.persist()
        } else {
            self.switch_and_save(mode, false)
        };
        if let Err(err) = result {
            log::warn!("AC/battery auto-switch failed: {err}");
        }
    }

    /// Switch to Gaming while a game runs and back afterwards. The saved mode is
    /// not touched, so an exit during a game does not lose it. A failed switch is
    /// tried again on the next tick.
    pub fn maybe_auto_switch_game(&self) {
        let (enabled, paths) = {
            let cfg = self.config.lock();
            (cfg.auto_game_mode, cfg.game_paths.clone())
        };
        {
            let mut games = self.games.lock();
            let found = if enabled { games.find(&paths) } else { None };
            games.set_game(found);
        }
        if self.restoring.lock().is_some() {
            return;
        }
        let current = *self.current_mode.lock();
        if self.games.lock().decide(current) == Action::Nothing {
            return;
        }
        let _switch = self.mode_switch.lock();
        if self.exiting.load(Ordering::SeqCst) {
            return;
        }
        // Decide again: the mode may have changed while waiting.
        let current = *self.current_mode.lock();
        let action = self.games.lock().decide(current);
        let result = match action {
            Action::Nothing => Ok(()),
            Action::Boost => self
                .switch_bios(PerfMode::Gaming)
                .map(|()| self.games.lock().boosted_from(current)),
            Action::Return(mode) => self
                .switch_bios(mode)
                .map(|()| self.games.lock().returned()),
        };
        if let Err(err) = result {
            log::warn!("game auto-switch failed: {err}");
        }
    }

    /// Re-apply the saved mode after launch. WMI can be slow or not ready yet at
    /// that point, so it tries again, and it stops when another mode is chosen.
    /// It never writes the saved mode.
    pub fn restore_startup_mode(&self) {
        let mut error = String::new();
        for attempt in 0..RESTORE_TRIES {
            if attempt > 0 {
                std::thread::sleep(RESTORE_RETRY_WAIT);
                if !self.wmi.status().connected {
                    self.wmi.reconnect();
                }
            }
            let _switch = self.mode_switch.lock();
            let Some(mode) = *self.restoring.lock() else {
                return;
            };
            if self.exiting.load(Ordering::SeqCst) {
                return;
            }
            match self.switch_bios(mode) {
                Ok(()) => {
                    *self.restoring.lock() = None;
                    return;
                }
                Err(err) => error = err.to_string(),
            }
            // Waiting helps neither a missing driver nor missing rights.
            if self.wmi.status().definition_missing || !crate::elevation::is_elevated() {
                break;
            }
        }
        if self.restoring.lock().take().is_some() {
            log::warn!("startup mode restore failed: {error}");
            *self.restore_error.lock() = Some(error);
        }
    }

    pub fn handle_resume(&self) {
        self.wmi.reconnect();
        {
            let _switch = self.mode_switch.lock();
            let mode = *self.current_mode.lock();
            if let Err(err) = self.wmi.apply_mode(mode) {
                log::warn!("resume mode re-apply failed: {err}");
            }
        }
        self.restore_charge_limit();
        if self.color_cycle.is_running() {
            // Re-open the LampArray handle after resume.
            let saved = self.config.lock().rgb.clone();
            self.color_cycle.stop();
            if let Some(req) = saved {
                if let Err(err) = self.color_cycle.start(&req) {
                    log::warn!("resume keyboard lighting restart failed: {err}");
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
        // Leave the closest firmware effect behind, since nothing draws anymore.
        let lighting = self.config.lock().rgb.clone();
        match lighting {
            Some(req) if self.color_cycle.is_running() && req.mode.has_firmware_version() => {
                if let Err(err) = self.hand_back_to_firmware(&req) {
                    log::warn!("exit keyboard lighting failed: {err}");
                }
            }
            _ => self.color_cycle.stop(),
        }
        // Let a running switch finish first: it saves the mode the user chose,
        // and its calls must not land after the return to Gaming.
        let _switch = self.mode_switch.try_lock_for(EXIT_WAIT);
        if self.wmi.status().connected {
            if let Err(err) = self.wmi.apply_mode(SAFE_EXIT_MODE) {
                log::warn!("safe exit restore to Gaming failed: {err}");
            }
        }
        *self.current_mode.lock() = SAFE_EXIT_MODE;
        let _ = self.persist();
    }

    pub fn set_rgb(&self, req: RgbRequest) -> Result<HidStatus, String> {
        let status = if req.mode.is_software() {
            match self.color_cycle.start(&req) {
                Ok(()) => {
                    let mut status = hid_status();
                    status.message = format!("{:?} running (HID LampArray)", req.mode);
                    status
                }
                // Keyboards without LampArray still get the firmware version.
                Err(_) if req.mode.has_firmware_version() => apply_rgb(&req)?,
                Err(err) => return Err(err),
            }
        } else {
            self.hand_back_to_firmware(&req)?
        };
        self.config.lock().rgb = Some(req);
        let _ = self.persist();
        Ok(status)
    }

    /// Stop drawing and let the keyboard firmware show `req`.
    fn hand_back_to_firmware(&self, req: &RgbRequest) -> Result<HidStatus, String> {
        if self.color_cycle.is_running() {
            // Prepare the firmware first, so its old effect does not flash up.
            let _ = apply_rgb(req);
            self.color_cycle.stop();
            // Give the keyboard a moment to settle back into autonomous mode.
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        apply_rgb(req)
    }

    /// Resume the saved app-drawn lighting after launch. Wave and Off are left
    /// to the keyboard firmware, which keeps its last state.
    pub fn restore_startup_rgb(&self) {
        let saved = self.config.lock().rgb.clone();
        if let Some(req) = saved.filter(|req| req.mode.is_software()) {
            if let Err(err) = self.color_cycle.start(&req) {
                log::warn!("startup keyboard lighting restore failed: {err}");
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
        assert_eq!(*next.restoring.lock(), Some(PerfMode::Quiet));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_restore_is_reported_and_keeps_the_saved_mode() {
        let dir = std::env::temp_dir().join(format!("a16-restore-test-{}", std::process::id()));
        let state = AppState::new(dir.clone());
        if state.wmi.status().connected {
            // Never switch modes on a real GIGABYTE laptop (or the Linux mock).
            return;
        }
        state.config.lock().last_mode = PerfMode::Quiet;
        *state.restoring.lock() = Some(PerfMode::Quiet);
        state.restore_startup_mode();
        assert_eq!(*state.restoring.lock(), None);
        assert!(state.restore_error.lock().is_some());
        assert_eq!(state.config.lock().last_mode, PerfMode::Quiet);
        assert_eq!(*state.current_mode.lock(), SAFE_EXIT_MODE);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn choosing_a_mode_cancels_the_startup_restore() {
        let dir = std::env::temp_dir().join(format!("a16-cancel-test-{}", std::process::id()));
        let state = AppState::new(dir.clone());
        if state.wmi.status().connected {
            return;
        }
        *state.restoring.lock() = Some(PerfMode::Gaming);
        let _ = state.apply_mode(PerfMode::Quiet);
        assert_eq!(*state.restoring.lock(), None);
        // The restore that was still waiting now has nothing left to do.
        state.restore_startup_mode();
        assert!(state.restore_error.lock().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
