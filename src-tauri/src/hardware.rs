use serde::Serialize;
#[cfg(windows)]
use std::sync::mpsc::{self, SyncSender};
#[cfg(windows)]
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub form_factor: String,
    pub gigabyte_laptop: bool,
    pub desktop_mode: bool,
    pub has_battery: bool,
    pub board_manufacturer: Option<String>,
    pub board_product: Option<String>,
    pub board_version: Option<String>,
    pub bios_version: Option<String>,
    pub bios_date: Option<String>,
    pub cpu_name: Option<String>,
    pub cpu_cores: Option<u32>,
    pub cpu_threads: Option<u32>,
    pub ram_gb: Option<f32>,
    pub ram_speed_mhz: Option<u32>,
    pub mock: bool,
}

/// Real ROOT\CIMV2 WMI classes. WMIConnection::query::<T>() derives the
/// class name from the Rust struct name, so querying structs named BaseBoard,
/// Bios, ... fails with WBEM_E_INVALID_CLASS. Always use these with raw_query.
pub const Q_BASEBOARD: &str = "SELECT Manufacturer, Product, Version FROM Win32_BaseBoard";
pub const Q_BIOS: &str = "SELECT SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS";
pub const Q_CPU: &str = "SELECT Name, NumberOfCores, NumberOfLogicalProcessors FROM Win32_Processor";
pub const Q_MEMORY: &str = "SELECT Capacity, Speed FROM Win32_PhysicalMemory";
pub const Q_BATTERY: &str = "SELECT DeviceID FROM Win32_Battery";

/// WMI uint64 values (e.g. Win32_PhysicalMemory.Capacity) may arrive as a
/// number or as a decimal string. Accept both (plus floats) so ram_gb
/// always populates.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn deserialize_wmi_u64_opt<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumOrStr {
        U(u64),
        I(i64),
        F(f64),
        S(String),
    }
    let v = Option::<NumOrStr>::deserialize(deserializer)?;
    Ok(match v {
        None => None,
        Some(NumOrStr::U(n)) => Some(n),
        Some(NumOrStr::I(n)) => u64::try_from(n).ok(),
        Some(NumOrStr::F(f)) => {
            if f.is_finite() && f >= 0.0 {
                Some(f as u64)
            } else {
                None
            }
        }
        Some(NumOrStr::S(s)) => {
            let t = s.trim();
            t.parse::<u64>().ok().or_else(|| {
                t.parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f as u64)
            })
        }
    })
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn deserialize_wmi_u32_opt<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(deserialize_wmi_u64_opt(deserializer)?.and_then(|n| u32::try_from(n).ok()))
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn ram_gb_from_bytes(bytes: u64) -> Option<f32> {
    if bytes > 0 {
        Some((bytes as f32) / 1024.0 / 1024.0 / 1024.0)
    } else {
        None
    }
}

pub struct CimClient {
    #[cfg(windows)]
    tx: Mutex<SyncSender<CimRequest>>,
}

