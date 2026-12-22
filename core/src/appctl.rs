// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Running your apps (T62): start, stop and restart the commands from
//! `apps.txt` through the runner (timeout, process-group kill, `task.log`),
//! write each one to the audit log, and answer "is it up?" with an HTTP
//! check of the app's address.
//!
//! The commands run on the machine where `fridayd` runs, so on the Arch
//! server they are the server's own `apps.txt`. They come from your own
//! file, never from a request, and run with `sh -c`.

use crate::apps::{self, App};
use crate::audit::{AuditLog, Entry};
use crate::http;
use crate::runner::{self, Outcome, RunSpec};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// How commands run: where their logs go, how long they may take, how long
/// to wait for an app to come up.
#[derive(Debug, Clone)]
pub struct Ctl {
    /// Each app logs to `<work_root>/<name>/task.log`.
    pub work_root: PathBuf,
    pub audit_dir: Option<PathBuf>,
    /// Limit for one command.
    pub timeout: Duration,
    /// How long an app gets to answer after `start`.
    pub wait: Duration,
    pub poll: Duration,
}

impl Ctl {
    pub fn standard() -> Ctl {
        Ctl {
            work_root: crate::tasks::default_db_path().with_file_name("apps"),
            audit_dir: Some(crate::audit::default_dir()),
            timeout: Duration::from_secs(300),
            wait: Duration::from_secs(60),
            poll: Duration::from_millis(500),
        }
    }
}

/// Splits `http://host[:port][/path]`; the port defaults to 80.
pub fn parse_address(url: &str) -> Option<(String, u16, String)> {
    let rest = url.trim().strip_prefix("http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (hostport, 80),
    };
    (!host.is_empty()).then(|| (host.to_string(), port, path))
}

/// Is the app answering? Any HTTP reply below 500 counts as up (a login
/// page or a 404 still means the app is alive).
pub fn is_up(app: &App) -> bool {
    let Some((host, port, path)) = parse_address(&app.url) else {
        return false;
    };
    http::request(&host, port, "GET", &path, &[], None, Duration::from_secs(3))
        .is_ok_and(|r| r.status < 500)
}

fn audit(ctl: &Ctl, action: &str, detail: String) {
    if let Some(dir) = &ctl.audit_dir {
        let _ = AuditLog::new(dir.clone(), Vec::new()).record(Entry {
            ts: crate::limits::now(),
            task_id: None,
            actor: "you".into(),
            action: action.into(),
            detail,
        });
    }
}

/// Runs one program through the runner (timeout, whole-tree kill, log in
/// `work_root/<name>`) and records it in the audit log.
pub fn exec(
    ctl: &Ctl,
    name: &str,
    what: &str,
    program: &str,
    args: Vec<String>,
) -> Result<(), String> {
    let spec = RunSpec {
        program: PathBuf::from(program),
        args,
        work_dir: ctl.work_root.join(name),
    };
    let outcome = runner::run_with(&spec, ctl.timeout, &AtomicBool::new(false))
        .map_err(|e| format!("could not run {what} for {name}: {e}"))?;
    let result = match outcome {
        Outcome::Exited { success: true, .. } => Ok(()),
        Outcome::Exited { code, .. } => Err(format!(
            "{what} for {name} failed (exit code {}); see {}/{}",
            code.map_or("none".into(), |c| c.to_string()),
            spec.work_dir.display(),
            runner::LOG_FILE
        )),
        Outcome::TimedOut => Err(format!(
            "{what} for {name} took longer than {} s and was stopped",
            ctl.timeout.as_secs()
        )),
        Outcome::Cancelled => Err(format!("{what} for {name} was cancelled")),
    };
    audit(
        ctl,
        &format!("app_{}", what.replace(' ', "_")),
        format!(
            "{name}: {}",
            result.as_ref().map_or_else(|e| e.clone(), |_| "ok".into())
        ),
    );
    result
}

fn shell(ctl: &Ctl, app: &App, what: &str, command: &str) -> Result<(), String> {
    exec(
        ctl,
        &app.name,
        what,
        "/bin/sh",
        vec!["-c".into(), command.to_string()],
    )
}

