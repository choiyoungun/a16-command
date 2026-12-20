use serde::Serialize;
#[cfg(windows)]
use std::process::Command;

const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
const PROCTHROTTLEMAX: &str = "bc5038f7-23e0-4960-96da-33abaf5935ec";
const PERFBOOSTMODE: &str = "be337238-0d82-4146-a960-4f3749d470c7";
const SUB_VIDEO: &str = "7516b95f-f776-4464-8c53-06167f40cc99";
const VIDEOIDLE: &str = "3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e";
const SUB_SLEEP: &str = "238c9fa8-0aad-41ed-83f4-97be242c8f20";
const STANDBYIDLE: &str = "29f6c1db-86da-48c5-9fdb-f2b67b1f44da";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryStatus {
    pub percent: Option<u8>,
    pub ac_online: bool,
    pub charging: bool,
    pub remaining_seconds: Option<u32>,
    pub has_battery: bool,
    pub mock: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessorPower {
    pub max_ac: u32,
    pub max_dc: u32,
    pub boost_ac: u32,
    pub boost_dc: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeoutPair {
    pub ac_seconds: u32,
    pub dc_seconds: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSnapshot {
    pub battery: BatteryStatus,
    pub plans: Vec<PowerPlan>,
    pub processor: ProcessorPower,
    pub display_timeout: TimeoutPair,
    pub sleep_timeout: TimeoutPair,
    pub mock: bool,
    pub error: Option<String>,
}

pub fn snapshot() -> PowerSnapshot {
    let battery = battery_status();
    match list_plans() {
        Ok(plans) => PowerSnapshot {
            processor: read_processor().unwrap_or(ProcessorPower {
                max_ac: 100,
                max_dc: 100,
                boost_ac: 2,
                boost_dc: 2,
            }),
            display_timeout: read_timeout(SUB_VIDEO, VIDEOIDLE).unwrap_or(TimeoutPair {
                ac_seconds: 600,
                dc_seconds: 300,
            }),
            sleep_timeout: read_timeout(SUB_SLEEP, STANDBYIDLE).unwrap_or(TimeoutPair {
                ac_seconds: 1800,
                dc_seconds: 900,
            }),
            battery,
            plans,
            mock: cfg!(not(windows)),
            error: None,
        },
        Err(err) => PowerSnapshot {
            battery,
            plans: mock_plans(),
            processor: ProcessorPower {
                max_ac: 100,
                max_dc: 80,
                boost_ac: 2,
                boost_dc: 0,
            },
            display_timeout: TimeoutPair {
                ac_seconds: 600,
                dc_seconds: 180,
            },
            sleep_timeout: TimeoutPair {
                ac_seconds: 1800,
                dc_seconds: 600,
            },
            mock: true,
            error: Some(err),
        },
    }
}

pub fn battery_status() -> BatteryStatus {
    #[cfg(windows)]
    {
        windows_battery()
    }
    #[cfg(not(windows))]
    {
        BatteryStatus {
            percent: Some(76),
            ac_online: true,
            charging: true,
            remaining_seconds: Some(5400),
            has_battery: true,
            mock: true,
        }
    }
}

pub fn set_active_plan(guid: &str) -> Result<(), String> {
    if !is_guid(guid) {
        return Err("invalid power plan GUID".into());
    }
    run_powercfg(&["/setactive", guid]).map(|_| ())
}

pub fn set_processor(max_ac: u32, max_dc: u32, boost_ac: u32, boost_dc: u32) -> Result<(), String> {
    let max_ac = max_ac.clamp(1, 100);
    let max_dc = max_dc.clamp(1, 100);
    let boost_ac = boost_ac.min(2);
    let boost_dc = boost_dc.min(2);
    set_ac_dc(SUB_PROCESSOR, PROCTHROTTLEMAX, max_ac, max_dc)?;
    set_ac_dc(SUB_PROCESSOR, PERFBOOSTMODE, boost_ac, boost_dc)?;
    refresh_active_scheme()
}

pub fn set_timeouts(
    display_ac: u32,
    display_dc: u32,
    sleep_ac: u32,
    sleep_dc: u32,
) -> Result<(), String> {
    run_powercfg(&["/change", "monitor-timeout-ac", &minutes(display_ac)])?;
    run_powercfg(&["/change", "monitor-timeout-dc", &minutes(display_dc)])?;
    run_powercfg(&["/change", "standby-timeout-ac", &minutes(sleep_ac)])?;
    run_powercfg(&["/change", "standby-timeout-dc", &minutes(sleep_dc)])?;
    Ok(())
}

fn minutes(seconds: u32) -> String {
    ((seconds + 59) / 60).to_string()
}

pub(crate) fn list_plans() -> Result<Vec<PowerPlan>, String> {
    let output = run_powercfg(&["/list"])?;
    let plans = parse_plan_list(&output);
    if plans.is_empty() {
        Err("powercfg /list returned no plans".into())
    } else {
        Ok(plans)
    }
}

pub fn parse_plan_list(output: &str) -> Vec<PowerPlan> {
    let mut plans = Vec::new();
    for line in output.lines() {
        if let Some(guid) = extract_guid(line) {
            let name = line
                .split('(')
                .nth(1)
                .and_then(|rest| rest.split(')').next())
                .unwrap_or("Power plan")
                .trim()
                .to_string();
            plans.push(PowerPlan {
                guid,
                name,
                active: line.contains('*'),
            });
        }
    }
    plans
}

fn extract_guid(line: &str) -> Option<String> {
    for (idx, _) in line.char_indices() {
        let end = idx + 36;
        if end <= line.len() && line.is_char_boundary(end) {
            let slice = &line[idx..end];
            if is_guid(slice) {
                return Some(slice.to_ascii_lowercase());
            }
        }
    }
    None
}

fn is_guid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && parts[0].len() == 8
        && parts[1].len() == 4
        && parts[2].len() == 4
        && parts[3].len() == 4
        && parts[4].len() == 12
        && value.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn read_processor() -> Result<ProcessorPower, String> {
    let max = query_ac_dc(SUB_PROCESSOR, PROCTHROTTLEMAX)?;
    let boost = query_ac_dc(SUB_PROCESSOR, PERFBOOSTMODE)?;
    Ok(ProcessorPower {
        max_ac: max.0,
        max_dc: max.1,
        boost_ac: boost.0,
        boost_dc: boost.1,
    })
}

fn read_timeout(subgroup: &str, setting: &str) -> Result<TimeoutPair, String> {
    let (ac, dc) = query_ac_dc(subgroup, setting)?;
    Ok(TimeoutPair {
        ac_seconds: ac,
        dc_seconds: dc,
    })
}

fn query_ac_dc(subgroup: &str, setting: &str) -> Result<(u32, u32), String> {
    let output = run_powercfg(&["/query", "SCHEME_CURRENT", subgroup, setting])?;
    parse_ac_dc_indexes(&output).ok_or_else(|| "could not parse powercfg query".into())
}

pub fn parse_ac_dc_indexes(output: &str) -> Option<(u32, u32)> {
    let mut values = Vec::new();
    for line in output.lines() {
        if let Some(idx) = line.to_ascii_lowercase().rfind("0x") {
            if let Ok(v) = u32::from_str_radix(line[idx + 2..].trim(), 16) {
                values.push(v);
            }
        }
    }
    if values.len() >= 2 {
        Some((values[values.len() - 2], values[values.len() - 1]))
    } else {
        None
    }
}

fn set_ac_dc(subgroup: &str, setting: &str, ac: u32, dc: u32) -> Result<(), String> {
    run_powercfg(&[
        "/setacvalueindex",
        "SCHEME_CURRENT",
        subgroup,
        setting,
        &ac.to_string(),
    ])?;
    run_powercfg(&[
        "/setdcvalueindex",
        "SCHEME_CURRENT",
        subgroup,
        setting,
        &dc.to_string(),
    ])?;
    Ok(())
}

fn refresh_active_scheme() -> Result<(), String> {
    let output = run_powercfg(&["/getactivescheme"])?;
    if let Some(guid) = extract_guid(&output) {
        run_powercfg(&["/setactive", &guid]).map(|_| ())
    } else {
        Ok(())
    }
}

fn run_powercfg(args: &[&str]) -> Result<String, String> {
    #[cfg(not(windows))]
    {
        let _ = args;
        return Err("powercfg is available on Windows".into());
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powercfg");
        cmd.args(args);
        hide_window(&mut cmd);
        let output = cmd.output().map_err(|e| format!("powercfg: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "powercfg failed: {}",
                crate::encoding::decode_windows_output(&output.stderr)
            ));
        }
        Ok(decode_oem(&output.stdout))
    }
}

#[cfg(windows)]
fn decode_oem(bytes: &[u8]) -> String {
    crate::encoding::decode_windows_output(bytes)
}

#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(windows)]
fn windows_battery() -> BatteryStatus {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok.is_err() {
        return BatteryStatus {
            percent: None,
            ac_online: true,
            charging: false,
            remaining_seconds: None,
            has_battery: false,
            mock: false,
        };
    }
    let percent = if status.BatteryLifePercent <= 100 {
        Some(status.BatteryLifePercent)
    } else {
        None
    };
    let remaining = if status.BatteryLifeTime != u32::MAX {
        Some(status.BatteryLifeTime)
    } else {
        None
    };
    let has_battery = status.BatteryFlag != 128 && status.BatteryFlag != 255;
    BatteryStatus {
        percent,
        ac_online: status.ACLineStatus != 0,
        charging: status.BatteryFlag & 8 != 0,
        remaining_seconds: remaining,
        has_battery,
        mock: false,
    }
}

fn mock_plans() -> Vec<PowerPlan> {
    vec![
        PowerPlan {
            guid: "381b4222-f694-41f0-9685-ff5bb260df2e".into(),
            name: "Balanced".into(),
            active: true,
        },
        PowerPlan {
            guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into(),
            name: "High performance".into(),
            active: false,
        },
        PowerPlan {
            guid: "a1841308-3541-4fab-bc81-f71556f20b4a".into(),
            name: "Power saver".into(),
            active: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_and_korean_plan_lists() {
        let en = "Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *\nPower Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)";
        let plans = parse_plan_list(en);
        assert_eq!(plans.len(), 2);
        assert!(plans[0].active);
        assert_eq!(plans[0].name, "Balanced");

        let ko = "전원 구성표 GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (균형 조정) *";
        let plans = parse_plan_list(ko);
        assert_eq!(plans[0].guid, "381b4222-f694-41f0-9685-ff5bb260df2e");
        assert_eq!(plans[0].name, "균형 조정");
    }

    #[test]
    fn parses_ac_dc_hex_indexes() {
        let text = "Current AC Power Setting Index: 0x00000064\nCurrent DC Power Setting Index: 0x00000063";
        assert_eq!(parse_ac_dc_indexes(text), Some((100, 99)));
    }
}
