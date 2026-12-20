//! Vendor-neutral Network & Bluetooth Stabilization module.
//!
//! Designed as a drop-in shared layer compatible with both SCAR COMMAND
//! and A16 Command. Provides read-only status inspection (no UAC required)
//! and one-click or selective application (batched into a single UAC elevation
//! via hidden PowerShell when not already elevated).
//!
//! Stabilized items:
//! 1. Windows Fast Startup (HiberbootEnabled = 0)
//! 2. powercfg (both AC & DC on active power scheme):
//!    - PCIe Link State Power Management -> Off (0)
//!    - Wireless Adapter Power Saving Mode -> Maximum Performance (0)
//!    - USB Selective Suspend -> Disabled (0)
//! 3. WMI root\wmi MSPower_DeviceEnable = false for USB Root Hubs,
//!    Bluetooth adapters, and Wired/Wireless LAN adapters.
//! 4. Network Adapter Advanced Properties:
//!    - Intel Wi-Fi: MIMOPowerSaveMode = 3 (No SMPS), uAPSDSupport = 0
//!    - Realtek LAN: EnableGreenEthernet = 0, PowerSavingMode = 0, *EEE = 0

use serde::{Deserialize, Serialize};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

// powercfg GUIDs
const SUB_PCIEXPRESS: &str = "501a4d13-42af-4429-9fd1-a8218c268e20";
const SET_PCIE_ASPM: &str = "ee12f906-d277-404b-b6da-e5fa1a576df5";

const SUB_WIFI: &str = "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1";
const SET_WIFI_POWER: &str = "12bbebe6-58d6-4636-95bb-3217ef867c1a";

const SUB_USB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const SET_USB_SUSPEND: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerCfgItemStatus {
    /// "pcie_aspm" | "wifi_power" | "usb_suspend"
    pub id: String,
    pub ac_value: Option<u32>,
    pub dc_value: Option<u32>,
    pub optimized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct AdapterPropStatus {
    pub adapter_name: String,
    pub keyword: String,
    pub display_name: String,
    pub current_value: String,
    pub target_value: String,
    pub optimized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetStabilizeStatus {
    pub available: bool,
    pub is_elevated: bool,
    pub fast_startup_disabled: Option<bool>,
    pub powercfg_items: Vec<PowerCfgItemStatus>,
    pub wmi_total_targets: usize,
    pub wmi_disabled_count: usize,
    pub wmi_requires_admin: bool,
    pub adapter_props: Vec<AdapterPropStatus>,
    pub all_optimized: bool,
    pub summary_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetStabilizeRequest {
    pub fast_startup: bool,
    pub powercfg: bool,
    pub wmi_power_mgmt: bool,
    pub adapter_advanced: bool,
    /// When true and fast_startup is true, sets HiberbootEnabled = 1 (re-enable).
    #[serde(default)]
    pub restore_fast_startup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetStabilizeApplyResult {
    pub ok: bool,
    pub message: String,
    pub status: NetStabilizeStatus,
}

pub fn is_available() -> bool {
    cfg!(windows)
}

/// Reusable PowerShell snippet to re-disable Realtek LAN power-saving properties
/// (e.g. after Realtek driver installation resets them back on).
pub fn realtek_post_install_ps_snippet() -> &'static str {
    r#"
$rtkTargets = @{
  'EnableGreenEthernet' = '0'
  'PowerSavingMode'     = '0'
  '*EEE'                = '0'
}
$rtkNics = Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object {
  $_.InterfaceDescription -match 'Realtek' -or $_.DriverDescription -match 'Realtek'
}
$rtkChanged = 0
foreach ($nic in $rtkNics) {
  $props = Get-NetAdapterAdvancedProperty -Name $nic.Name -ErrorAction SilentlyContinue
  foreach ($kv in $rtkTargets.GetEnumerator()) {
    $match = $props | Where-Object { $_.RegistryKeyword -eq $kv.Key } | Select-Object -First 1
    if ($match -and ($match.RegistryValue -join ',') -ne $kv.Value) {
      try {
        Set-NetAdapterAdvancedProperty -Name $nic.Name -RegistryKeyword $kv.Key -RegistryValue $kv.Value -ErrorAction Stop
        $rtkChanged++
      } catch {}
    }
  }
}
"#
}

#[cfg(windows)]
pub fn is_process_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_process_elevated() -> bool {
    false
}

/// Execute a PowerShell script from memory with hidden window, elevating via a single UAC prompt
/// (ShellExecuteExW "runas" + SW_HIDE) if the current process is not already elevated.
#[cfg(windows)]
pub fn run_ps_script_elevated(script: &str) -> Result<u32, String> {
    use base64::Engine;
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);

    if is_process_elevated() {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to run PowerShell: {}", e))?;
        return Ok(out.status.code().unwrap_or(1) as u32);
    }

    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = "powershell.exe\0".encode_utf16().collect();
    let params_str = format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -EncodedCommand {}\0",
        encoded
    );
    let params: Vec<u16> = params_str.encode_utf16().collect();

    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.lpParameters = params.as_ptr();
        sei.nShow = SW_HIDE;

        if ShellExecuteExW(&mut sei) == 0 {
            return Err("UAC elevation was cancelled or failed.".to_string());
        }

        if sei.hProcess.is_null() {
            return Err("Missing PowerShell process handle".into());
        }

        let wait = WaitForSingleObject(sei.hProcess, INFINITE);
        let mut exit_code: u32 = 1;
        if wait == WAIT_OBJECT_0 {
            GetExitCodeProcess(sei.hProcess, &mut exit_code);
        }
        CloseHandle(sei.hProcess);
        Ok(exit_code)
    }
}

