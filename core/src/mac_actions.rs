// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Actions on this Mac that the sandboxed app cannot do itself: volume, dark
//! mode, battery, finding files. The local model picks a skill from
//! `ai/skills.json`; [`plan`] turns it into one fixed program with checked
//! arguments. Nothing goes through a shell, and nothing here deletes, sends
//! or installs. For the Trash it only says how you can empty it, and
//! `install_app` goes to [`crate::installer`], which asks you.

use crate::mac_switches::{self, Switch};
use crate::{limits, mac_health, notes, trash, units};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(10);

/// One program to run, and what to say when it worked.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub program: &'static str,
    pub args: Vec<String>,
    pub done: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Run(Run),
    /// `networksetup` needs the Wi-Fi port's name first.
    Wifi(bool),
    /// Brightness, Bluetooth or Focus: your shortcut, or System Settings.
    Switch(Switch),
    Note(String),
    /// Counts what is in the Trash. Emptying it takes your own words.
    OfferTrash,
    /// battery, memory, disk, cpu, network, thermal; empty means all.
    Status(String),
    Find(String),
    Say(String),
}

fn run(program: &'static str, args: &[&str], done: impl Into<String>) -> Plan {
    Plan::Run(Run {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
        done: done.into(),
    })
}

fn script(line: &str, done: impl Into<String>) -> Plan {
    run("/usr/bin/osascript", &["-e", line], done)
}

/// What to do for `skill`. `None`: not an action Core has.
pub fn plan(skill: &str, args: &Value, home: &Path) -> Option<Result<Plan, String>> {
    let text = |name: &str| {
        args[name]
            .as_str()
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty() && t.chars().count() <= 200 && !t.contains(char::is_control))
    };
    let need = |name: &str| text(name).ok_or(format!("I need to know the {name}."));
    let on = args["on"].as_bool();
    Some(match skill {
        "set_volume" => volume(&args["level"]),
        "set_dark_mode" => on.ok_or("On or off?".into()).map(|on| {
            script(
                &format!(
                    "tell application \"System Events\" to tell appearance preferences to set dark mode to {on}"
                ),
                if on { "Dark mode is on." } else { "Dark mode is off." },
            )
        }),
        "set_wifi" => on.ok_or("On or off?".into()).map(Plan::Wifi),
        "set_brightness" => mac_switches::brightness(&args["level"]).map(Plan::Switch),
        "set_bluetooth" => mac_switches::bluetooth(on).map(Plan::Switch),
        "set_focus" => mac_switches::focus(&args["mode"], &args["minutes"]).map(Plan::Switch),
        "note_add" => notes::tidy(args["text"].as_str().unwrap_or_default()).map(Plan::Note),
        "empty_trash" => Ok(Plan::OfferTrash),
        "system_status" => Ok(Plan::Status(text("what").unwrap_or_default())),
        "lock_screen" => Ok(run(
            "/usr/bin/pmset",
            &["displaysleepnow"],
            "Screen off. It locks as set in Lock Screen settings.",
        )),
        "open_settings" => Ok(settings(&text("pane").unwrap_or_default())),
        "open_website" => need("site").and_then(|s| website(&s)),
        "open_folder" => need("folder").and_then(|f| folder(&f, home)),
        "find_file" => need("name").map(Plan::Find),
        "media_play" => need("query").map(|q| {
            run(
                "/usr/bin/open",
                &[&format!("spotify:search:{}", encode(&q))],
                format!("Opened Spotify's results for {q}."),
            )
        }),
        "calculate" => need("expression")
            .and_then(|e| units::calculate(&e).map(|n| Plan::Say(format!("{}.", units::show(n))))),
        "convert" => {
            let value = args["value"].as_f64().ok_or("Convert how much?".to_string());
            value.and_then(|v| {
                let (from, to) = (need("from")?, need("to")?);
                let n = units::convert(v, &from, &to)?;
                Ok(Plan::Say(format!(
                    "{} {from} is {} {to}.",
                    units::show(v),
                    units::show(n)
                )))
            })
        }
        _ => return None,
    })
}

