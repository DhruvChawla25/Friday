// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd server status`: how the Friday server is doing: load, free
//! memory and disk, Ollama models, and which of your apps are up. The
//! server collects it (`GET /server`); the Mac prints it.

use serde_json::{Value, json};
use std::path::Path;

/// `/proc/loadavg` → the 1, 5 and 15 minute load.
pub fn parse_loadavg(text: &str) -> Option<[f64; 3]> {
    let mut it = text.split_whitespace().map(|w| w.parse::<f64>().ok());
    Some([it.next()??, it.next()??, it.next()??])
}

/// `/proc/meminfo` → (total, available) in MB.
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let kb = |key: &str| {
        text.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
    };
    Some((kb("MemTotal:")? / 1024, kb("MemAvailable:")? / 1024))
}

/// (free, total) disk space in GB for the filesystem holding `path`.
#[cfg(unix)]
pub fn disk_gb(path: &Path) -> Option<(f64, f64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let gb = |blocks: u64| blocks as f64 * s.f_frsize as f64 / 1e9;
    Some((gb(s.f_bavail as u64), gb(s.f_blocks as u64)))
}

#[cfg(not(unix))]
pub fn disk_gb(_path: &Path) -> Option<(f64, f64)> {
    None
}

/// Collects the report on the server. `apps_up` lists each app and whether it
/// answers; `models` are the Ollama models.
pub fn collect(home: &Path, models: Vec<String>, apps_up: Vec<(String, bool)>) -> Value {
    let load = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|t| parse_loadavg(&t));
    let mem = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| parse_meminfo(&t));
    let disk = disk_gb(home);
    json!({
        "load": load,
        "mem_total_mb": mem.map(|m| m.0),
        "mem_available_mb": mem.map(|m| m.1),
        "disk_free_gb": disk.map(|d| (d.0 * 10.0).round() / 10.0),
        "disk_total_gb": disk.map(|d| (d.1 * 10.0).round() / 10.0),
        "models": models,
        "apps": apps_up.iter().map(|(n, up)| json!({"name": n, "up": up})).collect::<Vec<_>>(),
    })
}

/// The text printed on the Mac. `None` means the server did not answer.
pub fn render(address: &str, info: Option<&Value>) -> String {
    let Some(v) = info else {
        return format!("Friday server ({address}): offline\n");
    };
    let mut out = format!("Friday server ({address}): online\n");
    if let Some(l) = v["load"].as_array().filter(|l| l.len() == 3) {
        let f = |i: usize| l[i].as_f64().unwrap_or(0.0);
        out.push_str(&format!("  Load:    {:.2} {:.2} {:.2}\n", f(0), f(1), f(2)));
    }
    if let (Some(avail), Some(total)) = (v["mem_available_mb"].as_u64(), v["mem_total_mb"].as_u64())
    {
        out.push_str(&format!(
            "  Memory:  {:.1} GB free of {:.1} GB\n",
            avail as f64 / 1024.0,
            total as f64 / 1024.0
        ));
    }
    if let (Some(free), Some(total)) = (v["disk_free_gb"].as_f64(), v["disk_total_gb"].as_f64()) {
        out.push_str(&format!("  Disk:    {free:.1} GB free of {total:.1} GB\n"));
    }
    let models: Vec<&str> = v["models"]
        .as_array()
        .map(|m| m.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    out.push_str(&format!(
        "  Models:  {}\n",
        if models.is_empty() {
            "none (ollama pull qwen2.5:7b-instruct)".to_string()
        } else {
            models.join(", ")
        }
    ));
    let apps: Vec<String> = v["apps"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| {
                    format!(
                        "{} {}",
                        x["name"].as_str().unwrap_or("?"),
                        if x["up"].as_bool() == Some(true) {
                            "up"
                        } else {
                            "down"
                        }
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.push_str(&format!(
        "  Apps:    {}\n",
        if apps.is_empty() {
            "none listed".to_string()
        } else {
            apps.join(" · ")
        }
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_files() {
        assert_eq!(
            parse_loadavg("0.52 0.58 0.59 1/389 12345\n"),
            Some([0.52, 0.58, 0.59])
        );
        assert_eq!(parse_loadavg("junk"), None);
        let mem = "MemTotal:       16303628 kB\nMemFree:         1000000 kB\nMemAvailable:    8151814 kB\n";
        assert_eq!(parse_meminfo(mem), Some((15921, 7960)));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn collects_on_this_machine() {
        let v = collect(
            Path::new("/"),
            vec!["qwen2.5:7b-instruct".into()],
            vec![("tracker".into(), true)],
        );
        assert_eq!(v["models"][0], "qwen2.5:7b-instruct");
        assert_eq!(v["apps"][0]["up"], true);
        if cfg!(target_os = "linux") {
            assert!(v["load"].is_array() && v["mem_total_mb"].as_u64().unwrap() > 0);
            assert!(v["disk_total_gb"].as_f64().unwrap() > 0.0);
        }
    }

    #[test]
    fn status_text() {
        let v = json!({
            "load": [0.5, 0.25, 0.125],
            "mem_total_mb": 16384, "mem_available_mb": 8192,
            "disk_free_gb": 120.5, "disk_total_gb": 476.9,
            "models": ["qwen2.5:7b-instruct"],
            "apps": [{"name": "expense-tracker", "up": true}, {"name": "coffee-site", "up": false}]
        });
        assert_eq!(
            render("100.101.102.103:7341", Some(&v)),
            "Friday server (100.101.102.103:7341): online\n\
             \x20 Load:    0.50 0.25 0.12\n\
             \x20 Memory:  8.0 GB free of 16.0 GB\n\
             \x20 Disk:    120.5 GB free of 476.9 GB\n\
             \x20 Models:  qwen2.5:7b-instruct\n\
             \x20 Apps:    expense-tracker up · coffee-site down\n"
        );
        assert_eq!(render("h:1", None), "Friday server (h:1): offline\n");
        let empty = render("h:1", Some(&json!({"models": [], "apps": []})));
        assert!(empty.contains("none (ollama pull") && empty.contains("none listed"));
    }
}
