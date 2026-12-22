// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The web dashboard's static files, served by the local API (T45).
//!
//! The files are built from `web/` (TypeScript) into `core/web/` and compiled
//! into the binary, so `cargo build` needs no Node. They carry no data and no
//! token, so they are served without one; every data route still needs the
//! bearer token. The same `Host` rule applies to them.

use crate::api::Request;

const INDEX: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const LOGIC_JS: &str = include_str!("../web/logic.js");
const STYLE: &str = include_str!("../web/style.css");

/// Self only, no inline script or style, no framing, no form posts, no plugins.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Headers every response carries, API and assets alike.
pub const COMMON_HEADERS: &str = "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n";

/// The file and content type for a path, or `None` if it is not an asset.
pub fn asset(path: &str) -> Option<(&'static str, &'static str)> {
    let path = path.split(['?', '#']).next().unwrap_or("");
    match path {
        "/" | "/index.html" => Some((INDEX, "text/html; charset=utf-8")),
        "/app.js" => Some((APP_JS, "text/javascript; charset=utf-8")),
        "/logic.js" => Some((LOGIC_JS, "text/javascript; charset=utf-8")),
        "/style.css" => Some((STYLE, "text/css; charset=utf-8")),
        _ => None,
    }
}

/// A full HTTP response for an asset request, or `None` to let the API handle
/// it. The `Host` rule is checked here too (`extra_hosts` as in `api::handle`).
pub fn respond(req: &Request, extra_hosts: &[String]) -> Option<Vec<u8>> {
    let head_only = req.method == "HEAD";
    if req.method != "GET" && !head_only {
        return None;
    }
    if req.path == "/favicon.ico" {
        return Some(
            format!("HTTP/1.1 204 No Content\r\n{COMMON_HEADERS}Connection: close\r\n\r\n")
                .into_bytes(),
        );
    }
    let (body, kind) = asset(&req.path)?;
    if !crate::api::host_allowed(&req.host, extra_hosts) {
        let msg = "this host name is not allowed";
        return Some(
            format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\n{COMMON_HEADERS}Content-Length: {}\r\nConnection: close\r\n\r\n{msg}",
                msg.len()
            )
            .into_bytes(),
        );
    }
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{COMMON_HEADERS}Content-Security-Policy: {CSP}\r\n\
         X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    if !head_only {
        out.extend_from_slice(body.as_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(method: &str, path: &str, host: &str) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            host: host.into(),
            token: None,
            body: String::new(),
        }
    }

    fn text(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn assets_have_the_right_types_and_headers() {
        for (path, kind) in [
            ("/", "text/html; charset=utf-8"),
            ("/index.html", "text/html; charset=utf-8"),
            ("/app.js", "text/javascript; charset=utf-8"),
            ("/logic.js", "text/javascript; charset=utf-8"),
            ("/style.css", "text/css; charset=utf-8"),
            ("/?x=1", "text/html; charset=utf-8"),
        ] {
            let r = text(respond(&get("GET", path, "127.0.0.1:7341"), &[]).unwrap());
            assert!(r.starts_with("HTTP/1.1 200 OK"), "{path}");
            assert!(r.contains(&format!("Content-Type: {kind}\r\n")), "{path}");
            assert!(r.contains("X-Content-Type-Options: nosniff\r\n"));
            assert!(r.contains("X-Frame-Options: DENY\r\n"));
            assert!(r.contains("frame-ancestors 'none'"));
            assert!(r.contains("script-src 'self';"));
            assert!(r.contains("Cache-Control: no-store\r\n"));
            assert!(!r.contains("Access-Control"), "no CORS");
        }
    }

    #[test]
    fn csp_has_nothing_permissive() {
        assert!(!CSP.contains("unsafe"));
        assert!(!CSP.contains("http"));
        assert!(!CSP.contains('*'));
        assert!(CSP.starts_with("default-src 'none'"));
    }

    #[test]
    fn assets_hold_no_data_and_no_external_requests() {
        for body in [INDEX, APP_JS, LOGIC_JS, STYLE] {
            assert!(!body.contains("http://") && !body.contains("https://"));
        }
        // No inline script, no inline handlers, no innerHTML anywhere.
        assert!(!INDEX.contains("onclick") && !INDEX.contains("<style"));
        assert!(
            INDEX
                .matches("<script")
                .all(|_| INDEX.contains("src=\"/app.js\""))
        );
        for js in [APP_JS, LOGIC_JS] {
            assert!(!js.contains("innerHTML") && !js.contains("outerHTML"));
            assert!(!js.contains("insertAdjacentHTML") && !js.contains("document.write"));
            assert!(!js.contains("eval("));
        }
        assert!(!APP_JS.contains("location.search") && !APP_JS.contains("location.hash"));
    }

    #[test]
    fn host_rule_applies_to_assets() {
        let r = text(respond(&get("GET", "/", "evil.example.com"), &[]).unwrap());
        assert!(r.starts_with("HTTP/1.1 403"));
        assert!(!r.contains("<html"));
        let tail = ["100.101.102.103".to_string()];
        assert!(
            respond(&get("GET", "/", "100.101.102.103:7341"), &tail)
                .is_some_and(|b| text(b).starts_with("HTTP/1.1 200"))
        );
    }

    #[test]
    fn head_has_no_body_and_other_methods_fall_through() {
        let r = text(respond(&get("HEAD", "/", "localhost"), &[]).unwrap());
        assert!(r.ends_with("\r\n\r\n"));
        assert!(respond(&get("POST", "/", "localhost"), &[]).is_none());
        assert!(respond(&get("GET", "/tasks", "localhost"), &[]).is_none());
        assert!(respond(&get("GET", "/status", "localhost"), &[]).is_none());
    }

    #[test]
    fn over_a_real_socket_assets_are_open_but_data_needs_the_token() {
        use crate::api::{Hooks, bind, serve};
        use crate::tasks::Store;
        use std::time::Duration;
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            let t = Duration::from_secs(5);
            let get = |path: &str| {
                crate::http::request("127.0.0.1", port, "GET", path, &[], None, t).unwrap()
            };
            let page = get("/");
            let js = get("/app.js");
            let data: Vec<u16> = [
                "/tasks",
                "/tasks/1",
                "/approvals",
                "/status",
                "/tasks/1/log",
            ]
            .iter()
            .map(|p| get(p).status)
            .collect();
            let bad_token = crate::http::request(
                "127.0.0.1",
                port,
                "GET",
                "/tasks",
                &[("Authorization", "Bearer nope")],
                None,
                t,
            )
            .unwrap();
            (page, js, data, bad_token.status)
        });
        let store = Store::in_memory().unwrap();
        let hooks = Hooks {
            status: &|| serde_json::json!([]),
            start: &|_| Ok(()),
            log: &|_, _| None,
            server: &|| serde_json::json!({}),
        };
        serve(
            &listener,
            &store,
            "t".repeat(32).as_str(),
            &[],
            &hooks,
            &|| 1,
            Some(8),
        );
        let (page, js, data, bad) = client.join().unwrap();
        assert_eq!(page.status, 200);
        assert!(page.body.contains("<title>Friday</title>"));
        assert_eq!(js.status, 200);
        assert_eq!(data, vec![401; 5]);
        assert_eq!(bad, 401);
        assert!(!page.body.contains(&"t".repeat(32)));
    }
}
