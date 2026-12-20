use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;
fn percent_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Strip basic HTML tags and collapse whitespace into a clean single-line summary.
pub fn strip_html_summary(raw: &str, max_chars: usize) -> String {
    let replaced = raw
        .replace("<br/>", " ")
        .replace("<br />", " ")
        .replace("<br>", " ")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");

    let mut plain = String::with_capacity(replaced.len());
    let mut in_tag = false;
    for ch in replaced.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
    }

    let cleaned = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches("Description :")
        .trim_start_matches("Description:")
        .trim()
        .to_string();

    if cleaned.chars().count() > max_chars {
        let mut s: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    } else {
        cleaned
    }
}
/// Parse dotted version string into numeric tuple (e.g., "V1125.008.0515.2022" -> [1125, 8, 515, 2022]).
pub fn parse_version_parts(raw: &str) -> Vec<u64> {
    let s = raw.trim().trim_start_matches(|c| c == 'V' || c == 'v');
    // Take first whitespace-delimited token that contains digits
    let token = s
        .split_whitespace()
        .find(|t| t.chars().any(|c| c.is_ascii_digit()))
        .unwrap_or(s);
    let mut parts = Vec::new();
    for seg in token.split(|c: char| c == '.' || c == '-' || c == '_') {
        let digits: String = seg.chars().filter(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            if let Ok(n) = digits.parse::<u64>() {
                parts.push(n);
            }
        }
    }
    parts
}

/// Compare two version strings numerically. Returns None if either has no numeric version.
pub fn compare_versions(local: &str, latest: &str) -> Option<Ordering> {
    let a = parse_version_parts(local);
    let b = parse_version_parts(latest);
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let len = a.len().max(b.len());
    for i in 0..len {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        match va.cmp(&vb) {
            Ordering::Equal => continue,
            ord => return Some(ord),
        }
    }
    Some(Ordering::Equal)
}