#[cfg(windows)]
enum CimRequest {
    Hardware {
        gigabyte_wmi: bool,
        reply: mpsc::Sender<HardwareSnapshot>,
    },
    Drivers {
        reply: mpsc::Sender<Vec<SignedDriver>>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedDriver {
    pub name: String,
    pub version: Option<String>,
    pub date: Option<String>,
    pub class: String,
    pub manufacturer: Option<String>,
    pub category: String,
}

impl CimClient {
    pub fn connect() -> Self {
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::sync_channel::<CimRequest>(8);
            std::thread::Builder::new()
                .name("a16-cim-worker".into())
                .spawn(move || windows_impl::run_worker(rx))
                .expect("failed to spawn CIM worker");
            Self {
                tx: Mutex::new(tx),
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    pub fn hardware(&self, gigabyte_wmi: bool) -> HardwareSnapshot {
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::channel();
            if self
                .tx
                .lock()
                .ok()
                .and_then(|s| s.try_send(CimRequest::Hardware { gigabyte_wmi, reply: tx }).ok())
                .is_some()
            {
                if let Ok(snapshot) = rx.recv_timeout(std::time::Duration::from_secs(8)) {
                    return snapshot;
                }
            }
            mock_hardware(gigabyte_wmi)
        }
        #[cfg(not(windows))]
        {
            mock_hardware(gigabyte_wmi)
        }
    }

    pub fn signed_drivers(&self) -> Vec<SignedDriver> {
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::channel();
            if self
                .tx
                .lock()
                .ok()
                .and_then(|s| s.try_send(CimRequest::Drivers { reply: tx }).ok())
                .is_some()
            {
                if let Ok(rows) = rx.recv_timeout(std::time::Duration::from_secs(12)) {
                    return rows;
                }
            }
            mock_drivers()
        }
        #[cfg(not(windows))]
        {
            mock_drivers()
        }
    }
}

fn mock_hardware(gigabyte_wmi: bool) -> HardwareSnapshot {
    HardwareSnapshot {
        form_factor: if gigabyte_wmi { "laptop".into() } else { "desktop".into() },
        gigabyte_laptop: gigabyte_wmi,
        desktop_mode: !gigabyte_wmi,
        has_battery: gigabyte_wmi,
        board_manufacturer: Some("GIGABYTE".into()),
        board_product: Some(if gigabyte_wmi {
            "GIGABYTE GAMING A16 CVH".into()
        } else {
            "X870E AORUS MASTER".into()
        }),
        board_version: Some("x.x".into()),
        bios_version: Some(if gigabyte_wmi { "FB06".into() } else { "F10".into() }),
        bios_date: Some("2026-01-15".into()),
        cpu_name: Some(if gigabyte_wmi {
            "Intel Core i7-13620H".into()
        } else {
            "AMD Ryzen 9 9950X".into()
        }),
        cpu_cores: Some(if gigabyte_wmi { 10 } else { 16 }),
        cpu_threads: Some(if gigabyte_wmi { 16 } else { 32 }),
        ram_gb: Some(if gigabyte_wmi { 16.0 } else { 64.0 }),
        ram_speed_mhz: Some(if gigabyte_wmi { 5200 } else { 6000 }),
        mock: true,
    }
}

fn mock_drivers() -> Vec<SignedDriver> {
    vec![
        SignedDriver {
            name: "NVIDIA GeForce RTX 5060 Laptop GPU".into(),
            version: Some("572.16".into()),
            date: Some("2026-01-20".into()),
            class: "DISPLAY".into(),
            manufacturer: Some("NVIDIA".into()),
            category: "gpu".into(),
        },
        SignedDriver {
            name: "Intel Chipset Device".into(),
            version: Some("10.1.0".into()),
            date: Some("2025-11-02".into()),
            class: "SYSTEM".into(),
            manufacturer: Some("Intel".into()),
            category: "chipset".into(),
        },
        SignedDriver {
            name: "Intel Wi-Fi".into(),
            version: Some("23.40.0".into()),
            date: Some("2025-10-11".into()),
            class: "NET".into(),
            manufacturer: Some("Intel".into()),
            category: "network".into(),
        },
        SignedDriver {
            name: "Realtek Audio".into(),
            version: Some("6.0.9600".into()),
            date: Some("2025-09-01".into()),
            class: "MEDIA".into(),
            manufacturer: Some("Realtek".into()),
            category: "audio".into(),
        },
    ]
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn categorize(class: &str, name: &str) -> String {
    let class = class.to_ascii_uppercase();
    let name_l = name.to_ascii_lowercase();
    if class.contains("DISPLAY") || name_l.contains("nvidia") || name_l.contains("geforce") {
        "gpu".into()
    } else if class.contains("NET") || name_l.contains("wi-fi") || name_l.contains("ethernet") {
        "network".into()
    } else if class.contains("MEDIA") || class.contains("AUDIO") || name_l.contains("audio") {
        "audio".into()
    } else if class.contains("SYSTEM") || name_l.contains("chipset") || name_l.contains("motherboard")
    {
        "chipset".into()
    } else {
        "other".into()
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::{categorize, mock_hardware, HardwareSnapshot, SignedDriver};
    use serde::Deserialize;
    use std::sync::mpsc::Receiver;
    use wmi::WMIConnection;

    pub fn run_worker(rx: Receiver<super::CimRequest>) {
        let _ = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
        };
        let con = WMIConnection::with_namespace_path("ROOT\\CIMV2").ok();
        while let Ok(req) = rx.recv() {
            match req {
                super::CimRequest::Hardware { gigabyte_wmi, reply } => {
                    let snapshot = con
                        .as_ref()
                        .and_then(|c| read_hardware(c, gigabyte_wmi).ok())
                        .unwrap_or_else(|| mock_hardware(gigabyte_wmi));
                    let _ = reply.send(snapshot);
                }
                super::CimRequest::Drivers { reply } => {
                    let rows = con
                        .as_ref()
                        .and_then(|c| read_drivers(c).ok())
                        .unwrap_or_default();
                    let _ = reply.send(rows);
                }
            }
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct BaseBoard {
        manufacturer: Option<String>,
        product: Option<String>,
        version: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Bios {
        #[serde(rename = "SMBIOSBIOSVersion")]
        smbiosbios_version: Option<String>,
        release_date: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Cpu {
        name: Option<String>,
        #[serde(default, deserialize_with = "super::deserialize_wmi_u32_opt")]
        number_of_cores: Option<u32>,
        #[serde(default, deserialize_with = "super::deserialize_wmi_u32_opt")]
        number_of_logical_processors: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Memory {
        #[serde(default, deserialize_with = "super::deserialize_wmi_u64_opt")]
        capacity: Option<u64>,
        #[serde(default, deserialize_with = "super::deserialize_wmi_u32_opt")]
        speed: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Battery {
        // PascalCase would map device_id to DeviceId; WMI uses DeviceID.
        #[serde(rename = "DeviceID")]
        #[allow(dead_code)]
        device_id: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct PnpDriver {
        device_name: Option<String>,
        driver_version: Option<String>,
        driver_date: Option<String>,
        device_class: Option<String>,
        manufacturer: Option<String>,
    }

    fn read_hardware(con: &WMIConnection, gigabyte_wmi: bool) -> Result<HardwareSnapshot, String> {
        let boards: Vec<BaseBoard> = con.raw_query(super::Q_BASEBOARD).unwrap_or_default();
        let bios: Vec<Bios> = con.raw_query(super::Q_BIOS).unwrap_or_default();
        let cpus: Vec<Cpu> = con.raw_query(super::Q_CPU).unwrap_or_default();
        let mem: Vec<Memory> = con.raw_query(super::Q_MEMORY).unwrap_or_default();
        let batteries: Vec<Battery> = con.raw_query(super::Q_BATTERY).unwrap_or_default();
        let board = boards.first();
        let bios = bios.first();
        let cpu = cpus.first();
        let ram_bytes: u64 = mem.iter().filter_map(|m| m.capacity).sum();
        let ram_speed = mem.iter().filter_map(|m| m.speed).max();
        let has_battery = !batteries.is_empty();
        let manufacturer = board.and_then(|b| b.manufacturer.clone());
        let product = board.and_then(|b| b.product.clone());
        let gigabyte = manufacturer
            .as_deref()
            .map(|m| m.to_ascii_uppercase().contains("GIGABYTE"))
            .unwrap_or(false);
        let laptop = gigabyte_wmi || (gigabyte && has_battery);
        Ok(HardwareSnapshot {
            form_factor: if has_battery { "laptop".into() } else { "desktop".into() },
            gigabyte_laptop: laptop && gigabyte_wmi,
            desktop_mode: !gigabyte_wmi,
            has_battery,
            board_manufacturer: manufacturer,
            board_product: product,
            board_version: board.and_then(|b| b.version.clone()),
            bios_version: bios.and_then(|b| b.smbiosbios_version.clone()),
            bios_date: bios.and_then(|b| b.release_date.clone()).map(short_wmi_date),
            cpu_name: cpu.and_then(|c| c.name.clone()).map(|s| s.trim().to_string()),
            cpu_cores: cpu.and_then(|c| c.number_of_cores),
            cpu_threads: cpu.and_then(|c| c.number_of_logical_processors),
            ram_gb: super::ram_gb_from_bytes(ram_bytes),
            ram_speed_mhz: ram_speed,
            mock: false,
        })
    }

    fn read_drivers(con: &WMIConnection) -> Result<Vec<SignedDriver>, String> {
        let rows: Vec<PnpDriver> = con
            .raw_query(
                "SELECT DeviceName, DriverVersion, DriverDate, DeviceClass, Manufacturer FROM Win32_PnPSignedDriver",
            )
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let name = row.device_name.unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let class = row.device_class.unwrap_or_default();
            let category = categorize(&class, &name);
            if category == "other" {
                continue;
            }
            out.push(SignedDriver {
                name,
                version: row.driver_version,
                date: row.driver_date.map(short_wmi_date),
                class,
                manufacturer: row.manufacturer,
                category,
            });
        }
        out.sort_by(|a, b| a.category.cmp(&b.category).then(a.name.cmp(&b.name)));
        out.dedup_by(|a, b| a.name == b.name && a.version == b.version);
        Ok(out)
    }

    fn short_wmi_date(value: String) -> String {
        if value.len() >= 8 && value.chars().take(8).all(|c| c.is_ascii_digit()) {
            format!("{}-{}-{}", &value[0..4], &value[4..6], &value[6..8])
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categorizes_common_device_classes() {
        assert_eq!(categorize("DISPLAY", "NVIDIA GeForce"), "gpu");
        assert_eq!(categorize("NET", "Intel Wi-Fi"), "network");
        assert_eq!(categorize("MEDIA", "Realtek Audio"), "audio");
        assert_eq!(categorize("SYSTEM", "Chipset"), "chipset");
    }

    #[test]
    fn hardware_queries_target_real_cimv2_classes() {
        assert!(Q_BASEBOARD.ends_with("FROM Win32_BaseBoard"));
        assert!(Q_BIOS.ends_with("FROM Win32_BIOS"));
        assert!(Q_CPU.ends_with("FROM Win32_Processor"));
        assert!(Q_MEMORY.ends_with("FROM Win32_PhysicalMemory"));
        assert!(Q_BATTERY.ends_with("FROM Win32_Battery"));
        for q in [Q_BASEBOARD, Q_BIOS, Q_CPU, Q_MEMORY, Q_BATTERY] {
            assert!(q.starts_with("SELECT "));
        }
        assert!(Q_BATTERY.contains("DeviceID"));
    }

    #[derive(serde::Deserialize)]
    struct CapRow {
        #[serde(rename = "Capacity", default, deserialize_with = "deserialize_wmi_u64_opt")]
        capacity: Option<u64>,
    }

    #[derive(serde::Deserialize)]
    struct SpeedRow {
        #[serde(rename = "Speed", default, deserialize_with = "deserialize_wmi_u32_opt")]
        speed: Option<u32>,
    }

    #[derive(serde::Deserialize)]
    struct BattRow {
        #[serde(rename = "DeviceID")]
        device_id: Option<String>,
    }

    #[test]
    fn capacity_accepts_integer_and_string() {
        let n: CapRow = serde_json::from_str(r#"{"Capacity":17179869184}"#).unwrap();
        assert_eq!(n.capacity, Some(17_179_869_184));
        let s: CapRow = serde_json::from_str(r#"{"Capacity":"17179869184"}"#).unwrap();
        assert_eq!(s.capacity, Some(17_179_869_184));
        let f: CapRow = serde_json::from_str(r#"{"Capacity":8589934592.0}"#).unwrap();
        assert_eq!(f.capacity, Some(8_589_934_592));
        let z: CapRow = serde_json::from_str(r#"{"Capacity":null}"#).unwrap();
        assert_eq!(z.capacity, None);
        let m: CapRow = serde_json::from_str(r#"{}"#).unwrap();
        assert_eq!(m.capacity, None);
    }

    #[test]
    fn ram_total_reports_16_gb() {
        // Two 8 GB sticks, one reported as string and one as integer.
        let a: CapRow = serde_json::from_str(r#"{"Capacity":"8589934592"}"#).unwrap();
        let b: CapRow = serde_json::from_str(r#"{"Capacity":8589934592}"#).unwrap();
        let total = a.capacity.unwrap() + b.capacity.unwrap();
        assert_eq!(ram_gb_from_bytes(total), Some(16.0));
        assert_eq!(ram_gb_from_bytes(0), None);
    }

    #[test]
    fn speed_accepts_integer_and_string() {
        let n: SpeedRow = serde_json::from_str(r#"{"Speed":5200}"#).unwrap();
        assert_eq!(n.speed, Some(5200));
        let s: SpeedRow = serde_json::from_str(r#"{"Speed":"5200"}"#).unwrap();
        assert_eq!(s.speed, Some(5200));
    }

    #[test]
    fn battery_device_id_uses_wmi_capitalization() {
        let b: BattRow = serde_json::from_str(r#"{"DeviceID":"SMP DELL"}"#).unwrap();
        assert_eq!(b.device_id.as_deref(), Some("SMP DELL"));
    }
}
