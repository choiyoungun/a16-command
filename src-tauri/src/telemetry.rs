use crate::nvidia::{query_gpu, GpuTelemetry};
use crate::wmi_acpi::WmiClient;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub mode: crate::modes::PerfMode,
    /// Saved mode that startup is still re-applying.
    pub restoring: Option<crate::modes::PerfMode>,
    pub restore_error: Option<String>,
    pub game: Option<crate::games::GameStatus>,
    pub cpu_temp_c: Option<u32>,
    pub gpu_temp_c: Option<u32>,
    pub cpu_fan_rpm: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub gpu: GpuTelemetry,
    pub wmi_ok: bool,
    pub errors: Vec<String>,
}

pub fn poll_telemetry(wmi: &WmiClient, mode: crate::modes::PerfMode) -> TelemetrySnapshot {
    let mut errors = Vec::new();
    let cpu_temp_c = read_metric(wmi, "getCpuTemp", &mut errors);
    let mut gpu_temp_c = read_metric(wmi, "getGpuTemp1", &mut errors);
    let cpu_fan_rpm = read_metric(wmi, "getRpm1", &mut errors);
    let gpu_fan_rpm = read_metric(wmi, "getRpm2", &mut errors);
    let gpu = query_gpu();
    if gpu_temp_c.is_none() {
        gpu_temp_c = gpu.temperature_c.map(|v| v.round() as u32);
    }
    if let Some(err) = &gpu.error {
        errors.push(err.clone());
    }

    TelemetrySnapshot {
        mode,
        restoring: None,
        restore_error: None,
        game: None,
        cpu_temp_c,
        gpu_temp_c,
        cpu_fan_rpm,
        gpu_fan_rpm,
        gpu,
        wmi_ok: wmi.status().connected,
        errors,
    }
}

fn read_metric(wmi: &WmiClient, method: &str, errors: &mut Vec<String>) -> Option<u32> {
    match wmi.get_u32(method) {
        Ok(value) => Some(value),
        Err(err) => {
            errors.push(format!("{method}: {err}"));
            None
        }
    }
}
