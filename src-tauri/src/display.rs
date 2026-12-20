use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub current_hz: u32,
    pub supported_hz: Vec<u32>,
    pub width: u32,
    pub height: u32,
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn get_display_refresh_rates() -> DisplayInfo {
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    };
    unsafe {
        let mut cur: DEVMODEW = std::mem::zeroed();
        cur.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut cur) == 0 {
            return DisplayInfo {
                current_hz: 0,
                supported_hz: vec![],
                width: 0,
                height: 0,
            };
        }
        let mut rates = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(std::ptr::null(), idx, &mut dm) == 0 {
                break;
            }
            if dm.dmPelsWidth == cur.dmPelsWidth
                && dm.dmPelsHeight == cur.dmPelsHeight
                && dm.dmBitsPerPel == cur.dmBitsPerPel
                && dm.dmDisplayFrequency > 1
                && !rates.contains(&dm.dmDisplayFrequency)
            {
                rates.push(dm.dmDisplayFrequency);
            }
            idx += 1;
        }
        rates.sort();
        DisplayInfo {
            current_hz: cur.dmDisplayFrequency,
            supported_hz: rates,
            width: cur.dmPelsWidth,
            height: cur.dmPelsHeight,
        }
    }
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn set_display_refresh_rate(hz: u32) -> Result<u32, String> {
    if hz <= 1 || !get_display_refresh_rates().supported_hz.contains(&hz) {
        return Err("Unsupported frequency".into());
    }
    use windows_sys::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_UPDATEREGISTRY, DEVMODEW,
        DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS,
    };
    unsafe {
        let mut cur: DEVMODEW = std::mem::zeroed();
        cur.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut cur) == 0 {
            return Err("EnumDisplaySettingsW failed".into());
        }
        cur.dmDisplayFrequency = hz;
        cur.dmFields = DM_DISPLAYFREQUENCY;
        let rc = ChangeDisplaySettingsExW(
            std::ptr::null(),
            &cur,
            std::ptr::null_mut(),
            CDS_UPDATEREGISTRY,
            std::ptr::null(),
        );
        if rc == DISP_CHANGE_SUCCESSFUL {
            Ok(hz)
        } else {
            Err(format!("ChangeDisplaySettingsExW failed with code {}", rc))
        }
    }
}

#[cfg(not(windows))]
#[tauri::command]
pub fn get_display_refresh_rates() -> DisplayInfo {
    DisplayInfo {
        current_hz: 0,
        supported_hz: vec![],
        width: 0,
        height: 0,
    }
}

#[cfg(not(windows))]
#[tauri::command]
pub fn set_display_refresh_rate(hz: u32) -> Result<u32, String> {
    let _ = hz;
    Err("Unsupported platform".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_default_driver_rate() {
        assert!(super::set_display_refresh_rate(0).is_err());
    }
}
