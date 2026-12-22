// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! A Caddyfile made from `apps.txt` (T64): each app is served at
//! `http://<tailscale address>:<port>` and nowhere else. Every site is bound
//! to the Tailscale address only, so nothing is reachable from Wi-Fi or the
//! internet, and an address outside 100.64.0.0/10 is refused (same check as
//! `fridayd serve --tailnet`).
//!
//! The app itself must listen on `127.0.0.1:<port>` only (in compose:
//! `"127.0.0.1:8081:80"`), or on the loopback address in field five of its
//! line. Caddy owns the port on the Tailscale address.

use crate::apps::App;
use std::net::Ipv4Addr;

/// The port Friday's own API uses; an app may not take it.
const RESERVED: u16 = crate::api::DEFAULT_PORT;

/// The port in an app's address.
fn port_of(app: &App) -> Result<u16, String> {
    let (_, port, _) = crate::appctl::parse_address(&app.url).ok_or_else(|| {
        format!(
            "{}: \"{}\" is not a http://host:port address",
            app.name, app.url
        )
    })?;
    let hostport = app.url.trim_start_matches("http://");
    if !hostport.split('/').next().unwrap_or("").contains(':') {
        return Err(format!(
            "{}: the address needs a port, like http://host:8081",
            app.name
        ));
    }
    if port == RESERVED {
        return Err(format!("{}: port {port} is Friday's own API", app.name));
    }
    Ok(port)
}

/// The Caddyfile text. Errors name the app that is wrong; nothing is guessed.
pub fn generate(apps: &[App], ip: Ipv4Addr) -> Result<String, String> {
    if !crate::api::is_tailnet_ip(ip) {
        return Err(format!(
            "{ip} is not a Tailscale address (100.64.0.0/10); refusing to serve on it"
        ));
    }
    let mut out = String::from(
        "# Made by `fridayd server caddy` from apps.txt. Edit apps.txt, not this file.\n\
         # Every site is bound to the Tailscale address only.\n\
         {\n\tauto_https off\n}\n",
    );
    let mut seen: Vec<(u16, &str)> = Vec::new();
    for app in apps {
        if app.name.is_empty()
            || !app
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "\"{}\" is not a valid app name",
                app.name.escape_debug()
            ));
        }
        let port = port_of(app)?;
        if let Some((_, other)) = seen.iter().find(|(p, _)| *p == port) {
            return Err(format!("{} and {other} both use port {port}", app.name));
        }
        seen.push((port, &app.name));
        let upstream = match &app.upstream {
            Some(u) if !crate::apps::is_loopback_upstream(u) => {
                return Err(format!("{}: field five must be 127.0.0.1:port", app.name));
            }
            Some(u) => u.clone(),
            None => format!("127.0.0.1:{port}"),
        };
        out.push_str(&format!(
            "\n# {name}\nhttp://{ip}:{port} {{\n\tbind {ip}\n\treverse_proxy {upstream}\n}}\n",
            name = app.name
        ));
    }
    Ok(out)
}

