// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Sending a task to the Friday server (the Arch laptop) over Tailscale:
//! add it, start it, follow its live output, and get the result. Uses the
//! server's API (T32, T60) with its token.

use crate::http;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Where the server is and how to prove it's you.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub token: String,
}

/// `server.txt` next to the task database: one line, e.g.
/// `http://100.101.102.103:7341`. The token is kept in the vault as
/// `vault:friday-server`, never in this file.
pub fn default_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("server.txt")
}

/// Parses `http://host:port`.
pub fn parse_url(url: &str) -> Option<(String, u16)> {
    let rest = url.trim().strip_prefix("http://")?.trim_end_matches('/');
    let (host, port) = rest.rsplit_once(':')?;
    if host.is_empty() || host.contains('/') {
        return None;
    }
    Some((host.to_string(), port.parse().ok()?))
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
        .or_else(|| std::fs::read_to_string(default_file()).ok())
        .map(|s| s.trim().to_string())
}

/// The Friday server from `server.txt` and `vault:friday-server`, if set up.
pub fn configured() -> Option<Server> {
    let (host, port) = parse_url(&configured_url()?)?;
    let token = std::env::var("FRIDAY_SERVER_TOKEN").ok().or_else(|| {
        crate::vault::Vault::new(
            crate::vault::KeychainStore,
            crate::vault::default_names_file(),
        )
        .get("friday-server")
        .ok()
    })?;
    Some(Server { host, port, token })
}

