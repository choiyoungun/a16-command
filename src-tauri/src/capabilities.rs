use crate::{display, nvidia, razer_mouse, state::AppState};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    device_kind: &'static str,
    acpi_control: bool,
    gigabyte_wmi: bool,
    rgb_keyboard: bool,
    display_refresh: bool,
    power_options: bool,
    razer_mouse: bool,
    desktop_gpu_power: bool,
    driver_center: bool,
}

#[tauri::command]
pub async fn get_capabilities(app: tauri::AppHandle) -> Result<Capabilities, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        capabilities_blocking(&app.state::<AppState>())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

fn capabilities_blocking(state: &AppState) -> Result<Capabilities, String> {
    let wmi = state.gigabyte_wmi_present();
    let hw = state.cim.hardware(wmi);
    let laptop = hw.form_factor == "laptop" || wmi;
    let hid = state.rgb_status();
    Ok(Capabilities {
        device_kind: if laptop { "laptop" } else { "desktop" },
        acpi_control: wmi,
        gigabyte_wmi: wmi,
        rgb_keyboard: hid.connected && !hid.mock,
        display_refresh: display::get_display_refresh_rates().supported_hz.len() > 1,
        power_options: cfg!(windows) && crate::power::list_plans().is_ok(),
        razer_mouse: razer_mouse::present(),
        desktop_gpu_power: !laptop && nvidia::query_gpu().power_limit_adjustable,
        driver_center: cfg!(windows),
    })
}
