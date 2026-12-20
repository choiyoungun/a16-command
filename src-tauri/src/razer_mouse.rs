//! Razer feature reports. Byte zero belongs to HID, not the 90-byte payload.
#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseStatus {
    available: bool,
    name: String,
    battery: Option<u8>,
    charging: Option<bool>,
    dpi: Option<u16>,
    polling_rate: Option<u16>,
    logo: Option<Lighting>,
    scroll: Option<Lighting>,
}

#[derive(serde::Serialize)]
struct Lighting {
    brightness: u8,
    effect: Option<&'static str>,
    color: Option<String>,
}

// Some firmware supports brightness readback only.
fn lighting(m: &platform::Mouse, led: u8) -> Option<Lighting> {
    let level = m.exchange(15, 0x84, &[1, led, 0]).ok()?;
    let mut light = Lighting {
        brightness: ((level[11] as u16 * 100 + 127) / 255) as u8,
        effect: None,
        color: None,
    };
    if let Ok(r) = m.exchange(15, 0x82, &[1, led, 0, 0, 0, 0, 0, 0, 0]) {
        light.effect = match r[11] {
            0 => Some("off"),
            1 => Some("static"),
            2 => Some("breathing"),
            3 => Some("spectrum"),
            _ => None,
        };
        if matches!(r[11], 1 | 2) {
            light.color = Some(format!("#{:02x}{:02x}{:02x}", r[15], r[16], r[17]));
        }
    }
    Some(light)
}

type Report = [u8; 91];

fn crc(report: &Report) -> u8 {
    report[3..89].iter().fold(0, |sum, byte| sum ^ byte)
}

fn packet(tx: u8, class: u8, id: u8, args: &[u8]) -> Report {
    let mut data = [0; 91];
    data[2] = tx;
    data[6..9].copy_from_slice(&[args.len() as u8, class, id]);
    data[9..9 + args.len()].copy_from_slice(args);
    data[89] = crc(&data);
    data
}

#[cfg(windows)]
mod platform {
    use super::*;
    use hidapi::{HidApi, HidDevice};

    const PRODUCTS: &[u16] = &[
        0x007a, 0x007b, 0x0084, 0x007c, 0x007d, 0x00b6, 0x00b7, 0x0086, 0x0088, 0x0099, 0x00aa,
        0x00ab, 0x00a5, 0x00a6, 0x00c0, 0x00c1,
    ];

    pub struct Mouse {
        pub name: String,
        device: HidDevice,
        tx: u8,
    }

    impl Mouse {
        pub fn exchange(&self, class: u8, id: u8, args: &[u8]) -> Result<Report, String> {
            let req = packet(self.tx, class, id, args);
            self.device
                .send_feature_report(&req)
                .map_err(|e| e.to_string())?;
            std::thread::sleep(std::time::Duration::from_millis(10));
            let mut reply = [0; 91];
            let n = self
                .device
                .get_feature_report(&mut reply)
                .map_err(|e| e.to_string())?;
            if n != 91
                || reply[1] != 2
                || reply[2] != self.tx
                || reply[7..9] != req[7..9]
                || reply[6] > 80
                || reply[89] != crc(&reply)
                || (id >= 128 && reply[6] < args.len() as u8)
            {
                return Err(format!("Invalid Razer response ({:02x})", reply[1]));
            }
            Ok(reply)
        }
    }

