use crate::config::AppConfig;
use crate::diagnostics::{read_diagnostics, DiagnosticsSnapshot};
use crate::error::AppResult;
use crate::hid::{HidStatus, RgbRequest};
use crate::modes::PerfMode;
use crate::state::AppState;
use crate::telemetry::{poll_telemetry, TelemetrySnapshot};
use crate::wmi_acpi::WmiStatus;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub config: AppConfig,
    pub mode: PerfMode,
    pub wmi: WmiStatus,
    pub hid: HidStatus,
    pub platform: String,
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> BootstrapPayload {
    BootstrapPayload {
        config: state.config.lock().clone(),
        mode: *state.current_mode.lock(),
        wmi: state.wmi.status(),
        hid: state.rgb_status(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
pub fn get_telemetry(state: State<AppState>) -> TelemetrySnapshot {
    if state.detect_resume_jump() {
        state.handle_resume();
    }
    poll_telemetry(&state.wmi)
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
pub fn set_language(state: State<AppState>, language: String) -> AppResult<AppConfig> {
    {
        let mut cfg = state.config.lock();
        cfg.language = if language == "en" { "en".into() } else { "ko".into() };
    }
    state.persist()?;
    Ok(state.config.lock().clone())
}

#[tauri::command]
pub fn set_restore_on_startup(state: State<AppState>, enabled: bool) -> AppResult<AppConfig> {
    state.config.lock().restore_mode_on_startup = enabled;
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