fn volume(level: &Value) -> Result<Plan, String> {
    // The model writes 40 or "40".
    let number = level
        .as_f64()
        .or_else(|| level.as_str().and_then(|s| s.parse().ok()));
    if let Some(n) = number {
        if !(0.0..=100.0).contains(&n) {
            return Err("Volume goes from 0 to 100.".into());
        }
        let n = n.round() as u8;
        return Ok(script(
            &format!("set volume output volume {n} without output muted"),
            format!("Volume is at {n}."),
        ));
    }
    let step = |sign: &str, done: &str| {
        script(
            &format!(
                "set volume output volume ((output volume of (get volume settings)) {sign} 10)"
            ),
            done,
        )
    };
    match level.as_str() {
        Some("up") => Ok(step("+", "Volume up.")),
        Some("down") => Ok(step("-", "Volume down.")),
        Some("mute") => Ok(script("set volume with output muted", "Muted.")),
        Some("unmute") => Ok(script(
            "set volume without output muted",
            "Sound is back on.",
        )),
        _ => Err("What volume, from 0 to 100?".into()),
    }
}

/// The program and arguments that open a System Settings pane.
pub fn open_pane(pane: &str) -> Option<Run> {
    match settings(pane) {
        Plan::Run(run) => Some(run),
        _ => None,
    }
}

fn settings(pane: &str) -> Plan {
    let name = pane.to_lowercase().replace([' ', '-', '_'], "");
    let id = match name.as_str() {
        "wifi" => "com.apple.wifi-settings-extension",
        "bluetooth" => "com.apple.BluetoothSettings",
        "display" | "displays" => "com.apple.Displays-Settings.extension",
        "focus" => "com.apple.Focus-Settings.extension",
        "battery" => "com.apple.Battery-Settings.extension",
        "sound" => "com.apple.Sound-Settings.extension",
        "notifications" => "com.apple.Notifications-Settings.extension",
        "privacy" | "privacy&security" | "security" => {
            "com.apple.settings.PrivacySecurity.extension"
        }
        "keyboard" => "com.apple.Keyboard-Settings.extension",
        "general" => "com.apple.systempreferences.GeneralSettings",
        "appearance" => "com.apple.Appearance-Settings.extension",
        _ => {
            return run(
                "/usr/bin/open",
                &["-b", "com.apple.systempreferences"],
                "Opened System Settings.",
            );
        }
    };
    run(
        "/usr/bin/open",
        &[&format!("x-apple.systempreferences:{id}")],
        format!("Opened {pane} settings."),
    )
}

fn website(site: &str) -> Result<Plan, String> {
    let lower = site.to_lowercase();
    let address = lower
        .strip_prefix("https://")
        .or(lower.strip_prefix("http://"))
        .unwrap_or(&lower)
        .trim_end_matches('/');
    let host_and_path = match address {
        "youtube" => "youtube.com",
        "google" => "google.com",
        "github" => "github.com",
        "wikipedia" => "wikipedia.org",
        "reddit" => "reddit.com",
        "stackoverflow" | "stack overflow" => "stackoverflow.com",
        "gmail" => "mail.google.com",
        "chatgpt" => "chatgpt.com",
        "claude" => "claude.ai",
        "linkedin" => "linkedin.com",
        "amazon" => "amazon.in",
        "netflix" => "netflix.com",
        other => other,
    };
    let host = host_and_path.split('/').next().unwrap_or_default();
    let labels: Vec<&str> = host.split('.').collect();
    let fine = labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && host_and_path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "./-_~%?=&+".contains(c));
    if !fine {
        return Err(format!(
            "I need the full address for {site}, like example.com."
        ));
    }
    if ["instagram.com", "snapchat.com"]
        .iter()
        .any(|b| host == *b || host.ends_with(&format!(".{b}")))
    {
        return Err(format!("{host} is blocked."));
    }
    // Paths can be case-sensitive, so take yours as you gave it.
    let start = site.to_lowercase().find(host_and_path);
    let exact = start.and_then(|i| site.get(i..i + host_and_path.len()));
    Ok(run(
        "/usr/bin/open",
        &[&format!("https://{}", exact.unwrap_or(host_and_path))],
        format!("Opened {host}."),
    ))
}

