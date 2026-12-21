// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd server ...`: how the Mac looks after the Arch server.
//! `status` (T63) reports whether it is online, its load, free memory and
//! disk, the Ollama models and which of your apps answer. `caddy` (T64) and
//! `deploy` (T65) live in their own modules; this file is the front door.
//!
//! The machine's numbers come from one fixed read-only shell script, run on
//! the server over Tailscale SSH (or here with `--local`). Anything the
//! machine cannot tell (macOS has no `/proc`) shows as "unknown".

use crate::appctl;
use crate::apps::{self, App};
use std::path::PathBuf;
use std::time::Duration;

/// Fixed, read-only. Prints `== section` headers, then the raw lines.
pub const PROBE_SCRIPT: &str = "echo '== load'; cat /proc/loadavg 2>/dev/null || sysctl -n vm.loadavg 2>/dev/null; \
echo '== mem'; grep -E '^(MemTotal|MemAvailable):' /proc/meminfo 2>/dev/null; \
echo '== disk'; df -Pk / 2>/dev/null | tail -n 1; \
echo '== ollama'; curl -s -m 3 http://127.0.0.1:11434/api/tags 2>/dev/null; echo; \
echo '== end'";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub load: Option<(f64, f64, f64)>,
    /// Kilobytes: (available, total).
    pub memory_kb: Option<(u64, u64)>,
    /// Kilobytes: (available, total) and the percent used.
    pub disk_kb: Option<(u64, u64, u32)>,
    /// `None` when Ollama could not be asked.
    pub models: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Online {
    Yes,
    /// The API answers but the machine could not be read over SSH.
    ApiOnly(String),
    No(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub target: String,
    pub online: Online,
    pub facts: Facts,
    /// `None` when the server is offline, so nothing was checked.
    pub apps: Option<Vec<(String, bool)>>,
}

/// Reads the probe output.
pub fn parse_probe(text: &str) -> Facts {
    let mut facts = Facts::default();
    let mut body: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("== ") {
            body.push((name.trim(), Vec::new()));
        } else if let Some((_, lines)) = body.last_mut() {
            lines.push(line);
        }
    }
    for (name, lines) in body {
        let joined = lines.join("\n");
        match name {
            "load" => {
                let nums: Vec<f64> = joined
                    .split(|c: char| c.is_whitespace() || c == '{' || c == '}')
                    .filter_map(|w| w.parse().ok())
                    .collect();
                if nums.len() >= 3 {
                    facts.load = Some((nums[0], nums[1], nums[2]));
                }
            }
            "mem" => {
                let get = |key: &str| {
                    lines.iter().find_map(|l| {
                        let rest = l.strip_prefix(key)?.strip_prefix(':')?;
                        rest.split_whitespace().next()?.parse::<u64>().ok()
                    })
                };
                if let (Some(avail), Some(total)) = (get("MemAvailable"), get("MemTotal")) {
                    facts.memory_kb = Some((avail, total));
                }
            }
            "disk" => {
                // Filesystem 1024-blocks Used Available Capacity Mounted
                let f: Vec<&str> = joined.split_whitespace().collect();
                if f.len() >= 5
                    && let (Ok(total), Ok(avail)) = (f[1].parse(), f[3].parse())
                {
                    let pct = f[4].trim_end_matches('%').parse().unwrap_or(0);
                    facts.disk_kb = Some((avail, total, pct));
                }
            }
            "ollama" => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(joined.trim())
                    && let Some(list) = v["models"].as_array()
                {
                    facts.models = Some(
                        list.iter()
                            .filter_map(|m| m["name"].as_str().map(String::from))
                            .collect(),
                    );
                }
            }
            _ => {}
        }
    }
    facts
}

/// Builds the report. `probe` runs the script (and returns its output);
/// `api_reachable` is the fallback "does it answer at all"; `is_up` checks one app.
pub fn collect(
    target: &str,
    probe: &dyn Fn(&str) -> Option<String>,
    api_reachable: &dyn Fn() -> bool,
    list: &[App],
    is_up: &dyn Fn(&App) -> bool,
) -> Report {
    let (online, facts) = match probe(PROBE_SCRIPT) {
        Some(out) => (Online::Yes, parse_probe(&out)),
        None if api_reachable() => (
            Online::ApiOnly("could not read its load, memory and disk over SSH".into()),
            Facts::default(),
        ),
        None => (
            Online::No("no answer over SSH or from its Friday API".into()),
            Facts::default(),
        ),
    };
    let apps = (!matches!(online, Online::No(_)))
        .then(|| list.iter().map(|a| (a.name.clone(), is_up(a))).collect());
    Report {
        target: target.into(),
        online,
        facts,
        apps,
    }
}