fn wait_for(ctl: &Ctl, app: &App, up: bool) -> bool {
    let start = Instant::now();
    loop {
        if is_up(app) == up {
            return true;
        }
        if start.elapsed() >= ctl.wait {
            return false;
        }
        std::thread::sleep(ctl.poll);
    }
}

/// Does `action` on the app and returns one line for you.
pub fn run(ctl: &Ctl, app: &App, action: apps::Action) -> Result<String, String> {
    use apps::Action::*;
    match action {
        Status => Ok(status_line(app)),
        Start | Open => {
            if is_up(app) {
                return Ok(format!("{} is already up at {}.", app.name, app.url));
            }
            start(ctl, app)
        }
        Stop => {
            shell(ctl, app, "stop", &app.stop)?;
            if wait_for(ctl, app, false) {
                Ok(format!("{} is stopped.", app.name))
            } else {
                Err(format!(
                    "{} still answers at {} after stop",
                    app.name, app.url
                ))
            }
        }
        Restart => {
            shell(ctl, app, "stop", &app.stop)?;
            start(ctl, app)
        }
    }
}

fn start(ctl: &Ctl, app: &App) -> Result<String, String> {
    shell(ctl, app, "start", &app.start)?;
    if wait_for(ctl, app, true) {
        Ok(format!("{} is up at {}.", app.name, app.url))
    } else {
        Err(format!(
            "{} was started but does not answer at {} after {} s",
            app.name,
            app.url,
            ctl.wait.as_secs()
        ))
    }
}

pub fn status_line(app: &App) -> String {
    if is_up(app) {
        format!("{} is up at {}.", app.name, app.url)
    } else {
        format!("{} is down ({} does not answer).", app.name, app.url)
    }
}

/// The app and action you mean: `start expense-tracker` with the exact name,
/// or plain words like "open my tracker".
fn pick<'a>(list: &'a [App], args: &[String]) -> Option<(&'a App, apps::Action)> {
    if let [verb, name] = args {
        let action = match verb.as_str() {
            "open" => Some(apps::Action::Open),
            "start" => Some(apps::Action::Start),
            "stop" => Some(apps::Action::Stop),
            "restart" => Some(apps::Action::Restart),
            "status" => Some(apps::Action::Status),
            _ => None,
        };
        if let (Some(action), Some(app)) = (action, list.iter().find(|a| &a.name == name)) {
            return Some((app, action));
        }
    }
    apps::parse_request(list, &args.join(" "))
}

