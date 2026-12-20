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
        number_of_cores: Option<u32>,
        number_of_logical_processors: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Memory {
        capacity: Option<u64>,
        speed: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Battery {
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
        let boards: Vec<BaseBoard> = con.query().unwrap_or_default();
        let bios: Vec<Bios> = con.query().unwrap_or_default();
        let cpus: Vec<Cpu> = con.query().unwrap_or_default();
        let mem: Vec<Memory> = con.query().unwrap_or_default();
        let batteries: Vec<Battery> = con.query().unwrap_or_default();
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
            ram_gb: if ram_bytes > 0 {
                Some((ram_bytes as f32) / 1024.0 / 1024.0 / 1024.0)
            } else {
                None
            },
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
}