fn current_timestamp_string() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", secs)
}
// ============================================================================
// Microsoft Update Catalog (Official WHQL .cab) Lookup, Verify & Install
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDriverItem {
    pub device_name: String,
    /// "Wi-Fi" | "Ethernet" | "Bluetooth"
    pub device_class: String,
    pub manufacturer: String,
    pub hardware_id: String,
    pub queried_id: String,
    pub installed_version: String,
    pub installed_date: String,
    pub catalog_update_id: Option<String>,
    pub catalog_title: Option<String>,
    pub catalog_version: Option<String>,
    pub catalog_date: Option<String>,
    pub catalog_size: Option<String>,
    pub catalog_products: Option<String>,
    /// "update_available" | "up_to_date" | "not_found"
    pub status: String,
    pub is_realtek_lan: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogScanReport {
    pub items: Vec<CatalogDriverItem>,
    pub updates_available: usize,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogInstallResult {
    pub ok: bool,
    pub update_id: String,
    pub cab_url: String,
    pub signature_verified: bool,
    pub signer_subject: String,
    pub realtek_power_reapplied: bool,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
struct NetBtPnpDevice {
    #[serde(rename = "DeviceClass", default)]
    device_class: String,
    #[serde(rename = "DeviceName", default)]
    device_name: String,
    #[serde(rename = "Manufacturer", default)]
    manufacturer: String,
    #[serde(rename = "DriverVersion", default)]
    driver_version: String,
    #[serde(rename = "DriverDate", default)]
    driver_date: String,
    #[serde(rename = "HardWareID", default)]
    hardware_id: String,
}

#[derive(Debug, Clone)]
struct CatalogRow {
    update_id: String,
    title: String,
    products: String,
    date_iso: String,
    version: String,
    size_human: String,
}


fn client() -> ureq::Agent {
    ureq::AgentBuilder::new().redirects(0)
        .timeout(std::time::Duration::from_secs(90)).build()
}

fn response(r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, String> {
    let r = r.map_err(|e| e.to_string())?;
    if r.status() != 200 {
        return Err(format!("Catalog HTTP {}", r.status()));
    }
    Ok(r)
}

fn catalog_get(host: &str, path: &str) -> Result<String, String> {
    response(client().get(&format!("https://{host}{path}"))
        .set("Accept-Language", "en-US").call())?.into_string().map_err(|e| e.to_string())
}

fn catalog_post(host: &str, path: &str, body: &str) -> Result<String, String> {
    response(client().post(&format!("https://{host}{path}"))
        .set("Content-Type", "application/x-www-form-urlencoded")
        .send_string(body))?.into_string().map_err(|e| e.to_string())
}

fn official_cab(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && (host.ends_with(".windowsupdate.com") || host.ends_with(".microsoft.com"))
        && path.ends_with(".cab")
}

#[cfg(windows)]
fn download(url: &str, dest: &std::path::Path) -> Result<u64, String> {
    if !official_cab(url) { return Err("Untrusted CAB URL".into()); }
    let mut reader = response(client().get(url).call())?.into_reader();
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(dest).map_err(|e| e.to_string())?;
    std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())
}
/// Convert Microsoft Update Catalog date "M/D/YYYY" -> "YYYY-MM-DD".
pub fn parse_catalog_date_to_iso(raw: &str) -> String {
    let parts: Vec<&str> = raw.trim().split('/').collect();
    if parts.len() == 3 {
        if let (Ok(m), Ok(d), Ok(y)) = (
            parts[0].parse::<u32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) && (1990..=2100).contains(&y) {
                return format!("{:04}-{:02}-{:02}", y, m, d);
            }
        }
    }
    raw.trim().to_string()
}

/// Extract dotted version from a Catalog title when the Version column is "n/a".
fn extract_version_from_title(title: &str) -> String {
    // Look for tokens with >= 2 dots and digits (e.g., "(10.74.1128.2024)" or "1125.18.312.2024")
    for raw_tok in title.split_whitespace().rev() {
        let tok = raw_tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        let dot_count = tok.chars().filter(|&c| c == '.').count();
        if dot_count >= 2 && tok.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return tok.to_string();
        }
    }
    String::new()
}

/// Shorten a PnP Hardware ID to its base VEN/DEV or VID/PID form for fallback search.
pub fn shorten_hardware_id(hwid: &str) -> Option<String> {
    let parts: Vec<&str> = hwid.split('&').collect();
    if parts.len() > 2 {
        Some(format!("{}&{}", parts[0], parts[1]))
    } else {
        None
    }
}

/// Parse Microsoft Update Catalog Search.aspx HTML into structured rows.
fn parse_catalog_search_html(html: &str) -> Vec<CatalogRow> {
    let mut rows = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_start) = html[cursor..].find("<tr id=\"") {
        let tr_start = cursor + rel_start;
        let id_start = tr_start + "<tr id=\"".len();
        let Some(id_end_rel) = html[id_start..].find('"') else {
            break;
        };
        let row_id = &html[id_start..id_start + id_end_rel];
        let Some(tr_end_rel) = html[tr_start..].find("</tr>") else {
            break;
        };
        let tr_html = &html[tr_start..tr_start + tr_end_rel + 5];
        cursor = tr_start + tr_end_rel + 5;

        // Update rows have id="<36-char-uuid>_R<idx>"
        let Some((uid, suffix)) = row_id.split_once('_') else {
            continue;
        };
        if !is_valid_uuid(uid) || !suffix.starts_with('R') {
            continue;
        }

        // Extract <td>...</td> cell texts
        let mut tds = Vec::new();
        let mut td_cur = 0usize;
        while let Some(td_open_rel) = tr_html[td_cur..].find("<td") {
            let td_open = td_cur + td_open_rel;
            let Some(gt_rel) = tr_html[td_open..].find('>') else {
                break;
            };
            let content_start = td_open + gt_rel + 1;
            let Some(td_close_rel) = tr_html[content_start..].find("</td>") else {
                break;
            };
            let raw_cell = &tr_html[content_start..content_start + td_close_rel];
            tds.push(strip_html_summary(raw_cell, 260));
            td_cur = content_start + td_close_rel + 5;
        }
        if tds.len() < 7 {
            continue;
        }

        let title = tds[1].clone();
        let products = tds[2].clone();
        let date_iso = parse_catalog_date_to_iso(&tds[4]);
        let ver_cell = tds[5].trim();
        let version = if ver_cell.is_empty() || ver_cell.eq_ignore_ascii_case("n/a") {
            extract_version_from_title(&title)
        } else {
            ver_cell.to_string()
        };
        let size_tokens: Vec<&str> = tds[6].split_whitespace().collect();
        let size_human = if size_tokens.len() >= 2 {
            format!("{} {}", size_tokens[0], size_tokens[1])
        } else {
            tds[6].clone()
        };

        rows.push(CatalogRow {
            update_id: uid.to_string(),
            title,
            products,
            date_iso,
            version,
            size_human,
        });
    }
    rows
}

