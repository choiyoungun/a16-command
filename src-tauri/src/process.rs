use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompetingSoftware {
    pub gcc_running: bool,
    pub gproc_running: bool,
    pub processes: Vec<String>,
}

pub fn detect_competing_software() -> CompetingSoftware {
    let names = list_process_names();
    let mut found = Vec::new();
    let mut gcc_running = false;
    let mut gproc_running = false;

    for name in names {
        let lower = name.to_ascii_lowercase();
        if lower == "gcc.exe" || lower == "gcc" {
            gcc_running = true;
            found.push(name);
        } else if lower.contains("gprocsrvc") {
            gproc_running = true;
            found.push(name);
        }
    }

    CompetingSoftware {
        gcc_running,
        gproc_running,
        processes: found,
    }
}

fn list_process_names() -> Vec<String> {
    #[cfg(windows)]
    {
        windows_processes()
    }
    #[cfg(not(windows))]
    {
        unix_processes()
    }
}

#[cfg(windows)]
fn windows_processes() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(out) => crate::encoding::decode_windows_output(&out.stdout)
            .lines()
            .filter_map(|line| {
                let trimmed = line.trim().trim_start_matches('"');
                trimmed.split('"').next().map(|s| s.to_string())
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(not(windows))]
fn unix_processes() -> Vec<String> {
    let output = std::process::Command::new("ps").args(["-eo", "comm="]).output();
    match output {
        Ok(out) => crate::encoding::decode_windows_output(&out.stdout)
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_does_not_panic() {
        let status = detect_competing_software();
        assert_eq!(status.gcc_running, status.processes.iter().any(|p| p.eq_ignore_ascii_case("gcc.exe") || p.eq_ignore_ascii_case("gcc")));
    }
}
