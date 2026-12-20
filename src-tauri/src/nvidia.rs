use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuTelemetry {
    pub name: Option<String>,
    pub power_draw_w: Option<f32>,
    pub enforced_power_limit_w: Option<f32>,
    pub max_power_limit_w: Option<f32>,
    pub available: bool,
    pub error: Option<String>,
}

pub fn parse_nvidia_smi_csv(line: &str) -> GpuTelemetry {
    let parts: Vec<&str> = line.trim().split(',').map(|p| p.trim()).collect();
    if parts.len() < 4 {
        return GpuTelemetry {
            available: false,
            error: Some(format!("unexpected nvidia-smi output: {line}")),
            ..GpuTelemetry::default()
        };
    }

    GpuTelemetry {
        name: nonempty(parts[0]),
        power_draw_w: parse_f32(parts[1]),
        enforced_power_limit_w: parse_f32(parts[2]),
        max_power_limit_w: parse_f32(parts[3]),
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
    match run_nvidia_smi() {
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

fn run_nvidia_smi() -> Result<String, String> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,power.draw,enforced.power.limit,power.max_limit",
        "--format=csv,noheader,nounits",
    ]);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().map_err(|e| format!("nvidia-smi: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("nvidia-smi failed: {stderr}"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typical_csv_row() {
        let gpu = parse_nvidia_smi_csv("NVIDIA GeForce RTX 5060 Laptop GPU, 48.12, 50.00, 85.00");
        assert!(gpu.available);
        assert_eq!(gpu.name.as_deref(), Some("NVIDIA GeForce RTX 5060 Laptop GPU"));
        assert_eq!(gpu.power_draw_w, Some(48.12));
        assert_eq!(gpu.enforced_power_limit_w, Some(50.00));
        assert_eq!(gpu.max_power_limit_w, Some(85.00));
    }

    #[test]
    fn treats_na_as_missing() {
        let gpu = parse_nvidia_smi_csv("GPU, [N/A], 75.0, N/A");
        assert!(gpu.available);
        assert_eq!(gpu.power_draw_w, None);
        assert_eq!(gpu.max_power_limit_w, None);
        assert_eq!(gpu.enforced_power_limit_w, Some(75.0));
    }
}