fn product_priority_score(products: &str) -> i32 {
    let p = products.to_ascii_lowercase();
    if p.contains("arm64") || p.contains("server") {
        return -10;
    }
    if p.contains("windows 11") {
        if p.contains("25h2") || p.contains("24h2") {
            return 30;
        }
        return 20;
    }
    if p.contains("windows - client") || p.contains("windows 10") {
        return 10;
    }
    0
}

fn pick_best_catalog_row(rows: &[CatalogRow]) -> Option<CatalogRow> {
    let mut filtered: Vec<&CatalogRow> = rows
        .iter()
        .filter(|r| product_priority_score(&r.products) >= 0)
        .collect();
    filtered.sort_by(|a, b| {
        b.date_iso
            .cmp(&a.date_iso)
            .then_with(|| {
                compare_versions(&a.version, &b.version)
                    .map(|ord| ord.reverse())
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| {
                product_priority_score(&b.products).cmp(&product_priority_score(&a.products))
            })
    });
    filtered.first().cloned().cloned()
}

fn compare_catalog_status(
    installed_ver: &str,
    installed_date: &str,
    catalog_ver: &str,
    catalog_date: &str,
) -> String {
    let a = parse_version_parts(installed_ver);
    let b = parse_version_parts(catalog_ver);
    // When both share the same major branch (e.g. 24.x vs 24.y or 1125.x vs 1125.y), compare version.
    if !a.is_empty() && !b.is_empty() && a[0] == b[0] {
        return match compare_versions(installed_ver, catalog_ver) {
            Some(Ordering::Less) => "update_available".to_string(),
            Some(Ordering::Equal | Ordering::Greater) => "up_to_date".to_string(),
            None => "up_to_date".to_string(),
        };
    }
    // Different major driver branches (e.g. Realtek NetAdapterCx 1125.* vs NDIS 10.*): compare ISO date.
    if installed_date.len() == 10 && catalog_date.len() == 10 {
        if catalog_date > installed_date {
            return "update_available".to_string();
        }
        return "up_to_date".to_string();
    }
    match compare_versions(installed_ver, catalog_ver) {
        Some(Ordering::Less) => "update_available".to_string(),
        _ => "up_to_date".to_string(),
    }
}

#[cfg(windows)]
fn detect_net_bt_pnp_devices() -> Vec<NetBtPnpDevice> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $devs = Get-CimInstance Win32_PnPSignedDriver -ErrorAction SilentlyContinue | Where-Object {
  $_.DeviceClass -in @('Net','Bluetooth') -and $_.HardWareID -and ($_.HardWareID -match '^(PCI\\VEN_|USB\\VID_)')
} | Select-Object DeviceClass, DeviceName, Manufacturer, DriverVersion, @{Name='DriverDate';Expression={if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}else{''}}}, HardWareID
if ($devs) { @($devs) | ConvertTo-Json -Depth 3 -Compress } else { '[]' }
"#;

    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            ps,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(output) = out else {
        return Vec::new();
    };
    let text = crate::encoding::decode_windows_output(&output.stdout).trim().to_string();
    if text.is_empty() {
        return Vec::new();
    }
    if text.starts_with('[') {
        serde_json::from_str::<Vec<NetBtPnpDevice>>(&text).unwrap_or_default()
    } else {
        serde_json::from_str::<NetBtPnpDevice>(&text)
            .map(|d| vec![d])
            .unwrap_or_default()
    }
}