fn gb(kb: u64) -> String {
    format!("{:.1} GB", kb as f64 / 1024.0 / 1024.0)
}

/// The text you read.
pub fn render(r: &Report) -> String {
    let mut out = String::new();
    match &r.online {
        Online::Yes => out.push_str(&format!("Friday server: online ({})\n", r.target)),
        Online::ApiOnly(why) => out.push_str(&format!(
            "Friday server: online ({}), but {why}\n",
            r.target
        )),
        Online::No(why) => {
            out.push_str(&format!(
                "Friday server: OFFLINE ({}): {why}.\nIs the laptop on and signed in to Tailscale? Try: tailscale status\n",
                r.target
            ));
            return out;
        }
    }
    let f = &r.facts;
    out.push_str(&match f.load {
        Some((a, b, c)) => format!("Load: {a:.2} {b:.2} {c:.2} (1, 5, 15 min)\n"),
        None => "Load: unknown\n".into(),
    });
    out.push_str(&match f.memory_kb {
        Some((avail, total)) => format!("Memory: {} free of {}\n", gb(avail), gb(total)),
        None => "Memory: unknown\n".into(),
    });
    out.push_str(&match f.disk_kb {
        Some((avail, total, pct)) => {
            format!("Disk: {} free of {} ({pct}% used)\n", gb(avail), gb(total))
        }
        None => "Disk: unknown\n".into(),
    });
    out.push_str(&match &f.models {
        Some(m) if m.is_empty() => "Ollama: running, no models yet\n".into(),
        Some(m) => format!("Ollama: {}\n", m.join(", ")),
        None => "Ollama: not answering\n".into(),
    });
    match &r.apps {
        Some(apps) if apps.is_empty() => out.push_str("Apps: none listed in apps.txt\n"),
        Some(apps) => {
            out.push_str("Apps:\n");
            for (name, up) in apps {
                out.push_str(&format!("  {name}: {}\n", if *up { "up" } else { "down" }));
            }
        }
        None => {}
    }
    out
}

/// A value that is safe as an `ssh` destination: no spaces, no leading `-`,
/// only the characters of a host name, address or `user@host`.
pub fn safe_ssh_target(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 255
        && !t.starts_with('-')
        && t.matches('@').count() <= 1
        && !t.starts_with('@')
        && !t.ends_with('@')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'))
}

/// Where the server is, from `FRIDAY_SERVER` or `server.txt`.
pub fn configured_url() -> Option<String> {
    std::env::var("FRIDAY_SERVER")
        .ok()
        .or_else(|| std::fs::read_to_string(crate::remote::default_file()).ok())
        .map(|s| s.trim().to_string())
}

/// The SSH destination: `FRIDAY_SERVER_SSH` (e.g. `dhruv@arch-laptop`) or the
/// server's host from its URL.
pub fn ssh_target(url: &str) -> Result<String, String> {
    let target = match std::env::var("FRIDAY_SERVER_SSH") {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => crate::remote::parse_url(url)
            .map(|(h, _)| h)
            .ok_or("server.txt must hold the server address, like http://100.101.102.103:7341")?,
    };
    if safe_ssh_target(&target) {
        Ok(target)
    } else {
        Err(format!("\"{target}\" is not a safe SSH destination"))
    }
}

/// Where the `ssh` program lives, if installed.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    crate::agents::Environment::from_system()
        .bin_dirs
        .into_iter()
        .chain(["/usr/bin", "/bin", "/usr/local/bin"].map(PathBuf::from))
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Runs the script on the server over SSH. Never prompts (BatchMode).
fn ssh_probe(target: &str, script: &str) -> Option<String> {
    let ssh = find_tool("ssh")?;
    crate::models::run_with_timeout(
        &ssh,
        &[
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=5",
            "--",
            target,
            script,
        ],
        Duration::from_secs(15),
    )
}

fn local_probe(script: &str) -> Option<String> {
    crate::models::run_with_timeout(
        std::path::Path::new("/bin/sh"),
        &["-c", script],
        Duration::from_secs(15),
    )
}

/// `fridayd server status|caddy|deploy`. Returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("deploy") => crate::deploy::cli(&args[1..]),
        Some("caddy") => crate::caddy::cli(&args[1..]),
        Some("status") => status_cli(args.iter().any(|a| a == "--local")),
        _ => {
            eprintln!(
                "usage: fridayd server status [--local] | caddy [--ip <addr>] [--write <file>] | deploy <folder> --port <p>"
            );
            2
        }
    }
}

