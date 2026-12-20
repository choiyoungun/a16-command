use crate::error::{AppError, AppResult};
use crate::modes::{is_allowed_set_method, PerfMode};
use serde::Serialize;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WmiStatus {
    pub connected: bool,
    pub instance: Option<String>,
    pub mock: bool,
    pub message: String,
}

pub struct WmiClient {
    inner: Mutex<WmiInner>,
}

enum WmiInner {
    #[cfg(windows)]
    Live(windows_impl::LiveWmi),
    #[cfg(not(windows))]
    Mock,
    #[cfg(windows)]
    Disconnected(String),
}

impl WmiClient {
    pub fn connect() -> Self {
        Self {
            inner: Mutex::new(connect_inner()),
        }
    }

    pub fn reconnect(&self) {
        *self.inner.lock().expect("wmi mutex") = connect_inner();
    }

    pub fn status(&self) -> WmiStatus {
        match &*self.inner.lock().expect("wmi mutex") {
            #[cfg(windows)]
            WmiInner::Live(live) => WmiStatus {
                connected: true,
                instance: Some(live.instance.clone()),
                mock: false,
                message: format!("root\\WMI {}", live.instance),
            },
            #[cfg(not(windows))]
            WmiInner::Mock => WmiStatus {
                connected: true,
                instance: Some("MOCK\\A16".into()),
                mock: true,
                message: "Linux mock WMI (no hardware I/O)".into(),
            },
            #[cfg(windows)]
            WmiInner::Disconnected(err) => WmiStatus {
                connected: false,
                instance: None,
                mock: false,
                message: err.clone(),
            },
        }
    }

    pub fn get_u32(&self, method: &str) -> AppResult<u32> {
        let mut guard = self.inner.lock().expect("wmi mutex");
        match &mut *guard {
            #[cfg(windows)]
            WmiInner::Live(live) => live.get_u32(method).map_err(|e| {
                // Cached handles go stale after sleep; caller may reconnect.
                AppError::Wmi(e)
            }),
            #[cfg(not(windows))]
            WmiInner::Mock => Ok(mock_get(method)),
            #[cfg(windows)]
            WmiInner::Disconnected(err) => Err(AppError::Wmi(err.clone())),
        }
    }

    pub fn set_u8(&self, method: &str, data: u8) -> AppResult<()> {
        if !is_allowed_set_method(method) {
            return Err(AppError::msg(format!(
                "refusing WMI set method {method}: not on the A16 v1 allow-list"
            )));
        }
        let mut guard = self.inner.lock().expect("wmi mutex");
        match &mut *guard {
            #[cfg(windows)]
            WmiInner::Live(live) => live.set_u8(method, data).map_err(AppError::Wmi),
            #[cfg(not(windows))]
            WmiInner::Mock => {
                let _ = data;
                Ok(())
            }
            #[cfg(windows)]
            WmiInner::Disconnected(err) => Err(AppError::Wmi(err.clone())),
        }
    }

    pub fn apply_mode(&self, mode: PerfMode) -> AppResult<()> {
        for call in mode.sequence() {
            self.set_u8(call.method, call.data)?;
        }
        Ok(())
    }
}

fn connect_inner() -> WmiInner {
    #[cfg(windows)]
    {
        match windows_impl::LiveWmi::connect() {
            Ok(live) => WmiInner::Live(live),
            Err(err) => WmiInner::Disconnected(err),
        }
    }
    #[cfg(not(windows))]
    {
        WmiInner::Mock
    }
}

#[cfg(not(windows))]
fn mock_get(method: &str) -> u32 {
    match method {
        "getCpuTemp" => 62,
        "getGpuTemp1" => 58,
        "getRpm1" => 2800,
        "getRpm2" => 2650,
        "GetChargePolicy" => 0,
        "GetChargeStop" => 100,
        "GetBatteryHealth" => 1,
        "getFnKeyLockStatus" => 0,
        "GetTouchPad" => 1,
        "GetWinkeyBlocking" => 0,
        "GetKeyBoardBackLight" => 3,
        "GetPEGorSG" => 1,
        "GetPEG2orSG2" => 1,
        "GetDynamicBoostStatus" => 1,
        "GetAIBoostStatus" => 0,
        "GetAutoFanStatus" => 1,
        "GetFixedFanStatus" => 0,
        "GetStepFanStatus" => 0,
        _ => 0,
    }
}

#[cfg(windows)]
mod windows_impl {
    use serde::Deserialize;
    use std::collections::HashMap;
    use wmi::{Variant, WMIConnection};

    const GET_CLASS: &str = "GB_WMIACPI_Get";
    const SET_CLASS: &str = "GB_WMIACPI_Set";
    const PREFERRED_INSTANCE: &str = r"ACPI\PNP0C14\DCK_0";

