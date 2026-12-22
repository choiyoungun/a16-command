//! Battery charge limit through the official `GB_WMIACPI_Set` methods.
//!
//! BIOS FB06 stores `SetChargePolicy` (0 = full charge, 4 = custom stop) and
//! `SetChargeStop` (percent). Every write is read back before it counts as done.

use crate::state::AppState;
use crate::wmi_acpi::WmiClient;
use serde::Serialize;
use std::time::Duration;
use tauri::Manager;

pub const LIMITS: [u8; 3] = [60, 80, 100];
const POLICY_FULL: u8 = 0;
const POLICY_CUSTOM: u8 = 4;
const READ_BACK_TRIES: u32 = 5;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChargeLimitStatus {
    pub available: bool,
    /// Limit active in the firmware right now; `None` if it cannot be told.
    pub active: Option<u8>,
    /// Limit the user chose in this app; `None` if never set here.
    pub saved: Option<u8>,
    pub error: Option<String>,
}

pub trait ChargePort {
    fn get(&self, method: &str) -> Result<u32, String>;
    fn set(&self, method: &str, data: u8) -> Result<(), String>;
}

impl ChargePort for WmiClient {
    fn get(&self, method: &str) -> Result<u32, String> {
        self.get_u32(method).map_err(|err| err.to_string())
    }

    fn set(&self, method: &str, data: u8) -> Result<(), String> {
        self.set_u8(method, data).map_err(|err| err.to_string())
    }
}

pub fn is_valid_limit(percent: u8) -> bool {
    LIMITS.contains(&percent)
}

fn active_limit(policy: u32, stop: u32) -> Option<u8> {
    if policy == u32::from(POLICY_FULL) {
        return Some(100);
    }
    if policy == u32::from(POLICY_CUSTOM) && (1..=100).contains(&stop) {
        return u8::try_from(stop).ok();
    }
    None
}

pub fn read_limit(port: &dyn ChargePort) -> Result<Option<u8>, String> {
    let policy = port.get("GetChargePolicy")?;
    let stop = port.get("GetChargeStop")?;
    Ok(active_limit(policy, stop))
}

/// Write the limit and confirm it. Does nothing if it is already active.
pub fn apply_limit(port: &dyn ChargePort, percent: u8, wait: Duration) -> Result<(), String> {
    if !is_valid_limit(percent) {
        return Err(format!("unsupported charge limit {percent}%"));
    }
    if read_limit(port)? == Some(percent) {
        return Ok(());
    }
    let policy = if percent == 100 { POLICY_FULL } else { POLICY_CUSTOM };
    port.set("SetChargePolicy", policy)?;
    port.set("SetChargeStop", percent)?;
    let mut last = None;
    for _ in 0..READ_BACK_TRIES {
        std::thread::sleep(wait);
        last = read_limit(port)?;
        if last == Some(percent) {
            return Ok(());
        }
    }
    Err(format!("BIOS did not keep the {percent}% limit (read back {last:?})"))
}

impl AppState {
    pub fn charge_limit_status(&self) -> ChargeLimitStatus {
        let saved = self.config.lock().charge_limit;
        if !self.gigabyte_wmi_present() {
            return ChargeLimitStatus { available: false, active: None, saved, error: None };
        }
        let (active, error) = match read_limit(&self.wmi) {
            Ok(active) => (active, None),
            Err(err) => (None, Some(err)),
        };
        ChargeLimitStatus { available: true, active, saved, error }
    }

    /// Re-apply the saved limit after launch or resume. Never touches the
    /// firmware when the user has not chosen a limit in this app.
    pub fn restore_charge_limit(&self) {
        let Some(percent) = self.config.lock().charge_limit else {
            return;
        };
        if !self.gigabyte_wmi_present() {
            return;
        }
        if let Err(err) = apply_limit(&self.wmi, percent, Duration::from_millis(100)) {
            log::warn!("charge limit restore failed: {err}");
        }
    }
}

#[tauri::command]
pub async fn get_charge_limit(app: tauri::AppHandle) -> Result<ChargeLimitStatus, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().charge_limit_status())
        .await
        .map_err(|err| format!("background task failed: {err}"))
}

#[tauri::command]
pub async fn set_charge_limit(
    app: tauri::AppHandle,
    percent: u8,
) -> Result<ChargeLimitStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if !state.gigabyte_wmi_present() {
            return Err("Gigabyte WMI unavailable (administrator rights required)".to_string());
        }
        apply_limit(&state.wmi, percent, Duration::from_millis(100))?;
        // Saved only after the BIOS confirmed it.
        state.config.lock().charge_limit = Some(percent);
        state.persist().map_err(|err| err.to_string())?;
        Ok(state.charge_limit_status())
    })
    .await
    .map_err(|err| format!("background task failed: {err}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct FakeBios {
        policy: Cell<u32>,
        stop: Cell<u32>,
        ignores_writes: bool,
        writes: RefCell<Vec<(String, u8)>>,
    }

    impl FakeBios {
        fn new(policy: u32, stop: u32, ignores_writes: bool) -> Self {
            Self {
                policy: Cell::new(policy),
                stop: Cell::new(stop),
                ignores_writes,
                writes: RefCell::new(Vec::new()),
            }
        }
    }

    impl ChargePort for FakeBios {
        fn get(&self, method: &str) -> Result<u32, String> {
            match method {
                "GetChargePolicy" => Ok(self.policy.get()),
                "GetChargeStop" => Ok(self.stop.get()),
                other => Err(format!("unexpected getter {other}")),
            }
        }

        fn set(&self, method: &str, data: u8) -> Result<(), String> {
            self.writes.borrow_mut().push((method.to_string(), data));
            if self.ignores_writes {
                return Ok(());
            }
            match method {
                "SetChargePolicy" => self.policy.set(u32::from(data)),
                "SetChargeStop" => self.stop.set(u32::from(data)),
                other => return Err(format!("unexpected setter {other}")),
            }
            Ok(())
        }
    }

    #[test]
    fn applies_80_and_back_to_100() {
        let bios = FakeBios::new(0, 100, false);
        apply_limit(&bios, 80, Duration::ZERO).unwrap();
        assert_eq!((bios.policy.get(), bios.stop.get()), (4, 80));
        assert_eq!(read_limit(&bios), Ok(Some(80)));
        apply_limit(&bios, 100, Duration::ZERO).unwrap();
        assert_eq!((bios.policy.get(), bios.stop.get()), (0, 100));
    }

    #[test]
    fn does_not_write_when_already_active() {
        let bios = FakeBios::new(4, 80, false);
        apply_limit(&bios, 80, Duration::ZERO).unwrap();
        assert!(bios.writes.borrow().is_empty());
    }

    #[test]
    fn reports_a_bios_that_ignores_the_write() {
        let bios = FakeBios::new(0, 100, true);
        assert!(apply_limit(&bios, 80, Duration::ZERO).is_err());
    }

    #[test]
    fn rejects_other_percentages_without_writing() {
        let bios = FakeBios::new(0, 100, false);
        for percent in [0, 50, 79, 101, 255] {
            assert!(apply_limit(&bios, percent, Duration::ZERO).is_err());
        }
        assert!(bios.writes.borrow().is_empty());
    }

    #[test]
    fn full_policy_means_100_even_with_an_old_stop_value() {
        assert_eq!(active_limit(0, 80), Some(100));
        assert_eq!(active_limit(4, 60), Some(60));
        assert_eq!(active_limit(4, 0), None);
        assert_eq!(active_limit(2, 80), None);
    }
}