fn folder(name: &str, home: &Path) -> Result<Plan, String> {
    let plain = name.to_lowercase();
    let plain = plain
        .trim_start_matches("my ")
        .trim_start_matches("the ")
        .trim_end_matches(" folder")
        .trim();
    let known = match plain {
        "home" => Some(home.to_path_buf()),
        "applications" | "apps" => Some(PathBuf::from("/Applications")),
        "downloads" => Some(home.join("Downloads")),
        "desktop" => Some(home.join("Desktop")),
        "documents" => Some(home.join("Documents")),
        "pictures" | "photos" => Some(home.join("Pictures")),
        "music" => Some(home.join("Music")),
        "movies" | "videos" => Some(home.join("Movies")),
        _ => None,
    };
    // Otherwise a folder with exactly this name in the usual places.
    let found = known.or_else(|| {
        ["Projects", "Desktop", "Documents", "Downloads", "."]
            .iter()
            .filter_map(|place| std::fs::read_dir(home.join(place)).ok())
            .flat_map(|entries| entries.flatten())
            .find(|e| e.file_name().to_string_lossy().to_lowercase() == plain && e.path().is_dir())
            .map(|e| e.path())
    });
    let path = found.ok_or(format!("I cannot find a folder called {name}."))?;
    Ok(run(
        "/usr/bin/open",
        &[&path.display().to_string()],
        format!(
            "Opened {}.",
            path.file_name()
                .map_or("your home folder".into(), |n| n.to_string_lossy())
        ),
    ))
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `networksetup -listallhardwareports` → the Wi-Fi port, e.g. `en0`.
pub fn wifi_port(listing: &str) -> Option<&str> {
    let mut lines = listing.lines();
    lines.find(|l| l.trim() == "Hardware Port: Wi-Fi")?;
    lines.next()?.trim().strip_prefix("Device: ")
}

/// `pmset -g batt` → "84%, charging".
pub fn battery(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains('%'))?;
    let percent = line.split('%').next()?.split_whitespace().last()?;
    let state = line.split(';').nth(1)?.trim();
    Some(format!("{percent}%, {state}"))
}

/// Reads the Mac. `read` runs a program and returns its output.
pub fn status(what: &str, home: &Path, read: &dyn Fn(&str, &[&str]) -> Option<String>) -> String {
    let wants = |name: &str| what.is_empty() || what == "all" || what == name;
    let mut lines = Vec::new();
    if wants("battery")
        && let Some(b) = read("/usr/bin/pmset", &["-g", "batt"]).and_then(|t| battery(&t))
    {
        lines.push(format!("Battery: {b}."));
    }
    if wants("memory")
        && let Some(free) = read("/usr/bin/memory_pressure", &["-Q"])
            .and_then(|t| Some(t.rsplit_once(": ")?.1.trim().to_string()))
    {
        lines.push(format!("Memory: {free} free."));
    }
    if wants("disk")
        && let Some((free, total)) = crate::server_info::disk_gb(home)
    {
        lines.push(format!("Disk: {free:.0} GB free of {total:.0} GB."));
    }
    if wants("cpu")
        && let Some(load) = read("/usr/sbin/sysctl", &["-n", "vm.loadavg"])
            .and_then(|t| t.split_whitespace().nth(1)?.parse::<f64>().ok())
    {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        lines.push(format!("Processor: load {load:.1} on {cores} cores."));
    }
    if wants("network") {
        lines.extend(mac_health::network(read));
    }
    if wants("thermal") {
        lines.extend(mac_health::heat(read));
    }
    if lines.is_empty() {
        return "I cannot read that on this Mac.".into();
    }
    lines.join("\n")
}