fn status_cli(local: bool) -> i32 {
    let list = std::fs::read_to_string(apps::default_file())
        .map(|t| apps::parse(&t).0)
        .unwrap_or_default();
    let report = if local {
        collect(
            "this machine",
            &local_probe,
            &|| true,
            &list,
            &appctl::is_up,
        )
    } else {
        let Some(url) = configured_url() else {
            eprintln!(
                "No Friday server set up. Put its address in {} (like http://100.101.102.103:7341).",
                crate::remote::default_file().display()
            );
            return 1;
        };
        let target = match ssh_target(&url) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let api = crate::remote::parse_url(&url);
        let reachable = move || {
            api.as_ref().is_some_and(|(h, p)| {
                crate::http::request(h, *p, "GET", "/status", &[], None, Duration::from_secs(5))
                    .is_ok()
            })
        };
        collect(
            &target,
            &|s| ssh_probe(&target, s),
            &reachable,
            &list,
            &appctl::is_up,
        )
    };
    print!("{}", render(&report));
    i32::from(matches!(report.online, Online::No(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: &str = "== load
0.52 0.40 0.30 1/345 6789
== mem
MemTotal:       16384000 kB
MemAvailable:    5242880 kB
== disk
/dev/nvme0n1p2 241000000 120500000 120500000 50% /
== ollama
{\"models\":[{\"name\":\"qwen2.5:7b-instruct\"},{\"name\":\"friday-4b\"}]}

== end
";

    fn apps_list() -> Vec<App> {
        apps::parse("a-one | http://h:1 | up | down\nb-two | http://h:2 | up | down").0
    }

    #[test]
    fn parses_a_linux_probe() {
        let f = parse_probe(LINUX);
        assert_eq!(f.load, Some((0.52, 0.40, 0.30)));
        assert_eq!(f.memory_kb, Some((5_242_880, 16_384_000)));
        assert_eq!(f.disk_kb, Some((120_500_000, 241_000_000, 50)));
        assert_eq!(
            f.models,
            Some(vec!["qwen2.5:7b-instruct".into(), "friday-4b".into()])
        );
    }

    #[test]
    fn a_machine_without_proc_degrades_to_unknown() {
        let f = parse_probe(
            "== load\n{ 1.50 1.20 1.00 }\n== mem\n== disk\n/dev/disk3s1 488245288 100 200000000 3% /\n== ollama\n\n== end\n",
        );
        assert_eq!(f.load, Some((1.5, 1.2, 1.0)));
        assert_eq!(f.memory_kb, None);
        assert_eq!(f.models, None);
        assert!(f.disk_kb.is_some());
        assert_eq!(parse_probe("garbage"), Facts::default());
    }

    #[test]
    fn online_text() {
        let r = collect(
            "100.101.102.103",
            &|_| Some(LINUX.to_string()),
            &|| true,
            &apps_list(),
            &|a| a.name == "a-one",
        );
        assert_eq!(
            render(&r),
            "Friday server: online (100.101.102.103)
Load: 0.52 0.40 0.30 (1, 5, 15 min)
Memory: 5.0 GB free of 15.6 GB
Disk: 114.9 GB free of 229.8 GB (50% used)
Ollama: qwen2.5:7b-instruct, friday-4b
Apps:
  a-one: up
  b-two: down
"
        );
    }

    #[test]
    fn unreachable_server_says_so_and_does_not_panic() {
        let r = collect("arch", &|_| None, &|| false, &apps_list(), &|_| true);
        assert_eq!(r.apps, None);
        let text = render(&r);
        assert!(text.starts_with("Friday server: OFFLINE (arch)"), "{text}");
        assert!(text.contains("tailscale status"));
        // API answers but SSH does not.
        let r = collect("arch", &|_| None, &|| true, &[], &|_| true);
        let text = render(&r);
        assert!(text.contains("online (arch), but could not read"), "{text}");
        assert!(text.contains("Load: unknown") && text.contains("Ollama: not answering"));
        assert!(text.contains("none listed"));
    }

    #[test]
    fn ssh_targets_are_checked() {
        for ok in [
            "100.101.102.103",
            "arch-laptop",
            "dhruv@arch.tail1234.ts.net",
        ] {
            assert!(safe_ssh_target(ok), "{ok}");
        }
        for bad in [
            "",
            "-oProxyCommand=x",
            "a b",
            "a;b",
            "$(x)",
            "a`b`",
            "a@b@c",
            "@h",
            "h@",
            "a\nb",
            "a'b",
        ] {
            assert!(!safe_ssh_target(bad), "{bad:?}");
        }
    }

    /// The real script on this machine (Linux or macOS): must run and give a disk.
    #[cfg(unix)]
    #[test]
    fn the_real_script_runs_here() {
        let out = local_probe(PROBE_SCRIPT).expect("script runs");
        let f = parse_probe(&out);
        assert!(f.disk_kb.is_some(), "{out}");
    }
}