/// The SSH destination: `FRIDAY_SERVER_SSH` (e.g. `dhruv@arch-laptop`) or the
/// server's host from its URL.
pub fn ssh_target(url: &str) -> Result<String, String> {
    let target = match std::env::var("FRIDAY_SERVER_SSH") {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => parse_url(url)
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

/// Links this machine to the server: checks the address and token work,
/// then saves the address in `server_file` and the token in the vault as
/// `vault:friday-server`. Nothing is saved if the server does not answer.
pub fn connect<S: crate::vault::SecretStore>(
    url: &str,
    token: &str,
    server_file: &std::path::Path,
    vault: &crate::vault::Vault<S>,
) -> Result<String, String> {
    let (host, port) = parse_url(url).ok_or("the address must look like http://100.x.y.z:7341")?;
    let token = token.trim();
    if token.len() < 32 {
        return Err(
            "that token is too short; copy all of ~/.local/share/friday/api-token from the server"
                .into(),
        );
    }
    let server = Server {
        host: host.clone(),
        port,
        token: token.into(),
    };
    server
        .call("GET", "/status", None)
        .map_err(|e| format!("not saved: {e}"))?;
    if let Some(dir) = server_file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(server_file, format!("http://{host}:{port}\n")).map_err(|e| e.to_string())?;
    vault
        .set("friday-server", token)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "Connected to the Friday server at {host}:{port}. Try: fridayd server status"
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemoteResult {
    pub task_id: i64,
    pub state: String,
    pub result: Option<String>,
}

const TIMEOUT: Duration = Duration::from_secs(10);

impl Server {
    fn call(&self, method: &str, path: &str, body: Option<&str>) -> Result<Value, String> {
        let auth = format!("Bearer {}", self.token);
        let r = http::request(
            &self.host,
            self.port,
            method,
            path,
            &[("Authorization", &auth)],
            body,
            TIMEOUT,
        )
        .map_err(|e| {
            format!(
                "cannot reach the Friday server at {}:{} ({e})",
                self.host, self.port
            )
        })?;
        let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
        if (200..300).contains(&r.status) {
            Ok(v)
        } else {
            Err(format!(
                "server answered {}: {}",
                r.status,
                v["error"].as_str().unwrap_or(r.body.trim())
            ))
        }
    }

    /// The server's load, memory, disk, models and apps (`fridayd server status`).
    pub fn info(&self) -> Result<Value, String> {
        self.call("GET", "/server", None)
    }

    /// True when the server answers `/status` (used for placement, T58).
    pub fn online(&self) -> bool {
        self.call("GET", "/status", None).is_ok()
    }

    /// Runs `request` on the server, printing its live output, until the task
    /// finishes or `limit` passes (the task keeps running on the server then).
    pub fn run(
        &self,
        request: &str,
        poll: Duration,
        limit: Duration,
        print: &mut dyn FnMut(&str),
    ) -> Result<RemoteResult, String> {
        let body = serde_json::json!({ "request": request }).to_string();
        let task = self.call("POST", "/tasks", Some(&body))?;
        let id = task["id"]
            .as_i64()
            .ok_or("the server did not return a task id")?;
        self.call("POST", &format!("/tasks/{id}/start"), None)?;
        print(&format!("Task {id} is running on the server."));
        let start = Instant::now();
        let mut offset = 0u64;
        let mut partial = String::new();
        loop {
            let log = self.call("GET", &format!("/tasks/{id}/log?from={offset}"), None)?;
            offset = log["next"].as_u64().unwrap_or(offset);
            partial.push_str(log["text"].as_str().unwrap_or(""));
            while let Some(end) = partial.find('\n') {
                let line: String = partial.drain(..=end).collect();
                if let Some(text) = crate::output::live_text(line.trim_end()) {
                    print(&text);
                }
            }
            let t = self.call("GET", &format!("/tasks/{id}"), None)?;
            let state = t["state"].as_str().unwrap_or("").to_string();
            let finished = matches!(state.as_str(), "done" | "failed" | "cancelled");
            if finished || start.elapsed() >= limit {
                if finished
                    && !partial.trim().is_empty()
                    && let Some(text) = crate::output::live_text(partial.trim_end())
                {
                    print(&text);
                }
                if !finished {
                    print(&format!(
                        "Still running on the server; check later with: fridayd task show {id}"
                    ));
                }
                return Ok(RemoteResult {
                    task_id: id,
                    state,
                    result: t["result"].as_str().map(String::from),
                });
            }
            std::thread::sleep(poll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{self, Hooks};
    use crate::tasks::{State, Store};
    use std::sync::{Arc, Mutex};

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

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

    #[test]
    fn urls() {
        assert_eq!(
            parse_url("http://100.101.102.103:7341"),
            Some(("100.101.102.103".into(), 7341))
        );
        assert_eq!(
            parse_url("http://arch-laptop:7341/"),
            Some(("arch-laptop".into(), 7341))
        );
        assert_eq!(parse_url("https://x:1"), None);
        assert_eq!(parse_url("http://x"), None);
        assert_eq!(parse_url("http://x:notaport"), None);
    }

    /// A mock Friday server: the real API, with a fake runner that writes a
    /// log in two steps and then marks the task done.
    fn mock_server(db: PathBuf) -> u16 {
        let listener = api::bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let log: Arc<Mutex<String>> = Arc::default();
        std::thread::spawn(move || {
            let store = Store::open(&db).unwrap();
            let start = |id: i64| -> Result<(), String> {
                let (db, log) = (db.clone(), log.clone());
                std::thread::spawn(move || {
                    let s = Store::open(&db).unwrap();
                    s.transition(id, State::Planning, None, 1).unwrap();
                    s.transition(id, State::Running, None, 1).unwrap();
                    log.lock()
                        .unwrap()
                        .push_str("== friday: starting fake (2 args)\nworking on it\n");
                    std::thread::sleep(Duration::from_millis(150));
                    log.lock().unwrap().push_str("almost there\nSite ready");
                    s.transition(id, State::Checking, None, 2).unwrap();
                    s.transition(id, State::Done, Some("Site ready"), 2)
                        .unwrap();
                });
                Ok(())
            };
            let read_log = |_id: i64, from: u64| {
                let text = log.lock().unwrap().clone();
                let from = (from as usize).min(text.len());
                Some((text[from..].to_string(), text.len() as u64))
            };
            let hooks = Hooks {
                status: &|| serde_json::json!([]),
                start: &start,
                log: &read_log,
                server: &|| serde_json::json!({"models": []}),
            };
            api::serve(&listener, &store, TOKEN, &[], &hooks, &|| 1, None);
        });
        port
    }

    fn temp_db(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("friday-remote-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("core.db")
    }

    #[test]
    fn runs_a_task_on_the_server_and_follows_it() {
        let port = mock_server(temp_db("run"));
        let server = Server {
            host: "127.0.0.1".into(),
            port,
            token: TOKEN.into(),
        };
        assert!(server.online());
        assert!(server.info().unwrap()["models"].is_array());
        let mut lines = Vec::new();
        let r = server
            .run(
                "build a site",
                Duration::from_millis(30),
                Duration::from_secs(10),
                &mut |l| lines.push(l.to_string()),
            )
            .unwrap();
        assert_eq!(r.state, "done");
        assert_eq!(r.result.as_deref(), Some("Site ready"));
        assert_eq!(
            lines,
            vec![
                "Task 1 is running on the server.",
                "working on it",
                "almost there",
                "Site ready"
            ]
        );
    }

    #[test]
    fn connect_saves_only_when_the_server_answers() {
        use crate::vault::{MemoryStore, Vault};
        let port = mock_server(temp_db("connect"));
        let dir = temp_db("connect-mac").with_file_name("");
        let file = dir.join("server.txt");
        let vault = Vault::new(MemoryStore::default(), dir.join("vault-names.txt"));
        let url = format!("http://127.0.0.1:{port}");
        assert!(
            connect(&url, &"x".repeat(32), &file, &vault)
                .unwrap_err()
                .starts_with("not saved")
        );
        assert!(
            !file.exists() && vault.names().is_empty(),
            "nothing saved on failure"
        );
        assert!(
            connect(&url, "short", &file, &vault)
                .unwrap_err()
                .contains("too short")
        );
        assert!(connect("arch-laptop", TOKEN, &file, &vault).is_err());
        let msg = connect(&format!("{url}/"), &format!("{TOKEN}\n"), &file, &vault).unwrap();
        assert!(msg.starts_with("Connected to the Friday server at 127.0.0.1:"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{url}\n"));
        assert_eq!(vault.get("friday-server").unwrap(), TOKEN);
        assert!(
            !std::fs::read_to_string(&file).unwrap().contains(TOKEN),
            "the token is not in server.txt"
        );
    }

    #[test]
    fn wrong_token_and_unreachable_server_fail_clearly() {
        let port = mock_server(temp_db("auth"));
        let bad = Server {
            host: "127.0.0.1".into(),
            port,
            token: "x".repeat(32),
        };
        assert!(!bad.online());
        let err = bad
            .run(
                "x",
                Duration::from_millis(10),
                Duration::from_secs(1),
                &mut |_| {},
            )
            .unwrap_err();
        assert!(err.contains("401"), "{err}");
        let gone = Server {
            host: "127.0.0.1".into(),
            port: 1,
            token: TOKEN.into(),
        };
        assert!(
            gone.run("x", Duration::ZERO, Duration::ZERO, &mut |_| {})
                .unwrap_err()
                .contains("cannot reach")
        );
    }
}