#[cfg(not(windows))]
pub fn run_ps_script_elevated(_script: &str) -> Result<u32, String> {
    Err("Windows only".to_string())
}

#[cfg(windows)]
fn run_powercfg(args: &[&str]) -> Option<String> {
    let out = Command::new("powercfg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    Some(crate::encoding::decode_windows_output(&out.stdout).to_string())
}

#[cfg(windows)]
fn query_powercfg_ac_dc(subgroup: &str, setting: &str) -> (Option<u32>, Option<u32>) {
    let Some(text) = run_powercfg(&["/query", "SCHEME_CURRENT", subgroup, setting]) else {
        return (None, None);
    };
    let mut hex_vals: Vec<u32> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(pos) = trimmed.rfind("0x") {
            let hex = &trimmed[pos + 2..];
            let digits: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if digits.len() >= 4 {
                if let Ok(v) = u32::from_str_radix(&digits, 16) {
                    hex_vals.push(v);
                }
            }
        }
    }
    if hex_vals.len() >= 2 {
        let n = hex_vals.len();
        (Some(hex_vals[n - 2]), Some(hex_vals[n - 1]))
    } else {
        (None, None)
    }
}

#[derive(Debug, Deserialize)]
struct PsInspectPayload {
    #[serde(default)]
    hiberboot_enabled: Option<i32>,
    #[serde(default)]
    wmi_total_targets: usize,
    #[serde(default)]
    wmi_disabled_count: usize,
    #[serde(default)]
    wmi_requires_admin: bool,
    #[serde(default)]
    adapter_props: Vec<AdapterPropStatus>,
}

