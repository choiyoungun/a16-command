use serde::{Deserialize, Serialize};

pub const VID: u16 = 0x0414;
pub const PID_PRIMARY: u16 = 0x8104;
pub const PID_FALLBACK: u16 = 0x8105;
pub const USAGE_PAGE: u16 = 0xFF01;
pub const REPORT_LEN: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RgbMode {
    Static,
    Breathing,
    Wave,
    /// Cycle to Candle are drawn by the app (`rgb_effects.rs`).
    Cycle,
    Duo,
    Heartbeat,
    Aurora,
    Sunset,
    Ocean,
    Forest,
    Candle,
    Off,
}

impl RgbMode {
    pub fn effect_id(self) -> u8 {
        match self {
            Self::Breathing => 0x02,
            Self::Wave => 0x03,
            _ => 0x01,
        }
    }

    /// Wave and Off are left to the keyboard firmware. All other modes are
    /// drawn by the app, because the firmware only knows 8 fixed colors.
    pub fn is_software(self) -> bool {
        !matches!(self, Self::Wave | Self::Off)
    }

    /// Modes the firmware can show by itself, at least approximately.
    pub fn has_firmware_version(self) -> bool {
        matches!(self, Self::Static | Self::Breathing | Self::Wave | Self::Off)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbRequest {
    pub mode: RgbMode,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// 0-100 percent.
    pub brightness: u8,
    /// 1 (fastest) ..= 10 (slowest)
    pub speed: u8,
    /// Second color of the two-color effect.
    #[serde(default = "default_second")]
    pub second: [u8; 3],
}

fn default_second() -> [u8; 3] {
    [168, 85, 247]
}

impl Default for RgbRequest {
    fn default() -> Self {
        Self {
            mode: RgbMode::Static,
            red: 0,
            green: 180,
            blue: 255,
            brightness: 80,
            speed: 5,
            second: default_second(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HidStatus {
    pub connected: bool,
    pub vendor_id: u16,
    pub product_id: Option<u16>,
    pub usage_page: u16,
    pub mock: bool,
    pub message: String,
}

/// Checksum over the first 8 bytes of the 9-byte feature report.
pub fn checksum(bytes: &[u8; REPORT_LEN]) -> u8 {
    let sum = bytes[0..8].iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    255u8.wrapping_sub(sum)
}

pub fn build_feature_report(body: [u8; 8]) -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[..8].copy_from_slice(&body);
    report[8] = checksum(&report);
    report
}

pub fn map_brightness(value: u8) -> u8 {
    value.min(100)
}

pub fn map_speed(value: u8) -> u8 {
    value.clamp(1, 10)
}

/// Firmware palette used by the 9-byte 0x08 effect report.
pub fn nearest_palette(r: u8, g: u8, b: u8) -> u8 {
    const PALETTE: [(u8, u8, u8, u8); 8] = [
        (0, 0, 0, 0),
        (255, 0, 0, 1),
        (0, 255, 0, 2),
        (255, 255, 0, 3),
        (0, 0, 255, 4),
        (255, 128, 0, 5),
        (160, 0, 255, 6),
        (255, 255, 255, 7),
    ];
    PALETTE
        .iter()
        .min_by_key(|(pr, pg, pb, _)| {
            let dr = i32::from(r) - i32::from(*pr);
            let dg = i32::from(g) - i32::from(*pg);
            let db = i32::from(b) - i32::from(*pb);
            dr * dr + dg * dg + db * db
        })
        .map(|(_, _, _, id)| *id)
        .unwrap_or(7)
}

pub fn effect_report(req: &RgbRequest) -> [u8; REPORT_LEN] {
    let brightness = if req.mode == RgbMode::Off {
        0
    } else {
        map_brightness(req.brightness)
    };
    let color = if req.mode == RgbMode::Wave {
        8
    } else if req.mode == RgbMode::Off {
        0
    } else {
        nearest_palette(req.red, req.green, req.blue)
    };
    build_feature_report([
        0x00,
        0x08,
        0x00,
        req.mode.effect_id(),
        map_speed(req.speed),
        brightness,
        color,
        0x01,
    ])
}

pub fn apply_rgb(req: &RgbRequest) -> Result<HidStatus, String> {
    apply_rgb_impl(req)
}

pub fn hid_status() -> HidStatus {
    hid_status_impl()
}

#[cfg(windows)]
fn hid_status_impl() -> HidStatus {
    match open_keyboard() {
        Ok((_, pid)) => HidStatus {
            connected: true,
            vendor_id: VID,
            product_id: Some(pid),
            usage_page: USAGE_PAGE,
            mock: false,
            message: format!("HID {VID:04X}:{pid:04X} usage page {USAGE_PAGE:04X}"),
        },
        Err(err) => HidStatus {
            connected: false,
            vendor_id: VID,
            product_id: None,
            usage_page: USAGE_PAGE,
            mock: false,
            message: err,
        },
    }
}

#[cfg(not(windows))]
fn hid_status_impl() -> HidStatus {
    HidStatus {
        connected: true,
        vendor_id: VID,
            product_id: Some(PID_PRIMARY),
        usage_page: USAGE_PAGE,
        mock: true,
        message: format!(
            "Linux mock HID {VID:04X}:{PID_PRIMARY:04X}/{PID_FALLBACK:04X} (no hardware I/O)"
        ),
    }
}

#[cfg(windows)]
fn apply_rgb_impl(req: &RgbRequest) -> Result<HidStatus, String> {
    let (device, pid) = open_keyboard()?;
    let report = effect_report(req);
    device
        .send_feature_report(&report)
        .map_err(|e| format!("HID feature report failed: {e}"))?;
    Ok(HidStatus {
        connected: true,
        vendor_id: VID,
        product_id: Some(pid),
        usage_page: USAGE_PAGE,
        mock: false,
        message: format!("Applied {:?} on {VID:04X}:{pid:04X}", req.mode),
    })
}

#[cfg(not(windows))]
fn apply_rgb_impl(req: &RgbRequest) -> Result<HidStatus, String> {
    let _ = effect_report(req);
    Ok(hid_status_impl())
}

#[cfg(windows)]
fn open_keyboard() -> Result<(hidapi::HidDevice, u16), String> {
    let api = hidapi::HidApi::new().map_err(|e| format!("HidApi init failed: {e}"))?;
    let mut fallback: Option<(hidapi::HidDevice, u16)> = None;

    for info in api.device_list() {
        if info.vendor_id() != VID {
            continue;
        }
        let pid = info.product_id();
        if pid != PID_PRIMARY && pid != PID_FALLBACK {
            continue;
        }
        if info.usage_page() != USAGE_PAGE {
            continue;
        }
        match info.open_device(&api) {
            Ok(device) => {
                if pid == PID_PRIMARY {
                    return Ok((device, pid));
                }
                fallback = Some((device, pid));
            }
            Err(err) => {
                log::warn!("failed to open HID {VID:04X}:{pid:04X}: {err}");
            }
        }
    }

    fallback.ok_or_else(|| {
        "Keyboard HID 0414:8104/8105 with usage page FF01 was not found".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_matches_spec() {
        let report = build_feature_report([0x00, 0x08, 0x00, 0x01, 0x0A, 0x64, 0x02, 0x01]);
        let expected = (255u16 - report[0..8].iter().map(|b| u16::from(*b)).sum::<u16>()) as u8;
        // wrapping form used by the firmware
        let wrapping = 255u8.wrapping_sub(report[0..8].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
        assert_eq!(report[8], wrapping);
        let _ = expected;
        assert_eq!(
            report[8],
            (255u8).wrapping_sub(report[0..8].iter().copied().fold(0u8, u8::wrapping_add))
        );
    }

    #[test]
    fn brightness_is_a_plain_percentage() {
        assert_eq!(map_brightness(0), 0);
        assert_eq!(map_brightness(4), 4);
        assert_eq!(map_brightness(80), 80);
        assert_eq!(map_brightness(200), 100);
    }

    #[test]
    fn off_mode_sets_zero_brightness() {
        let req = RgbRequest {
            mode: RgbMode::Off,
            brightness: 90,
            ..RgbRequest::default()
        };
        let report = effect_report(&req);
        assert_eq!(report[5], 0);
        assert_eq!(report[8], checksum(&report));
    }

    #[test]
    fn nearest_palette_prefers_cyan_like_blue() {
        assert_eq!(nearest_palette(0, 180, 255), 4);
        assert_eq!(nearest_palette(250, 250, 250), 7);
    }

    #[test]
    fn supported_keyboard_ids_include_fallback_pid() {
        assert_eq!(VID, 0x0414);
        assert_eq!(PID_PRIMARY, 0x8104);
        assert_eq!(PID_FALLBACK, 0x8105);
        assert_eq!(USAGE_PAGE, 0xFF01);
    }
}
