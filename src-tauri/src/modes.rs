use serde::{Deserialize, Serialize};

/// Official BIOS-validated WMI set methods used by the four A16 CVH modes.
/// Forbidden methods (`SetFanAdjustStatus`, `SetNvPowerConfig`) are absent on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WmiSetCall {
    pub method: &'static str,
    pub data: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PerfMode {
    Quiet,
    Normal,
    Gaming,
    Maximum,
}

impl PerfMode {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Normal => "normal",
            Self::Gaming => "gaming",
            Self::Maximum => "maximum",
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "quiet" => Some(Self::Quiet),
            "normal" => Some(Self::Normal),
            "gaming" => Some(Self::Gaming),
            "maximum" => Some(Self::Maximum),
            _ => None,
        }
    }

    /// Verified A16 CVH BIOS FB06 sequences. Gaming is the safe restore mode.
    pub fn sequence(self) -> &'static [WmiSetCall] {
        match self {
            Self::Quiet => &QUIET,
            Self::Normal => &NORMAL,
            Self::Gaming => &GAMING,
            Self::Maximum => &MAXIMUM,
        }
    }
}

const QUIET: [WmiSetCall; 5] = [
    WmiSetCall { method: "SetFanModeNotify", data: 0 },
    WmiSetCall { method: "SetFixedFanStatus", data: 0 },
    WmiSetCall { method: "SetStepFanStatus", data: 0 },
    WmiSetCall { method: "SetAutoFanStatus", data: 0 },
    WmiSetCall { method: "SetNvThermalTarget", data: 1 },
];

const NORMAL: [WmiSetCall; 5] = [
    WmiSetCall { method: "SetFanModeNotify", data: 1 },
    WmiSetCall { method: "SetFixedFanStatus", data: 0 },
    WmiSetCall { method: "SetStepFanStatus", data: 0 },
    WmiSetCall { method: "SetAutoFanStatus", data: 0 },
    WmiSetCall { method: "SetNvThermalTarget", data: 0 },
];

const GAMING: [WmiSetCall; 5] = [
    WmiSetCall { method: "SetFanModeNotify", data: 2 },
    WmiSetCall { method: "SetFixedFanStatus", data: 0 },
    WmiSetCall { method: "SetStepFanStatus", data: 0 },
    WmiSetCall { method: "SetAutoFanStatus", data: 1 },
    WmiSetCall { method: "SetNvThermalTarget", data: 0 },
];

const MAXIMUM: [WmiSetCall; 7] = [
    WmiSetCall { method: "SetFanModeNotify", data: 2 },
    WmiSetCall { method: "SetFixedFanStatus", data: 1 },
    WmiSetCall { method: "SetStepFanStatus", data: 1 },
    WmiSetCall { method: "SetAutoFanStatus", data: 0 },
    WmiSetCall { method: "SetNvThermalTarget", data: 0 },
    WmiSetCall { method: "SetFixedFanSpeed", data: 229 },
    WmiSetCall { method: "SetGPUFanDuty", data: 229 },
];

pub const SAFE_EXIT_MODE: PerfMode = PerfMode::Gaming;

pub const ALLOWED_SET_METHODS: &[&str] = &[
    "SetFanModeNotify",
    "SetFixedFanStatus",
    "SetStepFanStatus",
    "SetAutoFanStatus",
    "SetNvThermalTarget",
    "SetFixedFanSpeed",
    "SetGPUFanDuty",
    // Battery charge limit (charge.rs)
    "SetChargePolicy",
    "SetChargeStop",
];

pub const FORBIDDEN_SET_METHODS: &[&str] = &["SetFanAdjustStatus", "SetNvPowerConfig"];

pub fn is_allowed_set_method(method: &str) -> bool {
    ALLOWED_SET_METHODS.contains(&method) && !FORBIDDEN_SET_METHODS.contains(&method)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_never_include_forbidden_methods() {
        for mode in [PerfMode::Quiet, PerfMode::Normal, PerfMode::Gaming, PerfMode::Maximum] {
            for call in mode.sequence() {
                assert!(
                    is_allowed_set_method(call.method),
                    "{} used forbidden or unknown method {}",
                    mode.as_str(),
                    call.method
                );
                assert_ne!(call.method, "SetFanAdjustStatus");
                assert_ne!(call.method, "SetNvPowerConfig");
            }
        }
    }

    #[test]
    fn quiet_and_maximum_match_verified_spec() {
        assert_eq!(PerfMode::parse("quiet"), Some(PerfMode::Quiet));
        assert_eq!(PerfMode::Gaming.as_str(), "gaming");
        assert_eq!(PerfMode::Quiet.sequence()[0].data, 0);
        assert_eq!(PerfMode::Quiet.sequence()[4].method, "SetNvThermalTarget");
        assert_eq!(PerfMode::Quiet.sequence()[4].data, 1);
        let max = PerfMode::Maximum.sequence();
        assert_eq!(max[0], WmiSetCall { method: "SetFanModeNotify", data: 2 });
        assert_eq!(max[5], WmiSetCall { method: "SetFixedFanSpeed", data: 229 });
        assert_eq!(max[6], WmiSetCall { method: "SetGPUFanDuty", data: 229 });
        assert_eq!(SAFE_EXIT_MODE, PerfMode::Gaming);
    }
}
