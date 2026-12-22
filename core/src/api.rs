// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The local API for the Mac app (and later the phone over Tailscale).
//! HTTP on 127.0.0.1 only. Every request needs the token from `api-token`
//! (a file only you can read, which the agent sandbox cannot read), and the
//! `Host` header must be 127.0.0.1 or localhost, so web pages cannot reach
//! it through DNS rebinding.
//!
//! | Method | Path | What |
//! |---|---|---|
//! | GET  | /status | every AI: installed, headless, limit, cost |
//! | GET  | /tasks | all tasks, newest first |
//! | POST | /tasks | `{"request": "..."}` adds a task |
//! | GET  | /tasks/<id> | one task |
//! | POST | /tasks/<id>/cancel | cancel |
//! | GET  | /approvals | what waits for you |
//! | POST | /tasks/<id>/approve, /reject | answer an approval |
//! | GET  | /, /app.js, /logic.js, /style.css | the web dashboard (no data, no token; see `web`) |

use crate::approvals::Gates;
use crate::tasks::{Error as TaskError, Store};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7341;

/// `api-token` next to the task database.
pub fn default_token_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("api-token")
}

/// Reads the token, creating a random one (mode 0600) the first time.
pub fn load_or_create_token(path: &Path) -> std::io::Result<String> {
    if let Ok(t) = std::fs::read_to_string(path) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return Ok(t);
        }
    }
    let mut bytes = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{token}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(token)
}

/// What the API needs from the rest of Friday, so it stays testable.
pub struct Hooks<'a> {
    /// The AI status rows (`GET /status`).
    pub status: &'a dyn Fn() -> Value,
    /// Starts a queued task in the background (`POST /tasks/<id>/start`).
    pub start: &'a dyn Fn(i64) -> Result<(), String>,
    /// A task's output from byte `from` on, and where it ends now
    /// (`GET /tasks/<id>/log?from=N`). `None` when there is no log yet.
    pub log: &'a dyn Fn(i64, u64) -> Option<(String, u64)>,
    /// Load, memory, disk, models and apps (`GET /server`).
    pub server: &'a dyn Fn() -> Value,
}

/// One parsed request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub host: String,
    pub token: Option<String>,
    pub body: String,
}