#[cfg(not(windows))]
fn detect_net_bt_pnp_devices() -> Vec<NetBtPnpDevice> {
    Vec::new()
}

fn query_catalog_for_hwid(hwid: &str) -> Result<(String, Option<CatalogRow>), String> {
    for id in std::iter::once(hwid.to_string()).chain(shorten_hardware_id(hwid)) {
        let path = format!("/Search.aspx?q={}", percent_encode_query(&id));
        let html = catalog_get("www.catalog.update.microsoft.com", &path)?;
        if let Some(best) = pick_best_catalog_row(&parse_catalog_search_html(&html)) {
            return Ok((id, Some(best)));
        }
    }
    Ok((hwid.to_string(), None))
}

/// Scan installed physical Wi-Fi, Ethernet, and Bluetooth devices against Microsoft Update Catalog.
pub fn scan_catalog_drivers() -> Result<CatalogScanReport, String> {
    let devs = detect_net_bt_pnp_devices();
    let mut seen_hwids = HashSet::new();
    let mut items = Vec::new();

    for d in devs {
        let hwid_upper = d.hardware_id.trim().to_ascii_uppercase();
        if hwid_upper.is_empty() || !seen_hwids.insert(hwid_upper.clone()) {
            continue;
        }
        let name_lower = d.device_name.to_ascii_lowercase();
        let mfg_lower = d.manufacturer.to_ascii_lowercase();
        let dev_class = if d.device_class.eq_ignore_ascii_case("bluetooth") {
            "Bluetooth".to_string()
        } else if name_lower.contains("wi-fi")
            || name_lower.contains("wifi")
            || name_lower.contains("wireless")
            || name_lower.contains("802.11")
            || name_lower.contains("ax2")
            || name_lower.contains("mt79")
        {
            "Wi-Fi".to_string()
        } else {
            "Ethernet".to_string()
        };

        let is_realtek_lan = dev_class == "Ethernet"
            && (mfg_lower.contains("realtek")
                || name_lower.contains("realtek")
                || hwid_upper.contains("VEN_10EC"));

        let (queried_id, best) = query_catalog_for_hwid(&d.hardware_id)?;
        let (uid, title, ver, date, size, products, status) = match best {
            Some(row) => {
                let st = compare_catalog_status(
                    &d.driver_version,
                    &d.driver_date,
                    &row.version,
                    &row.date_iso,
                );
                (
                    Some(row.update_id),
                    Some(row.title),
                    Some(row.version),
                    Some(row.date_iso),
                    Some(row.size_human),
                    Some(row.products),
                    st,
                )
            }
            None => (None, None, None, None, None, None, "not_found".to_string()),
        };

        items.push(CatalogDriverItem {
            device_name: d.device_name,
            device_class: dev_class,
            manufacturer: d.manufacturer,
            hardware_id: d.hardware_id,
            queried_id,
            installed_version: d.driver_version,
            installed_date: d.driver_date,
            catalog_update_id: uid,
            catalog_title: title,
            catalog_version: ver,
            catalog_date: date,
            catalog_size: size,
            catalog_products: products,
            status,
            is_realtek_lan,
        });
    }

    let updates_available = items
        .iter()
        .filter(|i| i.status == "update_available")
        .count();

    Ok(CatalogScanReport {
        items,
        updates_available,
        fetched_at: current_timestamp_string(),
    })
}

fn is_valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.chars()
            .enumerate()
            .all(|(i, c)| match i {
                8 | 13 | 18 | 23 => c == '-',
                _ => c.is_ascii_hexdigit(),
            })
}