/// Inspect current Network & Bluetooth stabilization status (read-only, no UAC needed).
pub fn get_net_stabilize_status() -> NetStabilizeStatus {
    #[cfg(not(windows))]
    {
        return NetStabilizeStatus {
            available: false,
            is_elevated: false,
            fast_startup_disabled: None,
            powercfg_items: vec![],
            wmi_total_targets: 0,
            wmi_disabled_count: 0,
            wmi_requires_admin: false,
            adapter_props: vec![],
            all_optimized: false,
            summary_note: "Windows only".to_string(),
        };
    }

    #[cfg(windows)]
    {
        let elevated = is_process_elevated();

        let mut powercfg_items = Vec::with_capacity(3);
        for (id, sub, set) in [
            ("pcie_aspm", SUB_PCIEXPRESS, SET_PCIE_ASPM),
            ("wifi_power", SUB_WIFI, SET_WIFI_POWER),
            ("usb_suspend", SUB_USB, SET_USB_SUSPEND),
        ] {
            let (ac, dc) = query_powercfg_ac_dc(sub, set);
            let optimized = match (ac, dc) {
                (Some(a), Some(d)) => a == 0 && d == 0,
                (Some(a), None) => a == 0,
                (None, Some(d)) => d == 0,
                (None, None) => false,
            };
            powercfg_items.push(PowerCfgItemStatus {
                id: id.to_string(),
                ac_value: ac,
                dc_value: dc,
                optimized,
            });
        }

        let ps = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'
$hiber = $null
try {
  $p = Get-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' -Name 'HiberbootEnabled' -ErrorAction Stop
  $hiber = [int]$p.HiberbootEnabled
} catch {}

$targetIds = @()
try {
  $pnp = Get-CimInstance Win32_PnPEntity -ErrorAction Stop | Where-Object {
    $_.Present -ne $false -and $_.PNPDeviceID -and (
      ($_.PNPClass -eq 'Net' -and $_.PNPDeviceID -match '^(PCI\\VEN_|USB\\VID_)') -or
      ($_.PNPClass -eq 'Bluetooth' -and $_.PNPDeviceID -match '^(USB\\VID_|PCI\\VEN_)') -or
      ($_.PNPDeviceID -match '^USB\\ROOT_HUB')
    )
  }
  $targetIds = @($pnp | ForEach-Object { $_.PNPDeviceID.ToUpperInvariant() } | Select-Object -Unique)
} catch {}

$wmiTotal = 0
$wmiDisabled = 0
$wmiNeedsAdmin = $false
try {
  $wmiAll = Get-CimInstance -Namespace 'root\wmi' -ClassName 'MSPower_DeviceEnable' -ErrorAction Stop
  foreach ($inst in $wmiAll) {
    if (-not $inst.InstanceName) { continue }
    $upper = $inst.InstanceName.ToUpperInvariant()
    $matched = $false
    foreach ($tid in $targetIds) {
      if ($upper.StartsWith($tid)) { $matched = $true; break }
    }
    if ($matched) {
      $wmiTotal++
      if (-not $inst.Enable) { $wmiDisabled++ }
    }
  }
} catch {
  $wmiNeedsAdmin = $true
}

$wantedProps = @(
  @{ Keyword='MIMOPowerSaveMode';   Target='3'; Vendor='Intel' },
  @{ Keyword='uAPSDSupport';        Target='0'; Vendor='Intel' },
  @{ Keyword='EnableGreenEthernet'; Target='0'; Vendor='Realtek' },
  @{ Keyword='PowerSavingMode';     Target='0'; Vendor='Realtek' },
  @{ Keyword='*EEE';                Target='0'; Vendor='Realtek' }
)
$adapterProps = @()
try {
  $nics = Get-NetAdapter -ErrorAction Stop | Where-Object { $_.HardwareInterface -eq $true }
  foreach ($nic in $nics) {
    $desc = "$($nic.InterfaceDescription) $($nic.DriverDescription)"
    $adv = Get-NetAdapterAdvancedProperty -Name $nic.Name -ErrorAction SilentlyContinue
    if (-not $adv) { continue }
    foreach ($wp in $wantedProps) {
      if ($desc -notmatch $wp.Vendor) { continue }
      $m = $adv | Where-Object { $_.RegistryKeyword -eq $wp.Keyword } | Select-Object -First 1
      if ($m) {
        $cur = ($m.RegistryValue -join ',').Trim()
        $adapterProps += [PSCustomObject]@{
          adapter_name  = $nic.InterfaceDescription
          keyword       = $wp.Keyword
          display_name  = if ($m.DisplayName) { [string]$m.DisplayName } else { $wp.Keyword }
          current_value = $cur
          target_value  = $wp.Target
          optimized     = ($cur -eq $wp.Target)
        }
      }
    }
  }
} catch {}

[PSCustomObject]@{
  hiberboot_enabled  = $hiber
  wmi_total_targets  = $wmiTotal
  wmi_disabled_count = $wmiDisabled
  wmi_requires_admin = $wmiNeedsAdmin
  adapter_props      = $adapterProps
} | ConvertTo-Json -Depth 4 -Compress
"#;

        let payload = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                ps,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .and_then(|out| {
                let txt = crate::encoding::decode_windows_output(&out.stdout).trim().to_string();
                serde_json::from_str::<PsInspectPayload>(&txt).ok()
            });

        let (fast_startup_disabled, wmi_total, wmi_disabled, wmi_needs_admin, adapter_props) =
            match payload {
                Some(p) => (
                    p.hiberboot_enabled.map(|v| v == 0),
                    p.wmi_total_targets,
                    p.wmi_disabled_count,
                    p.wmi_requires_admin,
                    p.adapter_props,
                ),
                None => (None, 0, 0, !elevated, Vec::new()),
            };

        let fast_ok = fast_startup_disabled.unwrap_or(false);
        let pcfg_ok = powercfg_items.iter().all(|i| i.optimized);
        let wmi_ok = !wmi_needs_admin && (wmi_total == 0 || wmi_disabled == wmi_total);
        let nic_ok = adapter_props.iter().all(|p| p.optimized);
        let all_optimized = fast_ok && pcfg_ok && wmi_ok && nic_ok;

        let summary_note = if all_optimized {
            "All detected network & Bluetooth power-saving settings are stabilized.".to_string()
        } else if wmi_needs_admin && fast_ok && pcfg_ok && nic_ok {
            "Registry, powercfg, and NIC properties are optimized (WMI check requires admin)."
                .to_string()
        } else {
            "Some power-saving settings can cause Wi-Fi/BT/LAN drops or wake glitches.".to_string()
        };

        NetStabilizeStatus {
            available: true,
            is_elevated: elevated,
            fast_startup_disabled,
            powercfg_items,
            wmi_total_targets: wmi_total,
            wmi_disabled_count: wmi_disabled,
            wmi_requires_admin: wmi_needs_admin,
            adapter_props,
            all_optimized,
            summary_note,
        }
    }
}

