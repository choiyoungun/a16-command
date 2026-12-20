use crate::error::{AppError, AppResult};
use crate::modes::{is_allowed_set_method, PerfMode};
use serde::Serialize;
#[cfg(windows)]
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WmiStatus {
    pub connected: bool,
    pub instance: Option<String>,
    pub mock: bool,
    pub message: String,
}

/// Thread-safe facade over Gigabyte ACPI WMI.
///
/// On Windows the COM/`WMIConnection` objects stay on a dedicated worker
/// thread. `wmi` 0.18 removed `COMLibrary` and marks `WMIConnection` as
/// `!Send` on purpose, so `AppState` only holds a `SyncSender`.
pub struct WmiClient {
    #[cfg(windows)]
    tx: Mutex<SyncSender<WmiRequest>>,
    #[cfg(not(windows))]
    mock: MockWmi,
}

#[cfg(windows)]
enum WmiRequest {
    Status {
        reply: mpsc::Sender<WmiStatus>,
    },
    Get {
        method: String,
        reply: mpsc::Sender<Result<u32, String>>,
    },
    Set {
        method: String,
        data: u8,
        reply: mpsc::Sender<Result<(), String>>,
    },
    Reconnect {
        reply: mpsc::Sender<WmiStatus>,
    },
}

#[cfg(windows)]
const WMI_CALL_TIMEOUT: Duration = Duration::from_secs(8);

impl WmiClient {
    pub fn connect() -> Self {
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::sync_channel::<WmiRequest>(32);
            std::thread::Builder::new()
                .name("a16-wmi-worker".into())
                .spawn(move || windows_impl::run_worker(rx))
                .expect("failed to spawn WMI worker thread");
            Self {
                tx: Mutex::new(tx),
            }
        }
        #[cfg(not(windows))]
        {
            Self { mock: MockWmi }
        }
    }

    pub fn reconnect(&self) {
        #[cfg(windows)]
        {
            let _ = self.call(|reply| WmiRequest::Reconnect { reply });
        }
    }

    pub fn status(&self) -> WmiStatus {
        #[cfg(windows)]
        {
            self.call(|reply| WmiRequest::Status { reply })
                .unwrap_or_else(|err| WmiStatus {
                    connected: false,
                    instance: None,
                    mock: false,
                    message: err,
                })
        }
        #[cfg(not(windows))]
        {
            self.mock.status()
        }
    }

    pub fn get_u32(&self, method: &str) -> AppResult<u32> {
        #[cfg(windows)]
        {
            self.call(|reply| WmiRequest::Get {
                method: method.to_string(),
                reply,
            })
            .map_err(AppError::Wmi)?
            .map_err(AppError::Wmi)
        }
        #[cfg(not(windows))]
        {
            Ok(self.mock.get(method))
        }
    }

    pub fn set_u8(&self, method: &str, data: u8) -> AppResult<()> {
        if !is_allowed_set_method(method) {
            return Err(AppError::msg(format!(
                "refusing WMI set method {method}: not on the A16 v1 allow-list"
            )));
        }
        #[cfg(windows)]
        {
            self.call(|reply| WmiRequest::Set {
                method: method.to_string(),
                data,
                reply,
            })
            .map_err(AppError::Wmi)?
            .map_err(AppError::Wmi)
        }
        #[cfg(not(windows))]
        {
            let _ = data;
            Ok(())
        }
    }

    pub fn apply_mode(&self, mode: PerfMode) -> AppResult<()> {
        for call in mode.sequence() {
            self.set_u8(call.method, call.data)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    fn call<T>(&self, build: impl FnOnce(mpsc::Sender<T>) -> WmiRequest) -> Result<T, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let request = build(reply_tx);
        self.tx
            .lock()
            .map_err(|_| "WMI worker mutex poisoned".to_string())?
            .try_send(request)
            .map_err(|err| match err {
                mpsc::TrySendError::Full(_) => "WMI worker is busy".to_string(),
                mpsc::TrySendError::Disconnected(_) => {
                    "WMI worker thread is not running".to_string()
                }
            })?;
        match reply_rx.recv_timeout(WMI_CALL_TIMEOUT) {
            Ok(value) => Ok(value),
            Err(RecvTimeoutError::Timeout) => Err("WMI worker timed out".into()),
            Err(RecvTimeoutError::Disconnected) => Err("WMI worker disconnected".into()),
        }
    }
}

