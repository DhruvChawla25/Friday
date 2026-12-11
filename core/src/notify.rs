// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Phone notifications through ntfy (https://ntfy.sh), self-hosted on the
//! Arch laptop and reached over Tailscale. The message format is fixed here
//! and tested; sending is a plain HTTP POST (the tailnet already encrypts).
//! Setup: `docs/NTFY_SETUP.md`. Network use goes through the gatekeeper.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A task is waiting for your approval.
    Approval,
    /// A task failed.
    Failed,
    /// A task finished.
    Done,
    /// The daily summary.
    Summary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    /// Set for approvals: what to run to answer.
    pub task_id: Option<i64>,
}

impl Message {
    /// ntfy priority: 1 (min) to 5 (max).
    pub fn priority(&self) -> u8 {
        match self.kind {
            Kind::Approval => 5,
            Kind::Failed => 4,
            Kind::Done => 3,
            Kind::Summary => 2,
        }
    }

    /// ntfy tags (shown as emoji on the phone).
    pub fn tags(&self) -> &'static str {
        match self.kind {
            Kind::Approval => "raised_hand",
            Kind::Failed => "x",
            Kind::Done => "white_check_mark",
            Kind::Summary => "spiral_notepad",
        }
    }

    /// The body as sent: redacted, trimmed to fit a phone notification, and
    /// with the command to answer an approval.
    pub fn text(&self, secrets: &[String]) -> String {
        let mut body = crate::redact::redact(self.body.trim(), secrets);
        if body.chars().count() > MAX_BODY {
            body = body.chars().take(MAX_BODY - 1).collect::<String>() + "…";
        }
        if let (Kind::Approval, Some(id)) = (self.kind, self.task_id) {
            body.push_str(&format!(
                "\nReply: fridayd approve {id}  or  fridayd reject {id}"
            ));
        }
        body
    }

    /// The HTTP request text for `POST /<topic>` on `host`, with Basic auth
    /// when a user and password are given.
    pub fn http_request(
        &self,
        host: &str,
        topic: &str,
        auth: Option<(&str, &str)>,
        secrets: &[String],
    ) -> String {
        let body = self.text(secrets);
        let title = crate::redact::redact(&self.title, secrets).replace(['\r', '\n'], " ");
        let auth = auth
            .map(|(u, p)| format!("Authorization: Basic {}\r\n", base64(&format!("{u}:{p}"))))
            .unwrap_or_default();
        format!(
            "POST /{topic} HTTP/1.1\r\nHost: {host}\r\n{auth}Title: {title}\r\nPriority: {}\r\nTags: {}\r\n\
             Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.priority(),
            self.tags(),
            body.len()
        )
    }
}

/// Standard base64 (for the Basic auth header).
fn base64(input: &str) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Longest body sent (phones cut long notifications anyway).
pub const MAX_BODY: usize = 400;

/// Where ntfy listens, e.g. `http://arch-laptop:8090/friday`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub topic: String,
}

impl Target {
    /// Parses `http://host[:port]/topic`. Only plain HTTP is accepted: the
    /// server is reached over Tailscale, which encrypts the connection.
    pub fn parse(url: &str) -> Option<Target> {
        let rest = url.strip_prefix("http://")?;
        let (authority, topic) = rest.split_once('/')?;
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().ok()?),
            None => (authority, 80),
        };
        let topic_ok = !topic.is_empty()
            && topic
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        (!host.is_empty() && topic_ok).then(|| Target {
            host: host.to_string(),
            port,
            topic: topic.to_string(),
        })
    }
}

/// Sends one message. Returns the HTTP status code.
pub fn send(
    target: &Target,
    message: &Message,
    auth: Option<(&str, &str)>,
    secrets: &[String],
) -> std::io::Result<u16> {
    let mut stream = TcpStream::connect((target.host.as_str(), target.port))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let host = format!("{}:{}", target.host, target.port);
    stream.write_all(
        message
            .http_request(&host, &target.topic, auth, secrets)
            .as_bytes(),
    )?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    reply
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| std::io::Error::other("no HTTP status in the reply"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn approval() -> Message {
        Message {
            kind: Kind::Approval,
            title: "Friday needs you".into(),
            body: "Task 7 wants to deploy with vercel (token ghp_0123456789abcdefABCDEF0123456789abcd)".into(),
            task_id: Some(7),
        }
    }

    #[test]
    fn request_format() {
        let req = approval().http_request("arch-laptop:8090", "friday", None, &[]);
        let (head, body) = req.split_once("\r\n\r\n").unwrap();
        let lines: Vec<&str> = head.lines().collect();
        assert_eq!(lines[0], "POST /friday HTTP/1.1");
        assert!(lines.contains(&"Title: Friday needs you"));
        assert!(lines.contains(&"Priority: 5"));
        assert!(lines.contains(&"Tags: raised_hand"));
        assert!(lines.contains(&format!("Content-Length: {}", body.len()).as_str()));
        assert!(body.contains("[secret]") && !body.contains("ghp_"));
        assert!(body.ends_with("Reply: fridayd approve 7  or  fridayd reject 7"));
    }

    #[test]
    fn priorities_and_trimming() {
        let mut m = approval();
        m.kind = Kind::Summary;
        m.body = "x".repeat(1000);
        assert_eq!(m.priority(), 2);
        let text = m.text(&[]);
        assert_eq!(text.chars().count(), MAX_BODY);
        assert!(text.ends_with('…'));
        m.title = "two\nlines".into();
        assert!(
            m.http_request("h", "t", None, &[])
                .contains("Title: two lines\r\n")
        );
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(""), "");
        assert_eq!(base64("f"), "Zg==");
        assert_eq!(base64("fo"), "Zm8=");
        assert_eq!(base64("foo"), "Zm9v");
        assert_eq!(base64("user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn target_parsing() {
        assert_eq!(
            Target::parse("http://arch-laptop:8090/friday"),
            Some(Target {
                host: "arch-laptop".into(),
                port: 8090,
                topic: "friday".into()
            })
        );
        assert_eq!(
            Target::parse("http://100.64.0.2/friday-dhruv")
                .unwrap()
                .port,
            80
        );
        assert!(Target::parse("https://ntfy.sh/friday").is_none());
        assert!(Target::parse("http://host/").is_none());
        assert!(Target::parse("http://host/a/b").is_none());
    }

    #[test]
    fn sends_to_a_local_mock_server() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut conn, _) = server.accept().unwrap();
            let mut buf = vec![0u8; 4096];
            let n = conn.read(&mut buf).unwrap();
            conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        let target = Target::parse(&format!("http://127.0.0.1:{port}/friday")).unwrap();
        let done = Message {
            kind: Kind::Done,
            title: "Task 3 done".into(),
            body: "Site ready".into(),
            task_id: Some(3),
        };
        assert_eq!(
            send(
                &target,
                &done,
                Some(("dhruv", "pw-123")),
                &["pw-123".into()]
            )
            .unwrap(),
            200
        );
        let got = handle.join().unwrap();
        assert!(got.starts_with("POST /friday HTTP/1.1\r\n"));
        assert!(got.contains(&format!(
            "Authorization: Basic {}\r\n",
            base64("dhruv:pw-123")
        )));
        assert!(got.ends_with("\r\n\r\nSite ready"));
    }
}