/// Apply requested Network & Bluetooth stabilization settings in a single UAC elevation.
pub fn apply_net_stabilize(req: NetStabilizeRequest) -> Result<NetStabilizeApplyResult, String> {
    #[cfg(not(windows))]
    {
        let _ = req;
        return Err("Windows only".to_string());
    }

    #[cfg(windows)]
    {
        if !req.fast_startup && !req.powercfg && !req.wmi_power_mgmt && !req.adapter_advanced {
            return Err("No stabilization options selected.".to_string());
        }

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tmp_dir = std::env::temp_dir();
        let log_path = tmp_dir.join(format!("a16_net_stabilize_{}.log", stamp));
        let log_path_str = log_path.to_string_lossy().replace('\'', "''");

        let mut script = String::new();
        script.push_str("$ErrorActionPreference = 'Continue'\n");
        script.push_str("$notes = New-Object System.Collections.Generic.List[string]\n");

        if req.fast_startup {
            let val = if req.restore_fast_startup { 1 } else { 0 };
            script.push_str(&format!(
                r#"
try {{
  Set-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' -Name 'HiberbootEnabled' -Value {val} -Type DWord -ErrorAction Stop
  $notes.Add('FastStartup={val}')
}} catch {{
  $notes.Add('FastStartupErr:' + $_.Exception.Message)
}}
"#
            ));
        }

        if req.powercfg {
            script.push_str(&format!(
                r#"
$pcfgOk = $true
$pcfgPairs = @(
  @('{SUB_PCIEXPRESS}', '{SET_PCIE_ASPM}'),
  @('{SUB_WIFI}', '{SET_WIFI_POWER}'),
  @('{SUB_USB}', '{SET_USB_SUSPEND}')
)
foreach ($pair in $pcfgPairs) {{
  & powercfg /setacvalueindex SCHEME_CURRENT $pair[0] $pair[1] 0 | Out-Null
  if ($LASTEXITCODE) {{ $pcfgOk = $false }}
  & powercfg /setdcvalueindex SCHEME_CURRENT $pair[0] $pair[1] 0 | Out-Null
  if ($LASTEXITCODE) {{ $pcfgOk = $false }}
}}
& powercfg /setactive SCHEME_CURRENT | Out-Null
if ($pcfgOk -and !$LASTEXITCODE) {{ $notes.Add('PowerCfg=OK') }}
else {{ $notes.Add('PowerCfgErr: some settings unavailable') }}
"#
            ));
        }

        if req.wmi_power_mgmt {
            script.push_str(
                r#"
try {
  $pnp = Get-CimInstance Win32_PnPEntity -ErrorAction Stop | Where-Object {
    $_.Present -ne $false -and $_.PNPDeviceID -and (
      ($_.PNPClass -eq 'Net' -and $_.PNPDeviceID -match '^(PCI\\VEN_|USB\\VID_)') -or
      ($_.PNPClass -eq 'Bluetooth' -and $_.PNPDeviceID -match '^(USB\\VID_|PCI\\VEN_)') -or
      ($_.PNPDeviceID -match '^USB\\ROOT_HUB')
    )
  }
  $targetIds = @($pnp | ForEach-Object { $_.PNPDeviceID.ToUpperInvariant() } | Select-Object -Unique)
  $wmiAll = Get-CimInstance -Namespace 'root\wmi' -ClassName 'MSPower_DeviceEnable' -ErrorAction Stop
  $wmiChanged = 0
  foreach ($inst in $wmiAll) {
    if (-not $inst.InstanceName) { continue }
    $upper = $inst.InstanceName.ToUpperInvariant()
    $matched = $false
    foreach ($tid in $targetIds) {
      if ($upper.StartsWith($tid)) { $matched = $true; break }
    }
    if ($matched -and $inst.Enable) {
      try {
        $inst.Enable = $false
        Set-CimInstance -InputObject $inst -ErrorAction Stop
        $wmiChanged++
      } catch {}
    }
  }
  $notes.Add("WMI_Disabled=$wmiChanged")
} catch {
  $notes.Add('WMIErr:' + $_.Exception.Message)
}
"#,
            );
        }

        if req.adapter_advanced {
            script.push_str(
                r#"
$wantedProps = @(
  @{ Keyword='MIMOPowerSaveMode';   Target='3'; Vendor='Intel' },
  @{ Keyword='uAPSDSupport';        Target='0'; Vendor='Intel' },
  @{ Keyword='EnableGreenEthernet'; Target='0'; Vendor='Realtek' },
  @{ Keyword='PowerSavingMode';     Target='0'; Vendor='Realtek' },
  @{ Keyword='*EEE';                Target='0'; Vendor='Realtek' }
)
$nicChanged = 0
try {
  $nics = Get-NetAdapter -ErrorAction Stop | Where-Object { $_.HardwareInterface -eq $true }
  foreach ($nic in $nics) {
    $desc = "$($nic.InterfaceDescription) $($nic.DriverDescription)"
    $adv = Get-NetAdapterAdvancedProperty -Name $nic.Name -ErrorAction SilentlyContinue
    if (-not $adv) { continue }
    foreach ($wp in $wantedProps) {
      if ($desc -notmatch $wp.Vendor) { continue }
      $m = $adv | Where-Object { $_.RegistryKeyword -eq $wp.Keyword } | Select-Object -First 1
      if ($m -and ($m.RegistryValue -join ',').Trim() -ne $wp.Target) {
        try {
          Set-NetAdapterAdvancedProperty -Name $nic.Name -RegistryKeyword $wp.Keyword -RegistryValue $wp.Target -ErrorAction Stop
          $nicChanged++
        } catch {}
      }
    }
  }
  $notes.Add("NICProps_Changed=$nicChanged")
} catch {
  $notes.Add('NICErr:' + $_.Exception.Message)
}
"#,
            );
        }

        script.push_str(&format!(
            "($notes -join '; ') | Set-Content -Path '{}' -Encoding UTF8\n",
            log_path_str
        ));

        let exec_res = run_ps_script_elevated(&script);
        let summary = std::fs::read_to_string(&log_path)
            .unwrap_or_default()
            .trim()
            .to_string();

        let _ = std::fs::remove_file(&log_path);

        let exit_code = exec_res?;
        let status = get_net_stabilize_status();
        let ok = exit_code == 0 && !summary.contains("Err:");
        let message = if summary.is_empty() {
            if ok {
                "Network & Bluetooth stabilization applied.".to_string()
            } else {
                format!("Stabilization script exited with code {}", exit_code)
            }
        } else {
            summary
        };

        Ok(NetStabilizeApplyResult {
            ok,
            message,
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_keys_round_trip() {
        let a: AdapterPropStatus = serde_json::from_str(r#"{"adapter_name":"LAN","keyword":"EEE","display_name":"EEE","current_value":"1","target_value":"0","optimized":false}"#).unwrap();
        assert_eq!(serde_json::to_value(a).unwrap()["adapterName"], "LAN");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires live Windows power settings"]
    fn live_net_stabilize_status_read_only() {
        let st = get_net_stabilize_status();
        println!(
            "NET STABILIZE: fast_startup_disabled={:?}, powercfg={}, wmi={}/{} (admin_req={}), nic_props={}, all_opt={}",
            st.fast_startup_disabled,
            st.powercfg_items.len(),
            st.wmi_disabled_count,
            st.wmi_total_targets,
            st.wmi_requires_admin,
            st.adapter_props.len(),
            st.all_optimized
        );
        for p in &st.powercfg_items {
            println!("  powercfg {}: ac={:?} dc={:?} opt={}", p.id, p.ac_value, p.dc_value, p.optimized);
        }
        for a in &st.adapter_props {
            println!("  nic {}: {}={} (target={}, opt={})", a.adapter_name, a.keyword, a.current_value, a.target_value, a.optimized);
        }
        assert!(st.available);
        assert_eq!(st.powercfg_items.len(), 3);
    }
}