/// Resolve official Microsoft Update Catalog .cab download URL for an Update ID.
pub fn resolve_catalog_cab_url(update_id: &str) -> Result<String, String> {
    if !is_valid_uuid(update_id) {
        return Err("Invalid Microsoft Update Catalog UUID".into());
    }
    let payload_json = format!(
        "[{{\"size\":0,\"languages\":\"\",\"uidInfo\":\"{id}\",\"updateID\":\"{id}\"}}]",
        id = update_id
    );
    let form_body = format!("updateIDs={}", percent_encode_query(&payload_json));
    let html = catalog_post(
        "www.catalog.update.microsoft.com",
        "/DownloadDialog.aspx",
        &form_body,
    )?;

    // Find official .cab URL inside downloadInformation[0].files[0].url = '...';
    for quote in ['\'', '"'] {
        let mut cur = 0usize;
        while let Some(pos) = html[cur..].find("http") {
            let start = cur + pos;
            let rest = &html[start..];
            let Some(end) = rest.find(quote) else {
                break;
            };
            let candidate = &rest[..end];
            if candidate.ends_with(".cab") {
                let https_url = if let Some(after) = candidate.strip_prefix("http://") {
                    format!("https://{}", after)
                } else {
                    candidate.to_string()
                };
                if official_cab(&https_url) { return Ok(https_url); }
            }
            cur = start + 4;
        }
    }
    Err("Could not resolve official .cab download URL from Microsoft Update Catalog".into())
}

#[derive(Deserialize)]
struct InstallReport {
    ok: bool,
    message: String,
    signer: String,
    changed: bool,
}

#[cfg(windows)]
pub fn install_catalog_driver(update_id: &str, is_realtek_lan: bool) -> Result<CatalogInstallResult, String> {
    let cab_url = resolve_catalog_cab_url(update_id)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    let dir = std::env::temp_dir().join(format!("a16_catalog_{stamp}"));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        let cab = dir.join("driver.cab");
        if download(&cab_url, &cab)? < 1024 { return Err("Incomplete CAB download".to_string()); }
        let report = dir.join("result.json");
        let hook = if is_realtek_lan {
            crate::modules::net_stabilize::realtek_post_install_ps_snippet()
        } else { "" };
        let script = format!(r#"
$ErrorActionPreference = 'Stop'
$ext = Join-Path $env:windir ('Temp\A16-' + [guid]::NewGuid())
$result = @{{ ok=$false; message=''; signer=''; changed=$false }}
try {{
  New-Item -ItemType Directory -Path $ext | Out-Null
  $cab = Join-Path $ext 'driver.cab'
  Copy-Item -LiteralPath '{source}' -Destination $cab
  $sig = Get-AuthenticodeSignature -LiteralPath $cab
  if ($sig.Status -eq 'Valid') {{ $result.signer = $sig.SignerCertificate.Subject }}
  elseif ($sig.Status -ne 'NotSigned') {{ throw "Invalid CAB signature ($($sig.Status))" }}
  & "$env:SystemRoot\System32\expand.exe" -F:* $cab $ext | Out-Null
  if ($LASTEXITCODE -ne 0) {{ throw 'CAB extraction failed' }}
  foreach ($cat in (Get-ChildItem -LiteralPath $ext -Filter '*.cat' -Recurse)) {{
    $sig = Get-AuthenticodeSignature -LiteralPath $cat.FullName
    if ($sig.Status -ne 'Valid') {{ throw 'Invalid driver catalog signature' }}
    $result.signer = $sig.SignerCertificate.Subject
  }}
  if (!$result.signer) {{ throw 'No verified driver signature' }}
  if (!(Get-ChildItem -LiteralPath $ext -Filter '*.inf' -Recurse)) {{ throw 'Missing driver INF' }}
  & "$env:SystemRoot\System32\pnputil.exe" /add-driver "$ext\*.inf" /subdirs /install | Out-Null
  $code = $LASTEXITCODE
  if ($code -notin @(0,3010,259)) {{ throw "pnputil exit code $code" }}
  $result.ok = $true
  $result.message = if ($code -eq 3010) {{ 'Reboot recommended' }} elseif ($code -eq 259) {{ 'No applicable update' }} else {{ 'Driver package added' }}
  $rtkChanged = 0
  {hook}
  $result.changed = $rtkChanged -gt 0
}} catch {{ $result.message = $_.Exception.Message }}
finally {{
  Remove-Item -LiteralPath $ext -Recurse -Force -ErrorAction SilentlyContinue
  $result | ConvertTo-Json -Compress | Set-Content -LiteralPath '{dest}' -Encoding UTF8
}}
"#, source=cab.to_string_lossy().replace('\'', "''"), dest=report.to_string_lossy().replace('\'', "''"));
        let code = crate::modules::net_stabilize::run_ps_script_elevated(&script)?;
        if code != 0 { return Err(format!("PowerShell exit code {code}")); }
        let json = std::fs::read_to_string(report).map_err(|e| e.to_string())?;
        let parsed: InstallReport = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        if !parsed.ok || parsed.signer.is_empty() { return Err(parsed.message); }
        Ok(CatalogInstallResult {
            ok: true, update_id: update_id.into(), cab_url,
            signature_verified: true, signer_subject: parsed.signer,
            realtek_power_reapplied: parsed.changed, message: parsed.message,
        })
    })();
    let _ = std::fs::remove_dir_all(dir);
    result
}