#[cfg(not(windows))]
struct MockWmi;

#[cfg(not(windows))]
impl MockWmi {
    fn status(&self) -> WmiStatus {
        WmiStatus {
            connected: true,
            instance: Some("MOCK\\A16".into()),
            mock: true,
            message: "Linux mock WMI (no hardware I/O)".into(),
        }
    }

    fn get(&self, method: &str) -> u32 {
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
}

#[cfg(windows)]
mod windows_impl {
    use super::{WmiRequest, WmiStatus};
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::sync::mpsc::Receiver;
    use wmi::{Variant, WMIConnection};

    const GET_CLASS: &str = "GB_WMIACPI_Get";
    const SET_CLASS: &str = "GB_WMIACPI_Set";
    const PREFERRED_INSTANCE: &str = r"ACPI\PNP0C14\DCK_0";

    enum Session {
        Live(LiveWmi),
        Disconnected(String),
    }

    struct LiveWmi {
        // Held only on the worker thread. `WMIConnection` is !Send.
        con: WMIConnection,
        instance: String,
        get_path: String,
        set_path: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct InstanceRow {
        instance_name: String,
    }

    pub fn run_worker(rx: Receiver<WmiRequest>) {
        // wmi 0.18 no longer exports COMLibrary. Initialize COM on this
        // worker so every WMI call stays in one apartment.
        init_com_on_worker();
        let mut session = Session::connect();

        while let Ok(request) = rx.recv() {
            match request {
                WmiRequest::Status { reply } => {
                    let _ = reply.send(session.status());
                }
                WmiRequest::Get { method, reply } => {
                    let _ = reply.send(session.get_u32(&method));
                }
                WmiRequest::Set {
                    method,
                    data,
                    reply,
                } => {
                    let _ = reply.send(session.set_u8(&method, data));
                }
                WmiRequest::Reconnect { reply } => {
                    session = Session::connect();
                    let _ = reply.send(session.status());
                }
            }
        }
    }

    fn init_com_on_worker() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        // Ignore S_FALSE / RPC_E_CHANGED_MODE: WMIConnection will still
        // call CoIncrementMTAUsage if COM was not ready.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }

    impl Session {
        fn connect() -> Self {
            match LiveWmi::connect() {
                Ok(live) => Self::Live(live),
                Err(err) => Self::Disconnected(err),
            }
        }

        fn status(&self) -> WmiStatus {
            match self {
                Self::Live(live) => WmiStatus {
                    connected: true,
                    instance: Some(live.instance.clone()),
                    mock: false,
                    message: format!("root\\WMI {}", live.instance),
                },
                Self::Disconnected(err) => WmiStatus {
                    connected: false,
                    instance: None,
                    mock: false,
                    message: err.clone(),
                },
            }
        }

        fn get_u32(&self, method: &str) -> Result<u32, String> {
            match self {
                Self::Live(live) => live.get_u32(method),
                Self::Disconnected(err) => Err(err.clone()),
            }
        }

        fn set_u8(&self, method: &str, data: u8) -> Result<(), String> {
            match self {
                Self::Live(live) => live.set_u8(method, data),
                Self::Disconnected(err) => Err(err.clone()),
            }
        }
    }

    impl LiveWmi {
        fn connect() -> Result<Self, String> {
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

        fn get_u32(&self, method: &str) -> Result<u32, String> {
            invoke_data(&self.con, &self.get_path, method, None)
        }

        fn set_u8(&self, method: &str, data: u8) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn wmi_client_is_send_sync() {
        assert_send_sync::<WmiClient>();
    }

    #[test]
    fn mock_or_worker_status_does_not_panic() {
        let client = WmiClient::connect();
        let status = client.status();
        assert!(!status.message.is_empty());
        client.reconnect();
    }
}
