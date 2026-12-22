use crate::hardware::{CimClient, HardwareSnapshot, SignedDriver};
use crate::nvidia::query_gpu;
use serde::Serialize;
#[cfg(windows)]
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VendorLink {
    pub id: String,
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpdate {
    pub title: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverCenterSnapshot {
    pub hardware: HardwareSnapshot,
    pub gpu_driver: Option<String>,
    pub drivers: Vec<SignedDriver>,
    pub links: Vec<VendorLink>,
    pub mock: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpdatesSnapshot {
    pub items: Vec<PendingUpdate>,
    pub error: Option<String>,
}

pub fn scan(cim: &CimClient, gigabyte_wmi: bool) -> DriverCenterSnapshot {
    let hardware = cim.hardware(gigabyte_wmi);
    let gpu = query_gpu();
    let drivers = cim.signed_drivers();
    DriverCenterSnapshot {
        links: vendor_links(&hardware, gpu.name.as_deref()),
        gpu_driver: gpu.driver_version,
        hardware,
        drivers,
        mock: cfg!(not(windows)),
    }
}

/// The Windows Update search can take 30 seconds or more, so it is a separate
/// scan: the installed driver list must not wait for it.
pub fn pending_updates() -> PendingUpdatesSnapshot {
    let (items, error) = scan_windows_updates();
    PendingUpdatesSnapshot { items, error }
}

pub fn vendor_links(hardware: &HardwareSnapshot, gpu_name: Option<&str>) -> Vec<VendorLink> {
    let model = hardware
        .board_product
        .clone()
        .unwrap_or_else(|| "GIGABYTE".into());
    let encoded = urlencoding_lite(&model);
    let mut links = vec![
        VendorLink {
            id: "nvidia".into(),
            label: "NVIDIA GeForce Drivers".into(),
            url: "https://www.nvidia.com/Download/index.aspx".into(),
        },
        VendorLink {
            id: "gigabyte".into(),
            label: format!("GIGABYTE Support · {model}"),
            url: format!("https://www.gigabyte.com/Search?keyword={encoded}"),
        },
        VendorLink {
            id: "intel".into(),
            label: "Intel Driver & Support Assistant".into(),
            url: "https://www.intel.com/content/www/us/en/support/detect.html".into(),
        },
        VendorLink {
            id: "amd".into(),
            label: "AMD Drivers and Support".into(),
            url: "https://www.amd.com/en/support".into(),
        },
        VendorLink {
            id: "realtek".into(),
            label: "Realtek Downloads".into(),
            url: "https://www.realtek.com/Download/List".into(),
        },
    ];
    if gpu_name.unwrap_or("").to_ascii_uppercase().contains("AMD") {
        links.retain(|l| l.id != "nvidia" || true);
    }
    links
}

fn urlencoding_lite(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' => c.to_string(),
            ' ' => "%20".into(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

pub fn open_windows_settings(kind: &str) -> Result<(), String> {
    let uri = match kind {
        "optional" => "ms-settings:windowsupdate-optionalupdates",
        "device" => "devmgmt.msc",
        "power" => "ms-settings:powersleep",
        "display" => "ms-settings:display",
        other if other.starts_with("http://") || other.starts_with("https://") => other,
        _ => "ms-settings:windowsupdate",
    };
    open_target(uri)
}

fn scan_windows_updates() -> (Vec<PendingUpdate>, Option<String>) {
    #[cfg(not(windows))]
    {
        (
            vec![PendingUpdate {
                title: "Mock pending driver update".into(),
                kind: "driver".into(),
            }],
            None,
        )
    }
    #[cfg(windows)]
    {
        let script = r#"
$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$result = $searcher.Search("IsInstalled=0")
foreach ($u in $result.Updates) {
  $kind = if ($u.Type -eq 2) { 'driver' } else { 'system' }
  Write-Output ($kind + '|' + $u.Title)
}
"#;
        match run_powershell(script) {
            Ok(stdout) => {
                let pending = stdout
                    .lines()
                    .filter_map(|line| {
                        let (kind, title) = line.split_once('|')?;
                        Some(PendingUpdate {
                            title: title.trim().to_string(),
                            kind: kind.trim().to_string(),
                        })
                    })
                    .collect();
                (pending, None)
            }
            Err(err) => (Vec::new(), Some(err)),
        }
    }
}

#[cfg(windows)]
fn run_powershell(script: &str) -> Result<String, String> {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    hide_window(&mut cmd);
    let output = cmd.output().map_err(|e| format!("powershell: {e}"))?;
    if !output.status.success() {
        return Err(crate::encoding::decode_windows_output(&output.stderr));
    }
    Ok(crate::encoding::decode_windows_output(&output.stdout))
}

fn open_target(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = if target.ends_with(".msc") {
            let mut c = Command::new("mmc");
            c.arg(target);
            c
        } else {
            let mut c = Command::new("cmd");
            c.args(["/C", "start", "", target]);
            c
        };
        hide_window(&mut cmd);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Ok(())
    }
}

#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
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
    use crate::hardware::HardwareSnapshot;

    #[test]
    fn vendor_links_include_detected_board() {
        let hw = HardwareSnapshot {
            form_factor: "laptop".into(),
            gigabyte_laptop: true,
            desktop_mode: false,
            has_battery: true,
            board_manufacturer: Some("GIGABYTE".into()),
            board_product: Some("GIGABYTE GAMING A16 CVH".into()),
            board_version: None,
            bios_version: Some("FB06".into()),
            bios_date: None,
            cpu_name: None,
            cpu_cores: None,
            cpu_threads: None,
            ram_gb: None,
            ram_speed_mhz: None,
            mock: true,
        };
        let links = vendor_links(&hw, Some("NVIDIA GeForce RTX 5060 Laptop GPU"));
        assert!(links.iter().any(|l| l.url.contains("A16")));
        assert!(links.iter().any(|l| l.id == "nvidia"));
    }
}