/// Answers one request. `status` builds the AI status rows on demand.
/// `extra_hosts` are the other `Host` names accepted besides 127.0.0.1 and
/// localhost: with `--tailnet`, the machine's Tailscale address and name.
pub fn handle(
    store: &Store,
    req: &Request,
    token: &str,
    extra_hosts: &[String],
    hooks: &Hooks,
    now: i64,
) -> (u16, Value) {
    if !host_allowed(&req.host, extra_hosts) {
        return (403, json!({"error": "this host name is not allowed"}));
    }
    if !req.token.as_deref().is_some_and(|t| constant_eq(t, token)) {
        return (401, json!({"error": "missing or wrong token"}));
    }
    let (path, query) = req.path.split_once('?').unwrap_or((&req.path, ""));
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let result = match (req.method.as_str(), parts.as_slice()) {
        ("GET", ["status"]) => Ok((200, (hooks.status)())),
        ("GET", ["server"]) => Ok((200, (hooks.server)())),
        ("POST", ["tasks", id, "start"]) => with_id(id, |id| {
            let task = store.get(id)?;
            if task.state != crate::tasks::State::Queued {
                return Ok((
                    409,
                    json!({"error": format!("task {id} is {}, not queued", task.state.as_str())}),
                ));
            }
            Ok(match (hooks.start)(id) {
                Ok(()) => (202, json!({"started": id})),
                Err(e) => (500, json!({"error": e})),
            })
        }),
        ("GET", ["tasks", id, "log"]) => with_id(id, |id| {
            store.get(id)?;
            let from = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("from="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            Ok(match (hooks.log)(id, from) {
                Some((text, next)) => (200, json!({"text": text, "next": next})),
                None => (200, json!({"text": "", "next": from})),
            })
        }),
        ("GET", ["tasks"]) => store.list().map(|t| (200, json!(t))),
        ("POST", ["tasks"]) => {
            let request = serde_json::from_str::<Value>(&req.body)
                .ok()
                .and_then(|v| v["request"].as_str().map(String::from));
            match request {
                Some(r) => store.add(&r, now).map(|t| (201, json!(t))),
                None => Ok((400, json!({"error": "body must be {\"request\": \"...\"}"}))),
            }
        }
        ("GET", ["tasks", id]) => with_id(id, |id| store.get(id).map(|t| (200, json!(t)))),
        ("POST", ["tasks", id, "cancel"]) => {
            with_id(id, |id| store.cancel(id, now).map(|t| (200, json!(t))))
        }
        ("GET", ["approvals"]) => Gates::new(store).and_then(|g| g.pending()).map(|list| {
            let items: Vec<Value> = list
                .iter()
                .map(|a| json!({"task_id": a.task_id, "kind": a.kind, "detail": a.detail}))
                .collect();
            (200, json!(items))
        }),
        ("POST", ["tasks", id, decision @ ("approve" | "reject")]) => with_id(id, |id| {
            let gates = Gates::new(store)?;
            if *decision == "approve" {
                gates.approve(id, now)?;
            } else {
                gates.reject(id, now)?;
            }
            store.get(id).map(|t| (200, json!(t)))
        }),
        _ => Ok((404, json!({"error": "no such endpoint"}))),
    };
    result.unwrap_or_else(|e| match e {
        TaskError::NotFound(id) => (
            404,
            json!({"error": format!("no task {id} (or nothing to answer)")}),
        ),
        TaskError::IllegalMove { .. } | TaskError::EmptyRequest | TaskError::OnlyInApp(_) => {
            (409, json!({"error": e.to_string()}))
        }
        other => (500, json!({"error": other.to_string()})),
    })
}

/// The `Host` rule: 127.0.0.1, localhost, or one of `extra_hosts`.
pub fn host_allowed(host_header: &str, extra_hosts: &[String]) -> bool {
    let host = host_header
        .rsplit_once(':')
        .map_or(host_header, |(h, _)| h)
        .to_ascii_lowercase();
    matches!(host.as_str(), "127.0.0.1" | "localhost") || extra_hosts.contains(&host)
}

fn with_id(
    id: &str,
    f: impl FnOnce(i64) -> Result<(u16, Value), TaskError>,
) -> Result<(u16, Value), TaskError> {
    match id.parse() {
        Ok(id) => f(id),
        Err(_) => Ok((400, json!({"error": "task id must be a number"}))),
    }
}

/// Compares without stopping at the first difference.
fn constant_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Reads one request from a connection (headers up to 16 KB, body up to 64 KB).
pub fn read_request(stream: &mut TcpStream) -> std::io::Result<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let head_end = loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Err(std::io::Error::other("connection closed"));
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if data.len() > 16 * 1024 {
            return Err(std::io::Error::other("headers too large"));
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let path = first.next().unwrap_or("").to_string();
    let mut host = String::new();
    let mut token = None;
    let mut length = 0usize;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "host" => host = v.to_string(),
            "authorization" => token = v.strip_prefix("Bearer ").map(String::from),
            "content-length" => length = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    if length > 64 * 1024 {
        return Err(std::io::Error::other("body too large"));
    }
    let mut body = data[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    body.truncate(length);
    Ok(Request {
        method,
        path,
        host,
        token,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Internal Server Error",
    }
}

/// Binds 127.0.0.1 only (never another address).
pub fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}

/// Tailscale gives every device an address in 100.64.0.0/10.
pub fn is_tailnet_ip(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..=127).contains(&b)
}

/// Parses `tailscale ip -4` output: the first Tailscale address in it.
pub fn parse_tailscale_ip(output: &str) -> Option<std::net::Ipv4Addr> {
    output
        .split_whitespace()
        .filter_map(|w| w.parse().ok())
        .find(|ip| is_tailnet_ip(*ip))
}

/// This machine's Tailscale address, from the `tailscale` CLI (5 s limit).
pub fn tailscale_ipv4() -> Option<std::net::Ipv4Addr> {
    let found = crate::agents::Environment::from_system()
        .bin_dirs
        .into_iter()
        .map(|d| d.join("tailscale"))
        .find(|p| p.is_file())?;
    let out =
        crate::models::run_with_timeout(&found, &["ip", "-4"], std::time::Duration::from_secs(5))?;
    parse_tailscale_ip(&out)
}

/// Binds a Tailscale address only. Anything outside 100.64.0.0/10 is refused,
/// so the API can never end up on your Wi-Fi or the internet.
pub fn bind_tailnet(ip: std::net::Ipv4Addr, port: u16) -> std::io::Result<TcpListener> {
    if !is_tailnet_ip(ip) {
        return Err(std::io::Error::other(format!(
            "{ip} is not a Tailscale address (100.64.0.0/10); refusing to listen on it"
        )));
    }
    TcpListener::bind((ip, port))
}

fn json_response(code: u16, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {code} {}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        reason(code),
        crate::web::COMMON_HEADERS,
        body.len()
    )
    .into_bytes()
}

/// Connections being read at once; more wait in the listener's queue.
const MAX_READERS: usize = 32;

