use crate::process::{detect_competing_software, CompetingSoftware};
use crate::wmi_acpi::{WmiClient, WmiStatus};
use serde::Serialize;

pub const DIAGNOSTIC_GETTERS: &[&str] = &[
    "GetChargePolicy",
    "GetChargeStop",
    "GetBatteryHealth",
    "getFnKeyLockStatus",
    "GetTouchPad",
    "GetWinkeyBlocking",
    "GetKeyBoardBackLight",
    "GetPEGorSG",
    "GetPEG2orSG2",
    "GetDynamicBoostStatus",
    "GetAIBoostStatus",
    "GetAutoFanStatus",
    "GetFixedFanStatus",
    "GetStepFanStatus",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetterReading {
    pub method: String,
    pub value: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSnapshot {
    pub wmi: WmiStatus,
    pub getters: Vec<GetterReading>,
    pub competing: CompetingSoftware,
}

pub fn read_diagnostics(wmi: &WmiClient) -> DiagnosticsSnapshot {
    let getters = DIAGNOSTIC_GETTERS
        .iter()
        .map(|method| match wmi.get_u32(method) {
            Ok(value) => GetterReading {
                method: (*method).to_string(),
                value: Some(value),
                error: None,
            },
            Err(err) => GetterReading {
                method: (*method).to_string(),
                value: None,
                error: Some(err.to_string()),
            },
        })
        .collect();

    DiagnosticsSnapshot {
        wmi: wmi.status(),
        getters,
        competing: detect_competing_software(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_are_read_only_getters() {
        for method in DIAGNOSTIC_GETTERS {
            assert!(method.starts_with("Get") || method.starts_with("get"));
            assert!(!method.starts_with("Set"));
        }
        assert_eq!(DIAGNOSTIC_GETTERS.len(), 14);
    }
}
