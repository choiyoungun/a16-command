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

/// Minimal read-only view of the Gigabyte WMI facade used by diagnostics.
/// Allows unit tests to simulate disconnected, slow or failing WMI.
pub trait DiagSource {
    fn status(&self) -> WmiStatus;
    fn read(&self, method: &str) -> Result<u32, String>;
}

impl DiagSource for WmiClient {
    fn status(&self) -> WmiStatus {
        WmiClient::status(self)
    }

    fn read(&self, method: &str) -> Result<u32, String> {
        self.get_u32(method).map_err(|err| err.to_string())
    }
}

/// Errors that mean the WMI worker itself is unavailable or stuck. After one
/// of these, the remaining getters are skipped instead of each waiting for
/// another full worker timeout (8 s each, up to ~2 minutes in total).
pub fn is_worker_failure(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("timed out")
        || lower.contains("worker thread is not running")
        || lower.contains("worker disconnected")
        || lower.contains("worker mutex poisoned")
        || lower.contains("worker is busy")
}

fn skipped(method: &str, reason: &str) -> GetterReading {
    GetterReading {
        method: method.to_string(),
        value: None,
        error: Some(format!("skipped: {reason}")),
    }
}

pub fn collect_getters(source: &dyn DiagSource, status: &WmiStatus) -> Vec<GetterReading> {
    // WMI unavailable (not connected / access denied / class missing):
    // do not fire 14 failing GB_WMIACPI_Get calls in a row.
    if !status.connected {
        let reason = if status.message.is_empty() {
            "Gigabyte WMI unavailable".to_string()
        } else {
            status.message.clone()
        };
        return DIAGNOSTIC_GETTERS
            .iter()
            .map(|method| skipped(method, &reason))
            .collect();
    }

    let mut rows = Vec::with_capacity(DIAGNOSTIC_GETTERS.len());
    let mut abort: Option<String> = None;
    for method in DIAGNOSTIC_GETTERS {
        if let Some(reason) = &abort {
            rows.push(skipped(method, reason));
            continue;
        }
        match source.read(method) {
            Ok(value) => rows.push(GetterReading {
                method: (*method).to_string(),
                value: Some(value),
                error: None,
            }),
            Err(err) => {
                if is_worker_failure(&err) {
                    abort = Some(err.clone());
                }
                rows.push(GetterReading {
                    method: (*method).to_string(),
                    value: None,
                    error: Some(err),
                });
            }
        }
    }
    rows
}

pub fn read_diagnostics(wmi: &WmiClient) -> DiagnosticsSnapshot {
    // Status first: it is a cheap worker round-trip and tells us whether the
    // Gigabyte ACPI WMI instance is reachable at all.
    let status = wmi.status();
    let getters = collect_getters(wmi, &status);
    DiagnosticsSnapshot {
        wmi: status,
        getters,
        competing: detect_competing_software(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake {
        connected: bool,
        fail_with: Option<String>,
        reads: AtomicUsize,
    }

    impl DiagSource for Fake {
        fn status(&self) -> WmiStatus {
            WmiStatus {
                connected: self.connected,
                instance: self.connected.then(|| "ACPI\\PNP0C14\\DCK_0".to_string()),
                mock: false,
                definition_missing: false,
                message: if self.connected {
                    "root\\WMI ACPI\\PNP0C14\\DCK_0".into()
                } else {
                    "query GB_WMIACPI_Get failed: access denied".into()
                },
            }
        }

        fn read(&self, _method: &str) -> Result<u32, String> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            match &self.fail_with {
                Some(err) => Err(err.clone()),
                None => Ok(1),
            }
        }
    }

    #[test]
    fn diagnostics_are_read_only_getters() {
        for method in DIAGNOSTIC_GETTERS {
            assert!(method.starts_with("Get") || method.starts_with("get"));
            assert!(!method.starts_with("Set"));
        }
        assert_eq!(DIAGNOSTIC_GETTERS.len(), 14);
    }

    #[test]
    fn disconnected_wmi_short_circuits_all_getters() {
        let fake = Fake {
            connected: false,
            fail_with: None,
            reads: AtomicUsize::new(0),
        };
        let rows = collect_getters(&fake, &fake.status());
        assert_eq!(fake.reads.load(Ordering::SeqCst), 0);
        assert_eq!(rows.len(), DIAGNOSTIC_GETTERS.len());
        assert!(rows.iter().all(|r| r.value.is_none()
            && r.error.as_deref().is_some_and(|e| e.contains("access denied"))));
    }

    #[test]
    fn stuck_worker_stops_after_first_timeout() {
        let fake = Fake {
            connected: true,
            fail_with: Some("WMI worker timed out".into()),
            reads: AtomicUsize::new(0),
        };
        let rows = collect_getters(&fake, &fake.status());
        assert_eq!(fake.reads.load(Ordering::SeqCst), 1);
        assert_eq!(rows.len(), DIAGNOSTIC_GETTERS.len());
        assert!(rows[1..]
            .iter()
            .all(|r| r.error.as_deref().is_some_and(|e| e.starts_with("skipped:"))));
    }

    #[test]
    fn per_method_errors_do_not_abort_remaining_getters() {
        let fake = Fake {
            connected: true,
            fail_with: Some("method GetChargePolicy: not found".into()),
            reads: AtomicUsize::new(0),
        };
        let rows = collect_getters(&fake, &fake.status());
        assert_eq!(fake.reads.load(Ordering::SeqCst), DIAGNOSTIC_GETTERS.len());
        assert_eq!(rows.len(), DIAGNOSTIC_GETTERS.len());
    }

    #[test]
    fn connected_wmi_reads_every_getter() {
        let fake = Fake {
            connected: true,
            fail_with: None,
            reads: AtomicUsize::new(0),
        };
        let rows = collect_getters(&fake, &fake.status());
        assert_eq!(fake.reads.load(Ordering::SeqCst), DIAGNOSTIC_GETTERS.len());
        assert!(rows.iter().all(|r| r.value == Some(1)));
    }

    #[test]
    fn real_client_diagnostics_returns_without_panic() {
        let client = WmiClient::connect();
        let started = std::time::Instant::now();
        let snap = read_diagnostics(&client);
        assert_eq!(snap.getters.len(), DIAGNOSTIC_GETTERS.len());
        assert!(started.elapsed() < std::time::Duration::from_secs(60));
    }
}