/// `fridayd server caddy [--ip <addr>] [--write <file>]`.
pub fn cli(args: &[String]) -> i32 {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let ip = match value("--ip") {
        Some(t) => match t.parse::<Ipv4Addr>() {
            Ok(ip) => ip,
            Err(_) => {
                eprintln!("--ip needs an IPv4 address, like 100.101.102.103");
                return 2;
            }
        },
        None => match crate::api::tailscale_ipv4() {
            Some(ip) => ip,
            None => {
                eprintln!("No Tailscale address found. Is Tailscale up? Or pass --ip <address>.");
                return 1;
            }
        },
    };
    let file = crate::apps::default_file();
    let list = match std::fs::read_to_string(&file) {
        Ok(t) => crate::apps::parse(&t).0,
        Err(_) => {
            eprintln!("No app list yet: {} is missing.", file.display());
            return 1;
        }
    };
    let text = match generate(&list, ip) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    match value("--write") {
        Some(path) => match std::fs::write(path, &text) {
            Ok(()) => {
                println!(
                    "Wrote {path} ({} apps). Load it: caddy reload --config {path}",
                    list.len()
                );
                0
            }
            Err(e) => {
                eprintln!("could not write {path}: {e}");
                1
            }
        },
        None => {
            print!("{text}");
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(text: &str) -> Vec<App> {
        let (a, e) = crate::apps::parse(text);
        assert!(e.is_empty(), "{e:?}");
        a
    }

    const IP: Ipv4Addr = Ipv4Addr::new(100, 101, 102, 103);

    #[test]
    fn the_generated_file() {
        let list = apps(
            "coffee-site | http://arch-laptop:8080 | up | down\nexpense-tracker | http://arch-laptop:8081 | up | down",
        );
        assert_eq!(
            generate(&list, IP).unwrap(),
            "# Made by `fridayd server caddy` from apps.txt. Edit apps.txt, not this file.
# Every site is bound to the Tailscale address only.
{
\tauto_https off
}

# coffee-site
http://100.101.102.103:8080 {
\tbind 100.101.102.103
\treverse_proxy 127.0.0.1:8080
}

# expense-tracker
http://100.101.102.103:8081 {
\tbind 100.101.102.103
\treverse_proxy 127.0.0.1:8081
}
"
        );
    }

    #[test]
    fn every_site_is_bound_to_the_tailnet_address() {
        let list = apps("a | http://h:1 | u | d\nb | http://h:2 | u | d");
        let text = generate(&list, IP).unwrap();
        assert_eq!(text.matches("\tbind 100.101.102.103\n").count(), 2);
        assert!(!text.contains("0.0.0.0") && !text.contains(":80 "));
    }

    #[test]
    fn non_tailscale_addresses_are_refused() {
        let list = apps("a | http://h:1 | u | d");
        for bad in [
            "0.0.0.0",
            "127.0.0.1",
            "192.168.1.5",
            "100.128.0.1",
            "10.0.0.2",
        ] {
            let err = generate(&list, bad.parse().unwrap()).unwrap_err();
            assert!(err.contains("not a Tailscale address"), "{bad}: {err}");
        }
    }

    #[test]
    fn bad_apps_are_named() {
        let dup = apps("a | http://h:5 | u | d\nb | http://h:5 | u | d");
        assert!(generate(&dup, IP).unwrap_err().contains("both use port 5"));
        let noport = apps("a | http://h | u | d");
        assert!(generate(&noport, IP).unwrap_err().contains("needs a port"));
        let api = apps("a | http://h:7341 | u | d");
        assert!(generate(&api, IP).unwrap_err().contains("own API"));
        // A hand-built app with a newline in its name cannot inject Caddy config.
        let evil = vec![App {
            name: "x\n}\nhttp://0.0.0.0:1 {".into(),
            url: "http://h:9".into(),
            start: String::new(),
            stop: String::new(),
            upstream: None,
        }];
        assert!(
            generate(&evil, IP)
                .unwrap_err()
                .contains("not a valid app name")
        );
    }

    #[test]
    fn an_app_can_listen_on_another_port() {
        let mut list = apps("a | http://h:8081 | u | d | 127.0.0.1:3001");
        let text = generate(&list, IP).unwrap();
        assert!(text.contains("http://100.101.102.103:8081 {"));
        assert!(text.contains("reverse_proxy 127.0.0.1:3001\n"));
        // A hand-built app cannot point Caddy at another machine or add config.
        for bad in ["10.0.0.1:80", "127.0.0.1:1\n}"] {
            list[0].upstream = Some(bad.into());
            assert!(generate(&list, IP).unwrap_err().contains("field five"));
        }
    }

    #[test]
    fn no_apps_is_still_a_valid_file() {
        let text = generate(&[], IP).unwrap();
        assert!(text.contains("auto_https off") && !text.contains("bind"));
    }
}
