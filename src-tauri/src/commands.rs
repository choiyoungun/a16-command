use crate::config::AppConfig;
use crate::diagnostics::{read_diagnostics, DiagnosticsSnapshot};
use crate::drivers::{self, DriverCenterSnapshot};
use crate::error::AppResult;
use crate::hardware::HardwareSnapshot;
use crate::hid::{HidStatus, RgbRequest};
use crate::modes::PerfMode;
use crate::nvidia::{self, GpuTelemetry};
use crate::power::{self, PowerSnapshot};
use crate::state::AppState;
use crate::telemetry::{poll_telemetry, TelemetrySnapshot};
use crate::updater::{self, UpdateCheck};
use crate::wmi_acpi::WmiStatus;
use serde::Serialize;
use tauri::{AppHandle, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub config: AppConfig,
    pub mode: PerfMode,
    pub wmi: WmiStatus,
    pub hid: HidStatus,
    pub hardware: HardwareSnapshot,
    pub version: String,
    pub platform: String,
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> BootstrapPayload {
    let gigabyte = state.gigabyte_wmi_present();
    BootstrapPayload {
        config: state.config.lock().clone(),
        mode: *state.current_mode.lock(),
        wmi: state.wmi.status(),
        hid: state.rgb_status(),
        hardware: state.cim.hardware(gigabyte),
        version: updater::current_version(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
pub fn get_telemetry(state: State<AppState>) -> TelemetrySnapshot {
    if state.detect_resume_jump() {
        state.handle_resume();
    }
    state.maybe_auto_switch_power_source();
    let mode = *state.current_mode.lock();
    poll_telemetry(&state.wmi, mode)
}

#[tauri::command]
pub fn set_mode(state: State<AppState>, mode: PerfMode) -> AppResult<PerfMode> {
    state.apply_mode(mode)?;
    Ok(mode)
}

#[tauri::command]
pub fn get_diagnostics(state: State<AppState>) -> DiagnosticsSnapshot {
    read_diagnostics(&state.wmi)
}

#[tauri::command]
pub fn get_hid_status(state: State<AppState>) -> HidStatus {
    state.rgb_status()
}

#[tauri::command]
pub fn set_rgb(state: State<AppState>, request: RgbRequest) -> Result<HidStatus, String> {
    state.set_rgb(request)
}

#[tauri::command]
pub fn set_language(app: AppHandle, state: State<AppState>, language: String) -> AppResult<AppConfig> {
    {
        let mut cfg = state.config.lock();
        cfg.language = if language == "en" { "en".into() } else { "ko".into() };
    }
    state.persist()?;
    if let Err(err) = crate::tray::refresh_menu(&app) {
        log::warn!("tray menu: {err}");
    }
    Ok(state.config.lock().clone())
}

#[tauri::command]
pub fn set_restore_on_startup(state: State<AppState>, enabled: bool) -> AppResult<AppConfig> {
    state.config.lock().restore_mode_on_startup = enabled;
    state.persist()?;
    Ok(state.config.lock().clone())
}

#[tauri::command]
pub fn set_power_autoswitch(
    state: State<AppState>,
    enabled: bool,
    ac_mode: PerfMode,
    battery_mode: PerfMode,
) -> AppResult<AppConfig> {
    {
        let mut cfg = state.config.lock();
        cfg.auto_switch_on_power_source = enabled;
        cfg.ac_mode = ac_mode;
        cfg.battery_mode = battery_mode;
    }
    state.persist()?;
    Ok(state.config.lock().clone())
}

#[tauri::command]
pub fn set_window_visible(state: State<AppState>, visible: bool) {
    state
        .window_visible
        .store(visible, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
pub fn poll_interval_ms(state: State<AppState>) -> u64 {
    if state
        .window_visible
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        2000
    } else {
        8000
    }
}

#[tauri::command]
pub fn get_power() -> PowerSnapshot {
    power::snapshot()
}

#[tauri::command]
pub fn set_power_plan(guid: String) -> Result<PowerSnapshot, String> {
    power::set_active_plan(&guid)?;
    Ok(power::snapshot())
}

#[tauri::command]
pub fn set_processor_power(
    max_ac: u32,
    max_dc: u32,
    boost_ac: u32,
    boost_dc: u32,
) -> Result<PowerSnapshot, String> {
    power::set_processor(max_ac, max_dc, boost_ac, boost_dc)?;
    Ok(power::snapshot())
}

#[tauri::command]
pub fn set_power_timeouts(
    display_ac: u32,
    display_dc: u32,
    sleep_ac: u32,
    sleep_dc: u32,
) -> Result<PowerSnapshot, String> {
    power::set_timeouts(display_ac, display_dc, sleep_ac, sleep_dc)?;
    Ok(power::snapshot())
}

#[tauri::command]
pub fn get_hardware(state: State<AppState>) -> HardwareSnapshot {
    state.cim.hardware(state.gigabyte_wmi_present())
}

#[tauri::command]
pub fn set_gpu_power_limit(watts: u32) -> Result<GpuTelemetry, String> {
    nvidia::set_power_limit(watts)
}

#[tauri::command]
pub fn reset_gpu_power_limit() -> Result<GpuTelemetry, String> {
    nvidia::reset_power_limit()
}

#[tauri::command]
pub fn get_drivers(state: State<AppState>) -> DriverCenterSnapshot {
    drivers::scan(&state.cim, state.gigabyte_wmi_present())
}

#[tauri::command]
pub fn open_system_target(kind: String) -> Result<(), String> {
    drivers::open_windows_settings(&kind)
}

#[tauri::command]
pub fn check_updates() -> UpdateCheck {
    updater::check_for_updates()
}

#[tauri::command]
pub fn apply_update(app: AppHandle, download_url: String) -> Result<(), String> {
    updater::apply_update(&download_url)?;
    app.exit(0);
    Ok(())
}