#[cfg(not(windows))]
pub fn install_catalog_driver(_: &str, _: bool) -> Result<CatalogInstallResult, String> {
    Err("Windows only".into())
}
#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn catalog_row_and_version() {
        let rows = parse_catalog_search_html(r#"<tr id="12345678-1234-1234-1234-123456789abc_R0">
            <td></td><td>LAN 2.1.0</td><td>Windows 11</td><td>Drivers</td>
            <td>4/12/2026</td><td>n/a</td><td>12 MB</td></tr>"#);
        let row = pick_best_catalog_row(&rows).unwrap();
        assert_eq!(row.date_iso, "2026-04-12");
        assert_eq!(compare_catalog_status("2.0.0", "", &row.version, &row.date_iso), "update_available");
    }

    #[test]
    fn official_hosts_only() {
        assert!(official_cab("https://download.windowsupdate.com/a.cab"));
        assert!(!official_cab("https://evil.com/a.windowsupdate.com/a.cab"));
        assert!(!official_cab("https://evil.com@download.microsoft.com/a.cab"));
        assert!(!official_cab("http://download.microsoft.com/a.cab"));
        assert!(!is_valid_uuid("invalid"));
    }
    #[test]
    fn catalog_helpers_parse_dates_and_short_hwid() {
        assert_eq!(parse_catalog_date_to_iso("11/27/2024"), "2024-11-27");
        assert_eq!(parse_catalog_date_to_iso("4/12/2026"), "2026-04-12");
        assert_eq!(
            shorten_hardware_id("PCI\\VEN_8086&DEV_7AF0&SUBSYS_00948086&REV_11"),
            Some("PCI\\VEN_8086&DEV_7AF0".to_string())
        );
        assert_eq!(shorten_hardware_id("USB\\VID_8087&PID_0033"), None);
    }

    #[test]
    #[ignore = "requires hardware and online Catalog"]
    fn live_catalog_scan_and_url_resolve_read_only() {
        let rep = scan_catalog_drivers().expect("Catalog scan failed");
        println!("CATALOG SCAN: {} devices, {} updates", rep.items.len(), rep.updates_available);
        for it in &rep.items {
            println!(
                "  [{}] {} ({}) installed={} ({}) -> catalog={:?} ({:?}) status={} realtek_lan={}",
                it.device_class,
                it.device_name,
                it.hardware_id,
                it.installed_version,
                it.installed_date,
                it.catalog_version,
                it.catalog_date,
                it.status,
                it.is_realtek_lan
            );
        }
        assert!(!rep.items.is_empty(), "Expected at least one physical Net/BT device");
        if let Some(uid) = rep.items.iter().find_map(|i| i.catalog_update_id.as_deref()) {
            let url = resolve_catalog_cab_url(uid).expect("CAB URL resolve failed");
            println!("RESOLVED CAB URL: {}", url);
            assert!(url.starts_with("https://") && url.ends_with(".cab"));
        }
    }

}