/// Serves requests forever (or `limit` connections in tests). Each connection
/// is read on its own thread, because browsers open spare connections and
/// leave them idle; one of those must not hold up everyone else. Requests are
/// then answered one at a time on this thread, which owns the store.
pub fn serve(
    listener: &TcpListener,
    store: &Store,
    token: &str,
    extra_hosts: &[String],
    hooks: &Hooks,
    now: &dyn Fn() -> i64,
    limit: Option<usize>,
) {
    let (send, requests) = std::sync::mpsc::channel();
    let reading = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        let reading = &reading;
        s.spawn(move || {
            use std::sync::atomic::Ordering::SeqCst;
            for (served, conn) in listener.incoming().enumerate() {
                if limit.is_some_and(|l| served >= l) {
                    break;
                }
                if let Ok(mut stream) = conn {
                    while reading.load(SeqCst) >= MAX_READERS {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    reading.fetch_add(1, SeqCst);
                    let send = send.clone();
                    s.spawn(move || {
                        let request = read_request(&mut stream);
                        reading.fetch_sub(1, SeqCst);
                        let _ = send.send((stream, request));
                    });
                }
                if limit.is_some_and(|l| served + 1 >= l) {
                    break;
                }
            }
        });
        for (mut stream, request) in requests {
            let bytes = match request {
                Ok(req) => crate::web::respond(&req, extra_hosts).unwrap_or_else(|| {
                    let (code, body) = handle(store, &req, token, extra_hosts, hooks, now());
                    json_response(code, &body.to_string())
                }),
                Err(e) => json_response(400, &json!({"error": e.to_string()}).to_string()),
            };
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let _ = stream.write_all(&bytes);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::Action;
    use crate::tasks::State;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    fn req(method: &str, path: &str, body: &str) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            host: "127.0.0.1:7341".into(),
            token: Some(TOKEN.into()),
            body: body.into(),
        }
    }

    fn call(store: &Store, r: Request) -> (u16, Value) {
        let hooks = Hooks {
            status: &|| json!([{"id": "ollama"}]),
            start: &|_| Ok(()),
            log: &|_, from| (from < 5).then(|| ("hello"[from as usize..].to_string(), 5)),
            server: &|| json!({"models": ["m"]}),
        };
        handle(store, &r, TOKEN, &["100.101.102.103".into()], &hooks, 10)
    }

    #[test]
    fn tasks_endpoints() {
        let store = Store::in_memory().unwrap();
        let (code, t) = call(
            &store,
            req("POST", "/tasks", r#"{"request":"fix my code"}"#),
        );
        assert_eq!((code, t["state"].as_str()), (201, Some("queued")));
        assert_eq!(
            call(&store, req("GET", "/tasks", ""))
                .1
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            call(&store, req("GET", "/tasks/1", "")).1["request"],
            "fix my code"
        );
        assert_eq!(
            call(&store, req("POST", "/tasks/1/cancel", "")).1["state"],
            "cancelled"
        );
        assert_eq!(call(&store, req("POST", "/tasks/1/cancel", "")).0, 409);
        assert_eq!(call(&store, req("GET", "/tasks/99", "")).0, 404);
        assert_eq!(call(&store, req("GET", "/tasks/abc", "")).0, 400);
        assert_eq!(call(&store, req("POST", "/tasks", "{}")).0, 400);
        assert_eq!(call(&store, req("GET", "/status", "")).1[0]["id"], "ollama");
        assert_eq!(call(&store, req("GET", "/server", "")).1["models"][0], "m");
        assert_eq!(call(&store, req("DELETE", "/tasks/1", "")).0, 404);
    }

    #[test]
    fn start_and_log_endpoints() {
        let store = Store::in_memory().unwrap();
        call(&store, req("POST", "/tasks", r#"{"request":"x"}"#));
        assert_eq!(call(&store, req("POST", "/tasks/1/start", "")).0, 202);
        let (_, log) = call(&store, req("GET", "/tasks/1/log?from=2", ""));
        assert_eq!(
            (log["text"].as_str(), log["next"].as_u64()),
            (Some("llo"), Some(5))
        );
        let (_, log) = call(&store, req("GET", "/tasks/1/log?from=5", ""));
        assert_eq!(
            (log["text"].as_str(), log["next"].as_u64()),
            (Some(""), Some(5))
        );
        assert_eq!(call(&store, req("GET", "/tasks/9/log", "")).0, 404);
        store.cancel(1, 11).unwrap();
        assert_eq!(call(&store, req("POST", "/tasks/1/start", "")).0, 409);
    }

    #[test]
    fn approve_and_reject() {
        let store = Store::in_memory().unwrap();
        let t = store.add("deploy", 1).unwrap();
        store.transition(t.id, State::Planning, None, 1).unwrap();
        store.transition(t.id, State::Running, None, 1).unwrap();
        Gates::new(&store)
            .unwrap()
            .check(t.id, &Action::Deploy("vercel".into()), 2)
            .unwrap();
        let (_, pending) = call(&store, req("GET", "/approvals", ""));
        assert_eq!(pending[0]["kind"], "deploy");
        let (code, task) = call(&store, req("POST", "/tasks/1/approve", ""));
        assert_eq!((code, task["state"].as_str()), (200, Some("running")));
        assert_eq!(
            call(&store, req("POST", "/tasks/1/reject", "")).0,
            404,
            "nothing pending"
        );
    }

    #[test]
    fn token_and_host_are_required() {
        let store = Store::in_memory().unwrap();
        let mut r = req("GET", "/tasks", "");
        r.token = None;
        assert_eq!(call(&store, r.clone()).0, 401);
        r.token = Some("wrong-token-wrong-token-wrong-tok".into());
        assert_eq!(call(&store, r).0, 401);
        let mut r = req("GET", "/tasks", "");
        r.host = "evil.example.com".into();
        assert_eq!(call(&store, r).0, 403);
        let mut r = req("GET", "/tasks", "");
        r.host = "localhost:7341".into();
        assert_eq!(call(&store, r).0, 200);
    }

    #[test]
    fn tailnet_addresses_and_hosts() {
        use std::net::Ipv4Addr;
        assert!(is_tailnet_ip(Ipv4Addr::new(100, 64, 0, 1)));
        assert!(is_tailnet_ip(Ipv4Addr::new(100, 127, 255, 254)));
        assert!(!is_tailnet_ip(Ipv4Addr::new(100, 128, 0, 1)));
        assert!(!is_tailnet_ip(Ipv4Addr::new(192, 168, 1, 5)));
        assert!(!is_tailnet_ip(Ipv4Addr::new(0, 0, 0, 0)));
        assert_eq!(
            parse_tailscale_ip("100.101.102.103\nfd7a:115c:a1e0::1\n"),
            Some(Ipv4Addr::new(100, 101, 102, 103))
        );
        assert_eq!(parse_tailscale_ip("192.168.1.5\n"), None);
        assert!(bind_tailnet(Ipv4Addr::new(0, 0, 0, 0), 0).is_err());
        assert!(bind_tailnet(Ipv4Addr::new(192, 168, 1, 5), 0).is_err());
        // The Tailscale address is accepted as Host; other names are not.
        let store = Store::in_memory().unwrap();
        let mut r = req("GET", "/tasks", "");
        r.host = "100.101.102.103:7341".into();
        assert_eq!(call(&store, r.clone()).0, 200);
        r.host = "100.101.102.104:7341".into();
        assert_eq!(call(&store, r).0, 403);
    }

    #[test]
    fn token_file_is_private_and_stable() {
        let dir = std::env::temp_dir().join(format!("friday-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("api-token");
        let a = load_or_create_token(&path).unwrap();
        let b = load_or_create_token(&path).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.len(), 48);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_idle_connection_does_not_block_others() {
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            let idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            let start = std::time::Instant::now();
            let t = Duration::from_secs(4);
            let code = crate::http::request("127.0.0.1", port, "GET", "/tasks", &[], None, t)
                .unwrap()
                .status;
            let took = start.elapsed();
            drop(idle);
            (code, took)
        });
        let store = Store::in_memory().unwrap();
        let hooks = Hooks {
            status: &|| json!([]),
            start: &|_| Ok(()),
            log: &|_, _| None,
            server: &|| json!({}),
        };
        serve(&listener, &store, TOKEN, &[], &hooks, &|| 5, Some(2));
        let (code, took) = client.join().unwrap();
        assert_eq!(code, 401);
        assert!(took < Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn real_socket_round_trip() {
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
        let client = std::thread::spawn(move || {
            let auth = format!("Bearer {TOKEN}");
            let t = Duration::from_secs(5);
            let add = crate::http::request(
                "127.0.0.1",
                port,
                "POST",
                "/tasks",
                &[("Authorization", &auth)],
                Some(r#"{"request":"build a site"}"#),
                t,
            )
            .unwrap();
            let list = crate::http::request(
                "127.0.0.1",
                port,
                "GET",
                "/tasks",
                &[("Authorization", &auth)],
                None,
                t,
            )
            .unwrap();
            let denied =
                crate::http::request("127.0.0.1", port, "GET", "/tasks", &[], None, t).unwrap();
            (add, list, denied)
        });
        let store = Store::in_memory().unwrap();
        let hooks = Hooks {
            status: &|| json!([]),
            start: &|_| Ok(()),
            log: &|_, _| None,
            server: &|| json!({}),
        };
        serve(&listener, &store, TOKEN, &[], &hooks, &|| 5, Some(3));
        let (add, list, denied) = client.join().unwrap();
        assert_eq!(add.status, 201);
        assert!(list.body.contains("build a site"));
        assert_eq!(denied.status, 401);
    }
}
