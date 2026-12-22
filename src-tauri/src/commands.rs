use crate::config::AppConfig;
use crate::diagnostics::{read_diagnostics, DiagnosticsSnapshot};
use crate::drivers::{self, DriverCenterSnapshot, PendingUpdatesSnapshot};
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
use tauri::{AppHandle, Manager, State};

// Tauri 2 runs non-async commands on the main (UI) thread. Every command that
// touches WMI/CIM workers, HID, powercfg, nvidia-smi, tasklist or the network
// is therefore declared "async" and executed on the blocking thread pool, so a
// slow or failing hardware call can never freeze the WebView2 window.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub config: AppConfig,
    pub mode: PerfMode,
    pub restoring: Option<PerfMode>,
    pub wmi: WmiStatus,
    pub hid: HidStatus,
    pub hardware: HardwareSnapshot,
    pub version: String,
    pub platform: String,
}

async fn blocking<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|err| format!("background task failed: {err}"))
}

#[tauri::command(async)]
pub async fn bootstrap(app: AppHandle) -> Result<BootstrapPayload, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let gigabyte = state.gigabyte_wmi_present();
        let config = state.config.lock().clone();
        let wmi = state.wmi.status();
        let hid = state.rgb_status();
        let hardware = state.cim.hardware(gigabyte);
        // Read last: the calls above can take seconds during startup.
        let mode = *state.current_mode.lock();
        let restoring = *state.restoring.lock();
        BootstrapPayload {
            config,
            mode,
            restoring,
            wmi,
            hid,
            hardware,
            version: updater::current_version(),
            platform: std::env::consts::OS.to_string(),
        }
    })
    .await
}

#[tauri::command(async)]
pub async fn get_telemetry(app: AppHandle) -> Result<TelemetrySnapshot, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        if state.detect_resume_jump() {
            state.handle_resume();
        }
        state.maybe_auto_switch_power_source();
        let mode = *state.current_mode.lock();
        let mut snapshot = poll_telemetry(&state.wmi, mode);
        // The mode may have changed while the sensors were read.
        snapshot.mode = *state.current_mode.lock();
        snapshot.restoring = *state.restoring.lock();
        snapshot.restore_error = state.restore_error.lock().clone();
        snapshot.game = state.games.lock().status();
        snapshot
    })
    .await
}

#[tauri::command(async)]
pub async fn set_mode(app: AppHandle, mode: PerfMode) -> Result<PerfMode, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        state.apply_mode(mode).map_err(|err| err.to_string())?;
        Ok(mode)
    })
    .await?
}

#[tauri::command(async)]
pub async fn get_diagnostics(app: AppHandle) -> Result<DiagnosticsSnapshot, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        read_diagnostics(&state.wmi)
    })
    .await
}

#[tauri::command(async)]
pub async fn get_hid_status(app: AppHandle) -> Result<HidStatus, String> {
    blocking(move || app.state::<AppState>().rgb_status()).await
}

#[tauri::command(async)]
pub async fn set_rgb(app: AppHandle, request: RgbRequest) -> Result<HidStatus, String> {
    blocking(move || app.state::<AppState>().set_rgb(request)).await?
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

#[tauri::command(async)]
pub async fn get_power() -> Result<PowerSnapshot, String> {
    blocking(power::snapshot).await
}

#[tauri::command(async)]
pub async fn set_power_plan(guid: String) -> Result<PowerSnapshot, String> {
    blocking(move || {
        power::set_active_plan(&guid)?;
        Ok(power::snapshot())
    })
    .await?
}

#[tauri::command(async)]
pub async fn set_processor_power(
    max_ac: u32,
    max_dc: u32,
    boost_ac: u32,
    boost_dc: u32,
) -> Result<PowerSnapshot, String> {
    blocking(move || {
        power::set_processor(max_ac, max_dc, boost_ac, boost_dc)?;
        Ok(power::snapshot())
    })
    .await?
}

#[tauri::command(async)]
pub async fn set_power_timeouts(
    display_ac: u32,
    display_dc: u32,
    sleep_ac: u32,
    sleep_dc: u32,
) -> Result<PowerSnapshot, String> {
    blocking(move || {
        power::set_timeouts(display_ac, display_dc, sleep_ac, sleep_dc)?;
        Ok(power::snapshot())
    })
    .await?
}

#[tauri::command(async)]
pub async fn get_hardware(app: AppHandle) -> Result<HardwareSnapshot, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        state.cim.hardware(state.gigabyte_wmi_present())
    })
    .await
}

#[tauri::command(async)]
pub async fn set_gpu_power_limit(watts: u32) -> Result<GpuTelemetry, String> {
    blocking(move || nvidia::set_power_limit(watts)).await?
}

#[tauri::command(async)]
pub async fn reset_gpu_power_limit() -> Result<GpuTelemetry, String> {
    blocking(nvidia::reset_power_limit).await?
}

#[tauri::command(async)]
pub async fn get_drivers(app: AppHandle) -> Result<DriverCenterSnapshot, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        drivers::scan(&state.cim, state.gigabyte_wmi_present())
    })
    .await
}

#[tauri::command(async)]
pub async fn get_pending_updates() -> Result<PendingUpdatesSnapshot, String> {
    blocking(drivers::pending_updates).await
}

#[tauri::command(async)]
pub async fn open_system_target(kind: String) -> Result<(), String> {
    blocking(move || drivers::open_windows_settings(&kind)).await?
}

#[tauri::command(async)]
pub async fn check_updates() -> Result<UpdateCheck, String> {
    blocking(updater::check_for_updates).await
}

#[tauri::command(async)]
pub async fn apply_update(app: AppHandle, download_url: String) -> Result<(), String> {
    blocking(move || updater::apply_update(&download_url)).await??;
    app.exit(0);
    Ok(())
}
