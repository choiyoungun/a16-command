//! Decode text printed by Windows command-line tools.
//!
//! Console tools such as `powercfg`, `tasklist`, `reg` and Windows PowerShell 5
//! print in the OEM code page (CP949 on Korean Windows) when their output is
//! redirected, so `String::from_utf8_lossy` turns names like `균형 조정` into
//! replacement characters. Valid UTF-8 is passed through unchanged.

/// Decode Windows CLI stdout: UTF-8 if valid, otherwise the OEM code page,
/// then the ANSI code page, then lossy UTF-8.
pub fn decode_windows_output(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    #[cfg(windows)]
    {
        const CP_OEMCP: u32 = 1;
        const CP_ACP: u32 = 0;
        if let Some(text) = decode_code_page(bytes, CP_OEMCP) {
            return text;
        }
        if let Some(text) = decode_code_page(bytes, CP_ACP) {
            return text;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
fn decode_code_page(bytes: &[u8], code_page: u32) -> Option<String> {
    use windows_sys::Win32::Globalization::MultiByteToWideChar;
    if bytes.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(bytes.len()).ok()?;
    let needed = unsafe {
        MultiByteToWideChar(
            code_page,
            0,
            bytes.as_ptr(),
            len,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return None;
    }
    let mut wide = vec![0u16; needed as usize];
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            0,
            bytes.as_ptr(),
            len,
            wide.as_mut_ptr(),
            needed,
        )
    };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    Some(String::from_utf16_lossy(&wide))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::parse_plan_list;

    #[test]
    fn utf8_output_passes_through_unchanged() {
        let ko = "전원 구성표 GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (균형 조정) *";
        assert_eq!(decode_windows_output(ko.as_bytes()), ko);
        assert_eq!(decode_windows_output(b"Balanced"), "Balanced");
        assert_eq!(decode_windows_output(b""), "");
    }

    #[test]
    fn utf8_korean_plan_list_parses_cleanly() {
        let ko = "전원 구성표 GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (균형 조정) *\r\n";
        let plans = parse_plan_list(&decode_windows_output(ko.as_bytes()));
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].name, "균형 조정");
        assert!(plans[0].active);
    }

    #[cfg(windows)]
    #[test]
    fn cp949_powercfg_output_decodes_to_korean() {
        // `powercfg /list` on Korean Windows (OEM code page 949).
        let cp949: &[u8] = &[
            0xC0, 0xFC, 0xBF, 0xF8, 0x20, 0xB1, 0xB8, 0xBC, 0xBA, 0xC7, 0xA5, 0x20, 0x47, 0x55,
            0x49, 0x44, 0x3A, 0x20, 0x33, 0x38, 0x31, 0x62, 0x34, 0x32, 0x32, 0x32, 0x2D, 0x66,
            0x36, 0x39, 0x34, 0x2D, 0x34, 0x31, 0x66, 0x30, 0x2D, 0x39, 0x36, 0x38, 0x35, 0x2D,
            0x66, 0x66, 0x35, 0x62, 0x62, 0x32, 0x36, 0x30, 0x64, 0x66, 0x32, 0x65, 0x20, 0x20,
            0x28, 0xB1, 0xD5, 0xC7, 0xFC, 0x20, 0xC1, 0xB6, 0xC1, 0xA4, 0x29, 0x20, 0x2A,
        ];
        assert!(std::str::from_utf8(std::hint::black_box(cp949)).is_err());
        let text = decode_code_page(cp949, 949).expect("CP949 decode");
        let plans = parse_plan_list(&text);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].name, "균형 조정");
        assert_eq!(plans[0].guid, "381b4222-f694-41f0-9685-ff5bb260df2e");
        assert!(plans[0].active);
    }
}