/// The best few matches, shortest path first, with `~` for your home folder.
pub fn matches(listing: &str, name: &str, home: &Path) -> String {
    let mut paths: Vec<&str> = listing
        .lines()
        .filter(|p| !p.contains("/Library/") && !p.contains("/node_modules/") && !p.contains("/."))
        .collect();
    paths.sort_by_key(|p| p.len());
    if paths.is_empty() {
        return format!("I found no file called {name}.");
    }
    let home = home.display().to_string();
    let shown: Vec<String> = paths
        .iter()
        .take(5)
        .map(|p| format!("• {}", p.replacen(&home, "~", 1)))
        .collect();
    let more = paths.len().saturating_sub(shown.len());
    let tail = if more > 0 {
        format!("\nand {more} more")
    } else {
        String::new()
    };
    format!(
        "Found {}.\n{}{tail}",
        if paths.len() == 1 {
            "it".into()
        } else {
            format!("{} files", paths.len())
        },
        shown.join("\n")
    )
}

/// Does it, and returns the line for you. `None`: not an action Core has.
pub fn perform(skill: &str, args: &Value) -> Option<Result<String, String>> {
    if skill == crate::agent_prompt::SKILL {
        return Some(crate::agent_prompt::perform(args));
    }
    if skill == crate::answer::SKILL {
        return Some(crate::answer::perform(args));
    }
    if skill == crate::terminal::SKILL {
        return Some(crate::terminal::perform(args));
    }
    if skill == crate::project_status::SKILL {
        return Some(crate::project_status::perform(args));
    }
    if let Some(result) = crate::priorities::perform(skill, args) {
        return Some(result);
    }
    if skill == "install_app" {
        return Some(crate::installer::request(args, None));
    }
    if let Some(result) = crate::core_skills::perform(skill, args) {
        return Some(result);
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let read = |program: &str, args: &[&str]| {
        crate::models::run_with_timeout(Path::new(program), args, LIMIT)
    };
    let act = |r: Run| {
        let args: Vec<&str> = r.args.iter().map(String::as_str).collect();
        read(r.program, &args)
            .map(|_| r.done)
            .ok_or("macOS did not allow that, or it failed.".to_string())
    };
    let result = match plan(skill, args, &home)? {
        Err(e) => Err(e),
        Ok(Plan::Say(text)) => Ok(text),
        Ok(Plan::Run(r)) => act(r),
        Ok(Plan::Switch(s)) => mac_switches::flip(&s, &std::env::temp_dir(), &read),
        Ok(Plan::Note(line)) => {
            notes::add(&notes::file(&home), &line, &notes::stamp(limits::now()))
        }
        Ok(Plan::OfferTrash) => trash::offer(),
        Ok(Plan::Status(what)) => Ok(status(&what, &home, &read)),
        Ok(Plan::Find(name)) => {
            let name = name.trim_start_matches('-');
            read(
                "/usr/bin/mdfind",
                &["-onlyin", &home.display().to_string(), "-name", name],
            )
            .map(|out| matches(&out, name, &home))
            .ok_or("The search did not work.".into())
        }
        Ok(Plan::Wifi(on)) => {
            let ports = read("/usr/sbin/networksetup", &["-listallhardwareports"]);
            match ports.as_deref().and_then(wifi_port) {
                Some(port) => act(Run {
                    program: "/usr/sbin/networksetup",
                    args: vec![
                        "-setairportpower".into(),
                        port.into(),
                        if on { "on" } else { "off" }.into(),
                    ],
                    done: format!("Wi-Fi is {}.", if on { "on" } else { "off" }),
                }),
                None => Err("I cannot find this Mac's Wi-Fi.".into()),
            }
        }
    };
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args_of(skill: &str, args: Value) -> Vec<String> {
        match plan(skill, &args, Path::new("/Users/me")) {
            Some(Ok(Plan::Run(r))) => r.args,
            other => panic!("{skill}: {other:?}"),
        }
    }

    fn refused(skill: &str, args: Value) -> String {
        match plan(skill, &args, Path::new("/Users/me")) {
            Some(Err(e)) => e,
            other => panic!("{skill}: {other:?}"),
        }
    }

    #[test]
    fn volume_takes_numbers_and_words_only() {
        assert!(args_of("set_volume", json!({"level": 40}))[1].contains("volume 40 "));
        assert!(args_of("set_volume", json!({"level": "40"}))[1].contains("volume 40 "));
        assert!(args_of("set_volume", json!({"level": "up"}))[1].contains("+ 10"));
        refused("set_volume", json!({"level": 140}));
        // Words from the model never reach the script.
        refused(
            "set_volume",
            json!({"level": "1\" & (do shell script \"x\")"}),
        );
        refused("set_volume", json!({}));
    }

    #[test]
    fn websites_are_real_addresses_and_never_blocked_ones() {
        assert_eq!(
            args_of("open_website", json!({"site": "YouTube"})),
            ["https://youtube.com"]
        );
        assert_eq!(
            args_of(
                "open_website",
                json!({"site": "https://github.com/Me/Repo"})
            ),
            ["https://github.com/Me/Repo"]
        );
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "-a Calculator",
            "some shop",
            "a..b",
            "user@host.com",
        ] {
            assert!(
                refused("open_website", json!({"site": bad})).contains("full address"),
                "{bad}"
            );
        }
        for blocked in ["instagram.com", "www.instagram.com/x", "snapchat.com"] {
            assert!(refused("open_website", json!({"site": blocked})).contains("blocked"));
        }
    }

    #[test]
    fn folders_are_looked_up_not_built_from_words() {
        assert_eq!(
            args_of("open_folder", json!({"folder": "my Downloads folder"})),
            ["/Users/me/Downloads"]
        );
        assert!(refused("open_folder", json!({"folder": "../../etc"})).contains("cannot find"));
    }

    #[test]
    fn songs_are_encoded_into_the_spotify_address() {
        assert_eq!(
            args_of("media_play", json!({"query": "lofi & beats"})),
            ["spotify:search:lofi%20%26%20beats"]
        );
    }

    #[test]
    fn answers_without_running_anything() {
        let say = |skill, args| match plan(skill, &args, Path::new("/")) {
            Some(Ok(Plan::Say(t))) => t,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            say("calculate", json!({"expression": "18% of 2450"})),
            "441."
        );
        assert_eq!(
            say("convert", json!({"value": 26, "from": "miles", "to": "km"})),
            "26 miles is 41.84 km."
        );
        assert!(
            refused(
                "convert",
                json!({"value": 40, "from": "dollars", "to": "rupees"})
            )
            .contains("rates")
        );
        // Whatever the model adds, this only counts.
        assert_eq!(
            plan(
                "empty_trash",
                &json!({"confirm": trash::SENTENCE}),
                Path::new("/")
            ),
            Some(Ok(Plan::OfferTrash))
        );
        assert_eq!(plan("trash.empty", &json!({}), Path::new("/")), None);
    }

    #[test]
    fn reads_what_macos_prints() {
        let ports = "\nHardware Port: Ethernet\nDevice: en3\n\nHardware Port: Wi-Fi\nDevice: en0\n";
        assert_eq!(wifi_port(ports), Some("en0"));
        let batt = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t84%; charging; 0:40 remaining present: true\n";
        assert_eq!(battery(batt).as_deref(), Some("84%, charging"));
        let text = status("battery", Path::new("/"), &|_, _| Some(batt.into()));
        assert_eq!(text, "Battery: 84%, charging.");
        assert!(status("battery", Path::new("/"), &|_, _| None).contains("cannot read"));
        let list =
            "/Users/me/Library/a.pdf\n/Users/me/Documents/lab report.pdf\n/Users/me/x/.git/lab\n";
        assert_eq!(
            matches(list, "lab", Path::new("/Users/me")),
            "Found it.\n• ~/Documents/lab report.pdf"
        );
        assert!(matches("", "lab", Path::new("/")).contains("no file"));
    }
}
