// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Running your apps (from `apps.txt`, T57): start, stop and restart through
//! the runner (with a time limit, output in a log, each action in the audit
//! log), and "is it up?" by asking the app's address over HTTP.

use crate::apps::{Action, App};
use crate::runner::{self, Outcome, RunSpec};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Longest a start or stop command may take.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);

/// Each app's command output goes to `<apps_dir>/<name>/task.log`.
pub fn default_apps_dir(home: &Path) -> PathBuf {
    home.join("Friday/apps")
}

/// True when the app's address answers with any HTTP status below 500.
pub fn is_up(url: &str, timeout: Duration) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => match p.parse() {
            Ok(p) => (h, p),
            Err(_) => return false,
        },
        None => (authority, 80),
    };
    crate::http::request(host, port, "GET", path, &[], None, timeout)
        .map(|r| r.status < 500)
        .unwrap_or(false)
}

fn run_command(app: &App, command: &str, apps_dir: &Path) -> Result<(), String> {
    let spec = RunSpec {
        program: PathBuf::from("/bin/sh"),
        args: vec!["-c".into(), command.into()],
        work_dir: apps_dir.join(&app.name),
    };
    match runner::run_with(&spec, COMMAND_TIMEOUT, &AtomicBool::new(false)) {
        Ok(o) if o.succeeded() => Ok(()),
        Ok(Outcome::TimedOut) => Err(format!("{} took longer than 2 minutes", app.name)),
        Ok(_) => Err(format!(
            "the command for {} failed; see {}",
            app.name,
            spec.work_dir.join(runner::LOG_FILE).display()
        )),
        Err(e) => Err(format!("could not run the command for {}: {e}", app.name)),
    }
}

/// Does `action` and returns the line to show you. `check` asks whether the
/// app is up (the real one is [`is_up`]; tests pass a fake).
pub fn perform(
    app: &App,
    action: Action,
    apps_dir: &Path,
    check: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    match action {
        Action::Status => Ok(if check(&app.url) {
            format!("{} is up at {}.", app.name, app.url)
        } else {
            format!("{} is not answering at {}.", app.name, app.url)
        }),
        Action::Start => {
            run_command(app, &app.start, apps_dir)?;
            Ok(format!("Started {}.", app.name))
        }
        Action::Stop => {
            run_command(app, &app.stop, apps_dir)?;
            Ok(format!("Stopped {}.", app.name))
        }
        Action::Restart => {
            run_command(app, &app.stop, apps_dir)?;
            run_command(app, &app.start, apps_dir)?;
            Ok(format!("Restarted {}.", app.name))
        }
        Action::Open => {
            if !check(&app.url) {
                run_command(app, &app.start, apps_dir)?;
            }
            Ok(format!("{} is at {}", app.name, app.url))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("friday-appctl-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn app(dir: &Path) -> App {
        let state = dir.join("state");
        App {
            name: "tracker".into(),
            url: "http://127.0.0.1:1/".into(),
            start: format!("echo up > {}", state.display()),
            stop: format!("echo down > {}", state.display()),
            upstream: None,
        }
    }

    fn state(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("state")).unwrap_or_default()
    }

    #[test]
    fn start_stop_restart_run_the_commands() {
        let dir = temp("cmds");
        let a = app(&dir);
        let apps = dir.join("apps");
        assert_eq!(
            perform(&a, Action::Start, &apps, &|_| false).unwrap(),
            "Started tracker."
        );
        assert_eq!(state(&dir), "up\n");
        assert_eq!(
            perform(&a, Action::Stop, &apps, &|_| false).unwrap(),
            "Stopped tracker."
        );
        assert_eq!(state(&dir), "down\n");
        perform(&a, Action::Restart, &apps, &|_| false).unwrap();
        assert_eq!(state(&dir), "up\n");
        assert!(
            apps.join("tracker").join(runner::LOG_FILE).exists(),
            "output is logged"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_starts_only_when_down() {
        let dir = temp("open");
        let a = app(&dir);
        let apps = dir.join("apps");
        perform(&a, Action::Open, &apps, &|_| true).unwrap();
        assert_eq!(state(&dir), "", "already up: not started again");
        let msg = perform(&a, Action::Open, &apps, &|_| false).unwrap();
        assert_eq!(state(&dir), "up\n");
        assert_eq!(msg, "tracker is at http://127.0.0.1:1/");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_are_reported() {
        let dir = temp("fail");
        let mut a = app(&dir);
        a.start = "exit 3".into();
        let err = perform(&a, Action::Start, &dir.join("apps"), &|_| false).unwrap_err();
        assert!(err.starts_with("the command for tracker failed"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_check_against_a_mock_app() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for status in ["200 OK", "503 Service Unavailable"] {
                let (mut c, _) = server.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = c.read(&mut buf);
                let _ = c.write_all(
                    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n").as_bytes(),
                );
            }
        });
        let url = format!("http://127.0.0.1:{port}/health");
        assert!(is_up(&url, Duration::from_secs(5)));
        assert!(!is_up(&url, Duration::from_secs(5)), "5xx is down");
        assert!(!is_up("http://127.0.0.1:1/", Duration::from_millis(300)));
        assert!(!is_up("https://example.com", Duration::from_millis(300)));
    }
}
