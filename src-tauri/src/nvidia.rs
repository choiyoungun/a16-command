use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuTelemetry {
    pub name: Option<String>,
    pub driver_version: Option<String>,
    pub temperature_c: Option<f32>,
    pub utilization_pct: Option<f32>,
    pub memory_used_mb: Option<f32>,
    pub memory_total_mb: Option<f32>,
    pub clock_core_mhz: Option<f32>,
    pub clock_mem_mhz: Option<f32>,
    pub fan_speed_pct: Option<f32>,
    pub power_draw_w: Option<f32>,
    pub power_min_limit_w: Option<f32>,
    pub power_default_limit_w: Option<f32>,
    pub enforced_power_limit_w: Option<f32>,
    pub max_power_limit_w: Option<f32>,
    pub power_limit_adjustable: bool,
    pub available: bool,
    pub error: Option<String>,
}

const QUERY: &str = "name,driver_version,temperature.gpu,utilization.gpu,memory.used,memory.total,clocks.gr,clocks.mem,fan.speed,power.draw,power.min_limit,power.default_limit,enforced.power.limit,power.max_limit";

pub fn parse_nvidia_smi_csv(line: &str) -> GpuTelemetry {
    let parts: Vec<&str> = line.trim().split(',').map(|p| p.trim()).collect();
    if parts.len() < 14 {
        // Backward-compatible short row used by older tests / fallbacks.
        if parts.len() >= 4 {
            return GpuTelemetry {
                name: nonempty(parts[0]),
                power_draw_w: parse_f32(parts[1]),
                enforced_power_limit_w: parse_f32(parts[2]),
                max_power_limit_w: parse_f32(parts[3]),
                available: true,
                ..GpuTelemetry::default()
            };
        }
        return GpuTelemetry {
            available: false,
            error: Some(format!("unexpected nvidia-smi output: {line}")),
            ..GpuTelemetry::default()
        };
    }

    let min = parse_f32(parts[10]);
    let max = parse_f32(parts[13]);
    GpuTelemetry {
        name: nonempty(parts[0]),
        driver_version: nonempty(parts[1]),
        temperature_c: parse_f32(parts[2]),
        utilization_pct: parse_f32(parts[3]),
        memory_used_mb: parse_f32(parts[4]),
        memory_total_mb: parse_f32(parts[5]),
        clock_core_mhz: parse_f32(parts[6]),
        clock_mem_mhz: parse_f32(parts[7]),
        fan_speed_pct: parse_f32(parts[8]),
        power_draw_w: parse_f32(parts[9]),
        power_min_limit_w: min,
        power_default_limit_w: parse_f32(parts[11]),
        enforced_power_limit_w: parse_f32(parts[12]),
        max_power_limit_w: max,
        power_limit_adjustable: matches!((min, max), (Some(a), Some(b)) if b - a > 1.0),
        available: true,
        error: None,
    }
}

fn nonempty(value: &str) -> Option<String> {
    if value.is_empty() || value.eq_ignore_ascii_case("[n/a]") || value.eq_ignore_ascii_case("n/a") {
        None
    } else {
        Some(value.to_string())
    }
}

fn parse_f32(value: &str) -> Option<f32> {
    if value.is_empty() || value.eq_ignore_ascii_case("[n/a]") || value.eq_ignore_ascii_case("n/a") {
        None
    } else {
        value.parse().ok()
    }
}

pub fn query_gpu() -> GpuTelemetry {
    match run_nvidia_smi(&["--query-gpu", QUERY, "--format=csv,noheader,nounits"]) {
        Ok(stdout) => {
            let line = stdout.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            if line.is_empty() {
                GpuTelemetry {
                    available: false,
                    error: Some("nvidia-smi returned no GPU rows".into()),
                    ..GpuTelemetry::default()
                }
            } else {
                parse_nvidia_smi_csv(line)
            }
        }
        Err(err) => GpuTelemetry {
            available: false,
            error: Some(err),
            ..GpuTelemetry::default()
        },
    }
}

pub fn set_power_limit(watts: u32) -> Result<GpuTelemetry, String> {
    let gpu = query_gpu();
    if !gpu.available {
        return Err(gpu.error.unwrap_or_else(|| "NVIDIA GPU not available".into()));
    }
    if !gpu.power_limit_adjustable {
        return Err("GPU power limit is BIOS-locked on this system".into());
    }
    let min = gpu.power_min_limit_w.unwrap_or(0.0).round() as u32;
    let max = gpu.max_power_limit_w.unwrap_or(0.0).round() as u32;
    if watts < min || watts > max {
        return Err(format!("power limit must be between {min}W and {max}W"));
    }
    run_nvidia_smi(&["-pl", &watts.to_string()])?;
    Ok(query_gpu())
}

pub fn reset_power_limit() -> Result<GpuTelemetry, String> {
    let gpu = query_gpu();
    let default = gpu
        .power_default_limit_w
        .ok_or_else(|| "default GPU power limit is unavailable".to_string())?;
    set_power_limit(default.round() as u32)
}

fn run_nvidia_smi(args: &[&str]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args(args);
    hide_window(&mut cmd);
    let output = cmd.output().map_err(|e| format!("nvidia-smi: {e}"))?;
    if !output.status.success() {
        let stderr = crate::encoding::decode_windows_output(&output.stderr);
        return Err(format!("nvidia-smi failed: {stderr}"));
    }
    Ok(crate::encoding::decode_windows_output(&output.stdout))
}

fn hide_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_expanded_csv_row() {
        let gpu = parse_nvidia_smi_csv(
            "NVIDIA GeForce RTX 5080, 572.16, 54, 32, 2048, 16384, 2400, 14001, 41, 180.5, 150, 360, 360, 400",
        );
        assert!(gpu.available);
        assert_eq!(gpu.driver_version.as_deref(), Some("572.16"));
        assert_eq!(gpu.temperature_c, Some(54.0));
        assert!(gpu.power_limit_adjustable);
        assert_eq!(gpu.max_power_limit_w, Some(400.0));
    }

    #[test]
    fn laptop_locked_limit_is_not_adjustable() {
        let gpu = parse_nvidia_smi_csv(
            "NVIDIA GeForce RTX 5060 Laptop GPU, 572.16, 58, 20, 1024, 8192, 1800, 8000, [N/A], 48.12, 50, 50, 50, 50",
        );
        assert!(!gpu.power_limit_adjustable);
        assert_eq!(gpu.enforced_power_limit_w, Some(50.0));
    }

    #[test]
    fn parses_legacy_short_row() {
        let gpu = parse_nvidia_smi_csv("NVIDIA GeForce RTX 5060 Laptop GPU, 48.12, 50.00, 85.00");
        assert!(gpu.available);
        assert_eq!(gpu.power_draw_w, Some(48.12));
        assert_eq!(gpu.max_power_limit_w, Some(85.00));
    }
}