    pub fn open() -> Option<Mouse> {
        let api = HidApi::new().ok()?;
        for info in api.device_list().filter(|d| {
            d.vendor_id() == 0x1532
                && PRODUCTS.contains(&d.product_id())
                && d.usage_page() >= 0xff00
        }) {
            let Ok(device) = info.open_device(&api) else {
                continue;
            };
            let mut mouse = Mouse {
                device,
                name: info.product_string().unwrap_or("Razer").to_owned(),
                tx: 0x3f,
            };
            // Only issue writes on an interface that answers a read request.
            for tx in [0x3f, 0x1f, 0xff] {
                mouse.tx = tx;
                if mouse.exchange(4, 0x85, &[1, 0, 0, 0, 0, 0, 0]).is_ok()
                    || mouse.exchange(0, 0x85, &[0]).is_ok()
                {
                    return Some(mouse);
                }
            }
        }
        None
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct Mouse {
        pub name: String,
    }
    pub fn open() -> Option<Mouse> {
        None
    }
    impl Mouse {
        pub fn exchange(&self, _: u8, _: u8, _: &[u8]) -> Result<super::Report, String> {
            Err("Windows only".into())
        }
    }
}

static IO: parking_lot::Mutex<()> = parking_lot::const_mutex(());

pub fn present() -> bool {
    let _guard = IO.lock();
    platform::open().is_some()
}

fn mouse() -> Result<platform::Mouse, String> {
    platform::open().ok_or_else(|| "Razer mouse unavailable".into())
}

#[tauri::command]
pub async fn get_razer_mouse_status() -> MouseStatus {
    let _guard = IO.lock();
    let Ok(m) = mouse() else {
        return MouseStatus::default();
    };
    MouseStatus {
        available: true,
        battery: m
            .exchange(7, 0x80, &[0, 0])
            .ok()
            .map(|r| ((r[10] as u16 * 100 + 127) / 255) as u8),
        charging: m.exchange(7, 0x84, &[0, 0]).ok().map(|r| r[10] != 0),
        dpi: m
            .exchange(4, 0x85, &[1, 0, 0, 0, 0, 0, 0])
            .ok()
            .map(|r| u16::from_be_bytes([r[10], r[11]])),
        polling_rate: m.exchange(0, 0x85, &[0]).ok().and_then(|r| match r[9] {
            1 => Some(1000),
            2 => Some(500),
            8 => Some(125),
            _ => None,
        }),
        logo: lighting(&m, 4),
        scroll: lighting(&m, 1),
        name: m.name,
    }
}

#[tauri::command]
pub async fn set_razer_mouse_dpi(dpi: u16) -> Result<(), String> {
    if !(100..=20000).contains(&dpi) {
        return Err("Invalid DPI".into());
    }
    let [hi, lo] = dpi.to_be_bytes();
    let _guard = IO.lock();
    mouse()?.exchange(4, 5, &[1, hi, lo, hi, lo, 0, 0])?;
    Ok(())
}

#[tauri::command]
pub async fn set_razer_mouse_polling_rate(hz: u16) -> Result<(), String> {
    let code = match hz {
        125 => 8,
        500 => 2,
        1000 => 1,
        _ => return Err("Invalid polling rate".into()),
    };
    let _guard = IO.lock();
    mouse()?.exchange(0, 5, &[code])?;
    Ok(())
}

#[tauri::command]
pub async fn set_razer_mouse_rgb(
    zone: String,
    effect: String,
    rgb: [u8; 3],
    brightness: u8,
) -> Result<(), String> {
    let led = match zone.as_str() {
        "logo" => 4,
        "scroll" => 1,
        _ => return Err("Invalid zone".into()),
    };
    let kind = match effect.as_str() {
        "static" => 1,
        "breathing" => 2,
        "spectrum" => 3,
        "off" => 0,
        _ => return Err("Invalid effect".into()),
    };
    let mut args = vec![1, led, kind, 0, 0, 0];
    if matches!(kind, 1 | 2) {
        args[3] = u8::from(kind == 2);
        args[5] = 1;
        args.extend(rgb);
    }
    let _guard = IO.lock();
    let m = mouse()?;
    m.exchange(15, 2, &args)?;
    m.exchange(15, 4, &[1, led, brightness])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_request() {
        let r = packet(0x3f, 7, 0x80, &[0, 0]);
        assert_eq!(&r[..9], &[0, 0, 0x3f, 0, 0, 0, 2, 7, 0x80]);
        assert_eq!(&r[89..], &[0x85, 0]);
    }

    #[test]
    fn checksum_excludes_transaction_and_includes_last_argument() {
        let mut r = packet(0x1f, 4, 5, &[0; 80]);
        r[2] ^= 1;
        assert_eq!(crc(&r), r[89]);
        r[88] ^= 1;
        assert_ne!(crc(&r), r[89]);
    }
}