/// `fridayd app start|stop|restart|status [name]`, or a plain request.
/// Returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!(
            "usage: fridayd app start|stop|restart|status <name>   (status alone lists every app)"
        );
        return 2;
    }
    let file = apps::default_file();
    let Ok(text) = std::fs::read_to_string(&file) else {
        eprintln!(
            "No app list yet. Create {} (see docs/SERVER_SETUP.md).",
            file.display()
        );
        return 1;
    };
    let (list, errors) = apps::parse(&text);
    for e in &errors {
        eprintln!("apps.txt: {e}");
    }
    if args == ["status"] {
        for app in &list {
            println!("{}", status_line(app));
        }
        return 0;
    }
    let Some((app, action)) = pick(&list, args) else {
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        eprintln!(
            "No app matches \"{}\". Your apps: {}",
            args.join(" "),
            names.join(", ")
        );
        return 1;
    };
    match run(&Ctl::standard(), app, action) {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(all(test, unix))]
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

    fn ctl(dir: &std::path::Path) -> Ctl {
        Ctl {
            work_root: dir.join("apps"),
            audit_dir: Some(dir.join("audit")),
            timeout: Duration::from_secs(5),
            wait: Duration::from_millis(300),
            poll: Duration::from_millis(20),
        }
    }

    /// A mock app: answers every request with `status`.
    fn mock_app(status: u16) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut s = s;
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let _ = write!(
                    s,
                    "HTTP/1.1 {status} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi"
                );
            }
        });
        port
    }

    fn closed_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn app(port: u16, start: &str, stop: &str) -> App {
        App {
            name: "demo".into(),
            url: format!("http://127.0.0.1:{port}"),
            start: start.into(),
            stop: stop.into(),
            upstream: None,
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(
            parse_address("http://h:81/x"),
            Some(("h".into(), 81, "/x".into()))
        );
        assert_eq!(
            parse_address("http://h"),
            Some(("h".into(), 80, "/".into()))
        );
        assert_eq!(parse_address("https://h"), None);
        assert_eq!(parse_address("http://h:zz"), None);
    }

    #[test]
    fn up_means_any_reply_below_500() {
        assert!(is_up(&app(mock_app(200), "", "")));
        assert!(is_up(&app(mock_app(404), "", "")));
        assert!(!is_up(&app(mock_app(503), "", "")));
        assert!(!is_up(&app(closed_port(), "", "")));
    }

    #[test]
    fn start_runs_the_command_and_checks_the_address() {
        let dir = temp("start");
        let c = ctl(&dir);
        let marker = dir.join("started");
        // Down: the command runs, then the app never answers.
        let down = app(
            closed_port(),
            &format!("touch {}", marker.display()),
            "true",
        );
        let err = run(&c, &down, apps::Action::Start).unwrap_err();
        assert!(err.contains("does not answer"), "{err}");
        assert!(marker.exists());
        // Up after start.
        let a = app(
            mock_app(200),
            &format!("touch {}", marker.display()),
            "true",
        );
        std::fs::remove_file(&marker).unwrap();
        // Already up: the command is not run again.
        assert!(
            run(&c, &a, apps::Action::Start)
                .unwrap()
                .contains("already up")
        );
        assert!(!marker.exists());
        // The audit log has the command.
        let log = AuditLog::new(dir.join("audit"), vec![]).read_all();
        assert!(
            log.iter()
                .any(|e| e.action == "app_start" && e.detail.contains("demo"))
        );
    }

    #[test]
    fn stop_checks_it_went_down() {
        let dir = temp("stop");
        let c = ctl(&dir);
        assert!(run(&c, &app(closed_port(), "true", "true"), apps::Action::Stop).is_ok());
        let err = run(&c, &app(mock_app(200), "true", "true"), apps::Action::Stop).unwrap_err();
        assert!(err.contains("still answers"), "{err}");
    }

    #[test]
    fn restart_stops_then_starts() {
        let dir = temp("restart");
        let c = ctl(&dir);
        let order = dir.join("order");
        let a = app(
            mock_app(200),
            &format!("echo start >> {}", order.display()),
            &format!("echo stop >> {}", order.display()),
        );
        assert!(run(&c, &a, apps::Action::Restart).is_ok());
        assert_eq!(std::fs::read_to_string(order).unwrap(), "stop\nstart\n");
    }

    #[test]
    fn failing_and_hanging_commands_are_reported() {
        let dir = temp("fail");
        let mut c = ctl(&dir);
        let err = run(
            &c,
            &app(closed_port(), "exit 3", "true"),
            apps::Action::Start,
        )
        .unwrap_err();
        assert!(err.contains("exit code 3"), "{err}");
        c.timeout = Duration::from_millis(200);
        let err = run(
            &c,
            &app(closed_port(), "sleep 30", "true"),
            apps::Action::Start,
        )
        .unwrap_err();
        assert!(err.contains("was stopped"), "{err}");
        let log = AuditLog::new(dir.join("audit"), vec![]).read_all();
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn exact_names_and_plain_words_both_work() {
        let named = |name: &str| App {
            name: name.into(),
            ..app(1, "", "")
        };
        let list = [
            named("tracker"),
            named("expense-tracker"),
            named("coffee-site"),
        ];
        let got = |words: &[&str]| {
            let args: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            pick(&list, &args).map(|(a, act)| (a.name.clone(), act))
        };
        use apps::Action::*;
        // Both trackers fit these words, so only the exact name decides.
        assert_eq!(
            got(&["stop", "expense-tracker"]),
            Some(("expense-tracker".into(), Stop))
        );
        assert_eq!(
            got(&["open my coffee site"]),
            Some(("coffee-site".into(), Open))
        );
        assert_eq!(got(&["start", "nothing"]), None);
    }

    #[test]
    fn status_text() {
        let up = app(mock_app(200), "", "");
        assert!(status_line(&up).starts_with("demo is up at http://127.0.0.1:"));
        assert!(status_line(&app(closed_port(), "", "")).contains("is down"));
    }
}