    pub struct LiveWmi {
        con: WMIConnection,
        pub instance: String,
        get_path: String,
        set_path: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct InstanceRow {
        instance_name: String,
    }

    impl LiveWmi {
        pub fn connect() -> Result<Self, String> {
            let con = WMIConnection::with_namespace_path("ROOT\\WMI")
                .map_err(|e| format!("failed to open ROOT\\WMI: {e}"))?;
            let instance = find_instance(&con, GET_CLASS)?;
            let escaped = instance.replace('\\', "\\\\");
            Ok(Self {
                get_path: format!(r#"{GET_CLASS}.InstanceName="{escaped}""#),
                set_path: format!(r#"{SET_CLASS}.InstanceName="{escaped}""#),
                instance,
                con,
            })
        }

        pub fn get_u32(&self, method: &str) -> Result<u32, String> {
            invoke_data(&self.con, &self.get_path, method, None)
        }

        pub fn set_u8(&self, method: &str, data: u8) -> Result<(), String> {
            invoke_data(&self.con, &self.set_path, method, Some(data)).map(|_| ())
        }
    }

    fn find_instance(con: &WMIConnection, class: &str) -> Result<String, String> {
        let rows: Vec<InstanceRow> = con
            .raw_query(format!("SELECT InstanceName FROM {class}"))
            .map_err(|e| format!("query {class} failed: {e}"))?;
        if rows.is_empty() {
            return Err(format!("{class} has no instances"));
        }
        if let Some(row) = rows
            .iter()
            .find(|r| r.instance_name.eq_ignore_ascii_case(PREFERRED_INSTANCE))
        {
            return Ok(row.instance_name.clone());
        }
        Ok(rows[0].instance_name.clone())
    }

    fn invoke_data(
        con: &WMIConnection,
        object_path: &str,
        method: &str,
        data: Option<u8>,
    ) -> Result<u32, String> {
        let class_name = object_path.split('.').next().unwrap_or(object_path);
        let class = con
            .get_object(class_name)
            .map_err(|e| format!("get class {class_name}: {e}"))?;
        // Get methods typically have no input signature (`get_method` returns None).
        let in_params = match class
            .get_method(method)
            .map_err(|e| format!("method {method}: {e}"))?
        {
            Some(method_def) => {
                let params = method_def
                    .spawn_instance()
                    .map_err(|e| format!("spawn {method} params: {e}"))?;
                if let Some(value) = data {
                    put_data(&params, value)?;
                }
                Some(params)
            }
            None => {
                if data.is_some() {
                    return Err(format!("method {method} has no input parameters"));
                }
                None
            }
        };
        let out = con
            .exec_method(object_path, method, in_params.as_ref())
            .map_err(|e| format!("exec {method}: {e}"))?;
        match out {
            Some(obj) => read_data(&obj),
            None => Ok(0),
        }
    }

    fn put_data(params: &wmi::IWbemClassWrapper, value: u8) -> Result<(), String> {
        // Gigabyte MOF uses `Data` on most methods; a few older methods use a typed alias.
        if params.put_property("Data", value).is_ok() {
            return Ok(());
        }
        for alias in [
            "FixedFanStatusData",
            "FixedFanSpeedData",
            "GPUFanDutyData",
            "SetStepFanStatusData",
            "AutoFanData",
        ] {
            if params.put_property(alias, value).is_ok() {
                return Ok(());
            }
        }
        Err("could not set WMI input parameter Data".into())
    }

    fn read_data(obj: &wmi::IWbemClassWrapper) -> Result<u32, String> {
        if let Ok(v) = obj.get_property("Data") {
            if let Some(n) = variant_to_u32(&v) {
                return Ok(n);
            }
        }
        let props: HashMap<String, Variant> = obj
            .list_properties()
            .ok()
            .map(|names| {
                names
                    .into_iter()
                    .filter_map(|name| obj.get_property(&name).ok().map(|v| (name, v)))
                    .collect()
            })
            .unwrap_or_default();
        for key in ["Data", "DataOut", "ReturnValue"] {
            if let Some(v) = props.get(key) {
                if let Some(n) = variant_to_u32(v) {
                    return Ok(n);
                }
            }
        }
        Err("WMI method returned no numeric Data".into())
    }

    fn variant_to_u32(value: &Variant) -> Option<u32> {
        match value {
            Variant::UI1(v) => Some(u32::from(*v)),
            Variant::UI2(v) => Some(u32::from(*v)),
            Variant::UI4(v) => Some(*v),
            Variant::UI8(v) => Some(*v as u32),
            Variant::I1(v) => Some(*v as u32),
            Variant::I2(v) => Some(*v as u32),
            Variant::I4(v) => Some(*v as u32),
            Variant::I8(v) => Some(*v as u32),
            _ => None,
        }
    }
}
