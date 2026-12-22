// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Deploying a project to the Arch server (T65): copy the folder over
//! Tailscale SSH, `docker compose up -d`, list it in `apps.txt`, and check it
//! answers.
//!
//! - **Always asks first.** [`request_approval`] files a `deploy` gate for a
//!   new task; [`deploy`] refuses to do anything until that approval is
//!   approved, and an approval works once.
//! - **No shell with your data in it.** Names, ports and the SSH destination
//!   are checked against strict patterns; programs get argument lists, not
//!   command lines; the only text the remote shell sees is built from those
//!   checked values.
//! - **Secrets stay home.** `.env` files, keys, `.git`, `node_modules`,
//!   credentials and symlinks are never copied (see [`excluded`]). Compose
//!   files that need a `.env` need you to create it on the server.

use crate::appctl::{self, Ctl};
use crate::approvals::{Action, Approval, Gates};
use crate::apps::{self, App};
use crate::tasks::{State, Store};
use std::path::{Path, PathBuf};

const COMPOSE_FILES: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];
const MAX_FILES: usize = 5_000;
const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// What to deploy, where. Built by [`Request::new`], which checks everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub project: PathBuf,
    pub name: String,
    pub port: u16,
    /// SSH destination, e.g. `100.101.102.103` or `user@arch-laptop`.
    pub target: String,
    /// The host in the app's address (`http://<host>:<port>`).
    pub host: String,
}

impl Request {
    pub fn new(
        project: &Path,
        name: Option<&str>,
        port: u16,
        target: &str,
        host: &str,
    ) -> Result<Request, String> {
        let project = project
            .canonicalize()
            .map_err(|e| format!("{}: {e}", project.display()))?;
        if !project.is_dir() {
            return Err(format!("{} is not a folder", project.display()));
        }
        if project.to_string_lossy().contains('\n') {
            return Err("the folder path may not contain a line break".into());
        }
        let name = match name {
            Some(n) => n.to_string(),
            None => project
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        if !valid_name(&name) {
            return Err(format!(
                "\"{}\" is not a good app name: use letters, digits, - and _ (start with a letter or digit, up to 40 characters); pass --name",
                name.escape_debug()
            ));
        }
        if port < 1024 {
            return Err("pick a port of 1024 or higher".into());
        }
        if !crate::remote::safe_ssh_target(target) {
            return Err(format!(
                "\"{}\" is not a safe SSH destination",
                target.escape_debug()
            ));
        }
        if host.is_empty()
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        {
            return Err(format!(
                "\"{}\" is not a valid server address",
                host.escape_debug()
            ));
        }
        Ok(Request {
            project,
            name,
            port,
            target: target.into(),
            host: host.into(),
        })
    }

    /// Where it lands on the server, relative to your home there.
    pub fn remote_dir(&self) -> String {
        format!("apps/{}", self.name)
    }

    pub fn url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    /// The text of the approval you are asked about.
    pub fn detail(&self) -> String {
        format!(
            "{} to {} (port {}), from {}",
            self.name,
            self.target,
            self.port,
            self.project.display()
        )
    }
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 40
        && n.starts_with(|c: char| c.is_ascii_alphanumeric())
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// True for names that are never copied to the server.
pub fn excluded(name: &str, is_dir: bool) -> bool {
    let lower = name.to_lowercase();
    if is_dir {
        return matches!(
            lower.as_str(),
            ".git"
                | "node_modules"
                | "target"
                | ".venv"
                | "venv"
                | "__pycache__"
                | ".ssh"
                | ".gnupg"
                | ".aws"
                | ".docker"
                | ".kube"
                | ".gcloud"
                | ".terraform"
        );
    }
    let templates = [".example", ".sample", ".template", ".dist"];
    // `.env`, `.env.local`, `prod.env`, `.envrc`.
    if (lower.ends_with(".env") || lower.starts_with(".env.") || lower == ".envrc")
        && !templates.iter().any(|t| lower.ends_with(t))
    {
        return true;
    }
    matches!(
        lower.as_str(),
        ".npmrc"
            | ".netrc"
            | ".pypirc"
            | ".htpasswd"
            | ".git-credentials"
            | "credentials"
            | "credentials.json"
            | "secrets.json"
            | "secrets.yaml"
            | "secrets.yml"
            | "service-account.json"
            | ".ds_store"
    ) || [
        ".pem",
        ".key",
        ".p12",
        ".pfx",
        ".keystore",
        ".jks",
        ".kdbx",
        ".tfstate",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
        || ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"]
            .iter()
            .any(|p| lower.starts_with(p))
}

/// What would be copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Relative paths, sorted.
    pub files: Vec<String>,
    /// Secret-looking things left behind (relative paths).
    pub skipped: Vec<String>,
}

pub fn scan(root: &Path) -> Result<Plan, String> {
    if !COMPOSE_FILES.iter().any(|f| root.join(f).is_file()) {
        return Err(format!(
            "no compose file in {} (expected compose.yaml or docker-compose.yml)",
            root.display()
        ));
    }
    let mut plan = Plan {
        files: Vec::new(),
        skipped: Vec::new(),
    };
    let mut bytes = 0u64;
    walk(root, root, &mut plan, &mut bytes)?;
    let keys: Vec<&str> = plan
        .files
        .iter()
        .filter(|f| holds_key(&root.join(f)))
        .map(String::as_str)
        .collect();
    if !keys.is_empty() {
        return Err(format!(
            "not deploying: these files look like they contain a key or token: {}. Move it to a .env file on the server.",
            keys.join(", ")
        ));
    }
    plan.files.sort();
    plan.skipped.sort();
    Ok(plan)
}

/// A text file under 1 MB with something that looks like a key in it.
fn holds_key(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() < 1_000_000)
        && std::fs::read_to_string(file).is_ok_and(|text| crate::redact::looks_secret(&text))
}

fn walk(root: &Path, dir: &Path, plan: &mut Plan, bytes: &mut u64) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            plan.skipped.push(format!("{rel} (symlink)"));
        } else if meta.is_dir() {
            if excluded(&name, true) {
                plan.skipped.push(format!("{rel}/"));
            } else {
                walk(root, &path, plan, bytes)?;
            }
        } else if meta.is_file() {
            if excluded(&name, false) {
                plan.skipped.push(rel);
            } else if rel.contains('\n') {
                return Err(format!(
                    "a file name contains a line break: {}",
                    rel.escape_debug()
                ));
            } else {
                *bytes += meta.len();
                plan.files.push(rel);
                if plan.files.len() > MAX_FILES || *bytes > MAX_BYTES {
                    return Err(format!(
                        "too big to deploy: more than {MAX_FILES} files or {} MB",
                        MAX_BYTES / 1024 / 1024
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Port mappings in the compose file that Docker would open on every network,
/// Wi-Fi included (it goes around the firewall). A line check, not a YAML
/// parser: it knows the short `- "8081:80"` form and `0.0.0.0`.
pub fn open_ports(root: &Path) -> Vec<String> {
    let Some(text) = COMPOSE_FILES
        .iter()
        .find_map(|f| std::fs::read_to_string(root.join(f)).ok())
    else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| {
            let v = l.trim().strip_prefix('-')?;
            let v = v.split(" #").next()?.trim().trim_matches(['"', '\'']);
            let v = v.strip_prefix("0.0.0.0:").unwrap_or(v);
            let (host, container) = v.split_once(':')?;
            let port = |p: &str| {
                let p = p.split('/').next().unwrap_or("");
                !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || c == '-')
            };
            (port(host) && port(container)).then(|| v.to_string())
        })
        .collect()
}

/// The programs used. Tests point them at fakes.
#[derive(Debug, Clone)]
pub struct Tools {
    pub ssh: PathBuf,
    pub rsync: PathBuf,
}

impl Tools {
    pub fn system() -> Result<Tools, String> {
        let find = |n: &str| {
            crate::remote::find_tool(n)
                .ok_or_else(|| format!("{n} is not installed on this machine"))
        };
        Ok(Tools {
            ssh: find("ssh")?,
            rsync: find("rsync")?,
        })
    }
}

/// Files the `deploy` gate for a new task. Nothing is copied yet.
pub fn request_approval(store: &Store, req: &Request, now: i64) -> Result<(i64, Approval), String> {
    let e = |e: crate::tasks::Error| e.to_string();
    let task = store
        .add(&format!("deploy {} to the server", req.name), now)
        .map_err(e)?;
    store
        .transition(task.id, State::Planning, None, now)
        .map_err(e)?;
    store
        .transition(task.id, State::Running, None, now)
        .map_err(e)?;
    let gates = Gates::new(store).map_err(e)?;
    let approval = gates
        .check(task.id, &Action::Deploy(req.detail()), now)
        .map_err(e)?
        .ok_or("the deploy gate did not ask; refusing to continue")?;
    Ok((task.id, approval))
}

/// Takes the approval (once). Error unless this task has an approved deploy
/// for exactly this request.
fn take_approval(store: &Store, task_id: i64, req: &Request) -> Result<(), String> {
    Gates::new(store).map_err(|e| e.to_string())?;
    let changed = store
        .conn()
        .execute(
            "UPDATE approvals SET state = 'used' WHERE task_id = ?1 AND kind = 'deploy' AND detail = ?2 AND state = 'approved'",
            rusqlite::params![task_id, req.detail()],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err(format!(
            "no approved deploy for task {task_id}: approve it first with `fridayd approve {task_id}` (an approval works once)"
        ));
    }
    Ok(())
}

fn ssh_args(target: &str, command: &str) -> Vec<String> {
    [
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "--",
        target,
        command,
    ]
    .map(String::from)
    .to_vec()
}

/// The line for `apps.txt`: start and stop go over SSH, so the app also
/// starts from the Mac.
pub fn apps_line(req: &Request) -> String {
    let remote = |c: &str| {
        format!(
            "ssh -o BatchMode=yes -- {} 'cd {} && docker compose {c}'",
            req.target,
            req.remote_dir()
        )
    };
    format!(
        "{} | {} | {} | {}",
        req.name,
        req.url(),
        remote("up -d"),
        remote("down")
    )
}

/// Adds the app to `apps.txt`, or replaces the line of the same name.
pub fn upsert_apps(file: &Path, req: &Request) -> Result<(), String> {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let line = apps_line(req);
    let mut replaced = false;
    let mut lines: Vec<String> = old
        .lines()
        .map(|l| {
            if l.split('|').next().map(str::trim) == Some(req.name.as_str()) {
                replaced = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !replaced {
        lines.push(line);
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", file.display()))
}

/// Does the deploy once approved. Returns what to tell you.
pub fn deploy(
    store: &Store,
    task_id: i64,
    req: &Request,
    tools: &Tools,
    ctl: &Ctl,
    apps_file: &Path,
    now: i64,
) -> Result<String, String> {
    take_approval(store, task_id, req)?;
    let result = steps(req, tools, ctl, apps_file);
    let (state, text) = match &result {
        Ok(t) => (State::Done, t.clone()),
        Err(e) => (State::Failed, e.clone()),
    };
    if state == State::Done {
        let _ = store.transition(task_id, State::Checking, None, now);
    }
    let _ = store.transition(task_id, state, Some(&text), now);
    result
}

fn steps(req: &Request, tools: &Tools, ctl: &Ctl, apps_file: &Path) -> Result<String, String> {
    if tools.ssh.to_string_lossy().contains(char::is_whitespace) {
        return Err("the ssh path may not contain spaces".into());
    }
    let plan = scan(&req.project)?;
    let name = &req.name;
    let dir = req.remote_dir();
    let work = ctl.work_root.join(name);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let list = work.join("files.list");
    std::fs::write(&list, plan.files.join("\n") + "\n").map_err(|e| e.to_string())?;
    let ssh = tools.ssh.to_string_lossy().into_owned();

    appctl::exec(
        ctl,
        name,
        "deploy folder",
        &ssh,
        ssh_args(&req.target, &format!("mkdir -p '{dir}'")),
    )?;
    appctl::exec(
        ctl,
        name,
        "deploy copy",
        &tools.rsync.to_string_lossy(),
        vec![
            "-a".into(),
            "--no-owner".into(),
            "--no-group".into(),
            format!("--files-from={}", list.display()),
            "-e".into(),
            format!("{ssh} -o BatchMode=yes -o ConnectTimeout=10"),
            "--".into(),
            format!("{}/", req.project.display()),
            format!("{}:{dir}/", req.target),
        ],
    )?;
    appctl::exec(
        ctl,
        name,
        "deploy up",
        &ssh,
        ssh_args(&req.target, &format!("cd '{dir}' && docker compose up -d")),
    )?;
    upsert_apps(apps_file, req)?;
    let app = App {
        name: name.clone(),
        url: req.url(),
        start: String::new(),
        stop: String::new(),
        upstream: None,
    };
    let start = std::time::Instant::now();
    while !appctl::is_up(&app) {
        if start.elapsed() >= ctl.wait {
            return Err(format!(
                "{name} was copied and started and added to apps.txt, but does not answer at {} after {} s. If it listens on 127.0.0.1 only (as it should), Caddy has to serve it: run `fridayd server caddy` and load the result on the server",
                req.url(),
                ctl.wait.as_secs()
            ));
        }
        std::thread::sleep(ctl.poll);
    }
    let mut text = format!("{name} is deployed and answers at {}.", req.url());
    if !plan.skipped.is_empty() {
        text.push_str(&format!(
            " Not copied: {}. If it needs a .env, create it on the server.",
            plan.skipped.join(", ")
        ));
    }
    Ok(text)
}

/// `fridayd server deploy <folder> --port <port> [--name <name>] [--task <id>]`.
pub fn cli(args: &[String]) -> i32 {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let usage = "usage: fridayd server deploy <folder> --port <port> [--name <name>] [--task <id>]\n  Without --task it asks for your approval; after `fridayd approve <id>` run it again with --task <id>.";
    let flags = ["--port", "--name", "--task"];
    let folder = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !flags.contains(&args[i - 1].as_str())));
    let (Some((_, folder)), Some(port)) =
        (folder, value("--port").and_then(|p| p.parse::<u16>().ok()))
    else {
        eprintln!("{usage}");
        return 2;
    };
    let Some(url) = crate::remote::configured_url() else {
        eprintln!(
            "No Friday server set up. Put its address in {}.",
            crate::remote::default_file().display()
        );
        return 1;
    };
    let host = crate::remote::parse_url(&url)
        .map(|(h, _)| h)
        .unwrap_or_default();
    let built = crate::remote::ssh_target(&url).and_then(|t| {
        Request::new(
            Path::new(folder),
            value("--name").map(String::as_str),
            port,
            &t,
            &host,
        )
    });
    let req = match built {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let path = std::env::var_os("FRIDAY_DB")
        .map(PathBuf::from)
        .unwrap_or_else(crate::tasks::default_db_path);
    let store = match Store::open(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let now = crate::limits::now();
    match value("--task") {
        None => match scan(&req.project)
            .and_then(|p| request_approval(&store, &req, now).map(|a| (p, a)))
        {
            Ok((plan, (id, approval))) => {
                println!("Waiting for you: {}", approval.detail);
                println!(
                    "{} files will be copied; left behind: {}.",
                    plan.files.len(),
                    if plan.skipped.is_empty() {
                        "nothing".into()
                    } else {
                        plan.skipped.join(", ")
                    }
                );
                for p in open_ports(&req.project) {
                    println!(
                        "Warning: \"{p}\" in the compose file opens the app to every network, Wi-Fi included. Write \"127.0.0.1:{p}\" to keep it on Tailscale through Caddy."
                    );
                }
                println!("Approve with: fridayd approve {id}   then run again with: --task {id}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        Some(id) => {
            let Ok(id) = id.parse::<i64>() else {
                eprintln!("{usage}");
                return 2;
            };
            let tools = match Tools::system() {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            match deploy(
                &store,
                id,
                &req,
                &tools,
                &Ctl::standard(),
                &apps::default_file(),
                now,
            ) {
                Ok(text) => {
                    println!("{text}");
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("friday-deploy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    fn script(path: &Path, body: &str) {
        std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A project folder with a compose file, secrets and an awkward name.
    fn project(dir: &Path) -> PathBuf {
        let p = dir.join("coffee");
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::create_dir_all(p.join(".git")).unwrap();
        std::fs::create_dir_all(p.join("node_modules/x")).unwrap();
        for (f, c) in [
            ("compose.yaml", "services: {}"),
            ("src/app.py", "print(1)"),
            (".env.example", "KEY="),
            ("it's a file; touch PWNED", "odd"),
            (".env", "SECRET=hunter2"),
            (".env.local", "SECRET=x"),
            ("server.pem", "pem"),
            ("id_ed25519", "key"),
            ("src/.npmrc", "token"),
            (".git/config", "git"),
            ("node_modules/x/i.js", "js"),
        ] {
            std::fs::write(p.join(f), c).unwrap();
        }
        std::os::unix::fs::symlink("/etc/hosts", p.join("link")).unwrap();
        p
    }

    /// A fake server: `ssh` runs the command inside `server/` with a fake
    /// `docker` that logs; `rsync` copies the listed files into `server/`.
    fn fake_tools(dir: &Path) -> (Tools, PathBuf) {
        let server = dir.join("server");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        script(
            &bin.join("docker"),
            &format!(
                "echo \"docker $* in $(pwd)\" >> '{}/docker.log'",
                server.display()
            ),
        );
        script(
            &bin.join("ssh"),
            &format!(
                "echo \"ssh $*\" >> '{s}/ssh.log'\nwhile [ \"$1\" != \"--\" ]; do shift; done\nshift; target=\"$1\"; cmd=\"$2\"\ncd '{s}' && PATH='{b}':$PATH sh -c \"$cmd\"",
                s = server.display(),
                b = bin.display()
            ),
        );
        script(
            &bin.join("rsync"),
            &format!(
                "echo \"rsync $*\" >> '{s}/rsync.log'\nfor a in \"$@\"; do case \"$a\" in --files-from=*) list=\"${{a#--files-from=}}\";; esac; src=\"$dst\"; dst=\"$a\"; done\ndst=\"${{dst#*:}}\"\ncd \"$src\" || exit 1\nwhile IFS= read -r f; do mkdir -p \"{s}/$dst$(dirname \"$f\")\"; cp \"$f\" \"{s}/$dst$f\"; done < \"$list\"",
                s = server.display()
            ),
        );
        (
            Tools {
                ssh: bin.join("ssh"),
                rsync: bin.join("rsync"),
            },
            server,
        )
    }

    fn ctl(dir: &Path) -> Ctl {
        Ctl {
            work_root: dir.join("work"),
            audit_dir: Some(dir.join("audit")),
            timeout: Duration::from_secs(10),
            wait: Duration::from_millis(400),
            poll: Duration::from_millis(20),
        }
    }

    fn mock_app() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let mut b = [0u8; 512];
                let _ = s.read(&mut b);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi",
                );
            }
        });
        port
    }

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[test]
    fn requests_are_checked() {
        let dir = temp("req");
        let p = project(&dir);
        let ok = Request::new(&p, None, 8080, "100.101.102.103", "100.101.102.103").unwrap();
        assert_eq!(ok.name, "coffee");
        assert_eq!(ok.remote_dir(), "apps/coffee");
        for bad_name in [
            "x; rm -rf ~",
            "$(id)",
            "../x",
            "-rf",
            "a b",
            "a\nb",
            "",
            "`x`",
            "a'b",
        ] {
            assert!(
                Request::new(&p, Some(bad_name), 8080, "h", "h").is_err(),
                "{bad_name:?}"
            );
        }
        for bad_target in ["-oProxyCommand=touch x", "a;b", "a b", "$(x)", ""] {
            assert!(
                Request::new(&p, None, 8080, bad_target, "h").is_err(),
                "{bad_target:?}"
            );
        }
        assert!(Request::new(&p, None, 80, "h", "h").is_err());
        assert!(Request::new(&p, None, 8080, "h", "h/x").is_err());
        assert!(Request::new(&dir.join("nope"), None, 8080, "h", "h").is_err());
    }

    #[test]
    fn scan_leaves_secrets_git_and_symlinks_behind() {
        let dir = temp("scan");
        let plan = scan(&project(&dir)).unwrap();
        assert_eq!(
            plan.files,
            vec![
                ".env.example",
                "compose.yaml",
                "it's a file; touch PWNED",
                "src/app.py"
            ]
        );
        for s in [
            ".env",
            ".env.local",
            "server.pem",
            "id_ed25519",
            "src/.npmrc",
            ".git/",
            "node_modules/",
            "link (symlink)",
        ] {
            assert!(
                plan.skipped.contains(&s.to_string()),
                "{s}: {:?}",
                plan.skipped
            );
        }
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(scan(&empty).unwrap_err().contains("no compose file"));
    }

    #[test]
    fn a_key_inside_a_file_stops_the_deploy() {
        let dir = temp("key-inside");
        let project = project(&dir);
        let file = project.join("config.js");
        std::fs::write(
            &file,
            "const key = 'ghp_0123456789abcdefABCDEF0123456789abcd';\n",
        )
        .unwrap();
        let err = scan(&project).unwrap_err();
        assert!(err.contains("config.js") && !err.contains("ghp_"), "{err}");
        std::fs::remove_file(&file).unwrap();
        assert!(scan(&project).is_ok());
    }

    #[test]
    fn env_files_of_any_name_stay_home() {
        for f in [".env", ".env.local", "prod.env", ".envrc", "Secrets.ENV"] {
            assert!(excluded(f, false), "{f}");
        }
        for f in [".env.example", "environment.ts", "env.py"] {
            assert!(!excluded(f, false), "{f}");
        }
        assert!(excluded(".kube", true));
    }

    #[test]
    fn warns_about_ports_open_to_every_network() {
        let dir = temp("ports");
        let compose = "services:\n  web:\n    image: x:80\n    ports:\n      - \"8081:80\"\n      - '0.0.0.0:9000:9000/tcp' # api\n      - \"127.0.0.1:8082:80\"\n    volumes:\n      - ./data:/data\n";
        std::fs::write(dir.join("compose.yaml"), compose).unwrap();
        assert_eq!(open_ports(&dir), vec!["8081:80", "9000:9000/tcp"]);
    }

    #[test]
    fn it_always_asks_first() {
        let dir = temp("gate");
        let p = project(&dir);
        let (tools, server) = fake_tools(&dir);
        let store = Store::in_memory().unwrap();
        let port = mock_app();
        let req = Request::new(&p, None, port, "fake-host", "127.0.0.1").unwrap();
        let apps_file = dir.join("apps.txt");
        // A task that was never asked cannot deploy.
        let t = store.add("x", 1).unwrap();
        let err = deploy(&store, t.id, &req, &tools, &ctl(&dir), &apps_file, 2).unwrap_err();
        assert!(err.contains("no approved deploy"), "{err}");
        // Asked but not yet approved: still refused, nothing touched.
        let (id, approval) = request_approval(&store, &req, 3).unwrap();
        assert_eq!(approval.kind, "deploy");
        assert_eq!(store.get(id).unwrap().state, State::WaitingForYou);
        assert!(deploy(&store, id, &req, &tools, &ctl(&dir), &apps_file, 4).is_err());
        assert!(!server.join("apps").exists() && !apps_file.exists());
        // Approved for a different project/port: refused.
        Gates::new(&store).unwrap().approve(id, 5).unwrap();
        let other = Request::new(&p, Some("other"), port, "fake-host", "127.0.0.1").unwrap();
        assert!(deploy(&store, id, &other, &tools, &ctl(&dir), &apps_file, 6).is_err());
        assert!(!server.join("apps").exists());
    }

    #[test]
    fn deploys_to_the_fake_server_once_approved() {
        let dir = temp("go");
        let p = project(&dir);
        let (tools, server) = fake_tools(&dir);
        let store = Store::in_memory().unwrap();
        let port = mock_app();
        let req = Request::new(&p, None, port, "fake-host", "127.0.0.1").unwrap();
        let apps_file = dir.join("apps.txt");
        let (id, _) = request_approval(&store, &req, 1).unwrap();
        Gates::new(&store).unwrap().approve(id, 2).unwrap();
        let text = deploy(&store, id, &req, &tools, &ctl(&dir), &apps_file, 3).unwrap();
        assert!(text.contains("is deployed and answers at"), "{text}");
        assert!(
            text.contains(".env") && text.contains("server.pem"),
            "{text}"
        );
        // Copied: the project files, with their folders.
        let at = server.join("apps/coffee");
        assert!(at.join("compose.yaml").is_file() && at.join("src/app.py").is_file());
        assert!(at.join(".env.example").is_file());
        // Never copied: secrets, git, node_modules, symlinks. And no shell injection.
        for no in [
            ".env",
            ".env.local",
            "server.pem",
            "id_ed25519",
            "src/.npmrc",
            ".git",
            "node_modules",
            "link",
        ] {
            assert!(!at.join(no).exists(), "{no} was copied");
        }
        assert!(at.join("it's a file; touch PWNED").is_file());
        assert!(!server.join("PWNED").exists() && !at.join("PWNED").exists());
        // docker compose ran in the right folder.
        let docker = std::fs::read_to_string(server.join("docker.log")).unwrap();
        assert_eq!(
            docker.trim(),
            format!("docker compose up -d in {}", at.display())
        );
        // Listed in apps.txt and parses; the task is done; the audit log has the steps.
        let (list, errors) = apps::parse(&std::fs::read_to_string(&apps_file).unwrap());
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(list[0].name, "coffee");
        assert_eq!(list[0].url, format!("http://127.0.0.1:{port}"));
        assert!(
            list[0].start.contains("docker compose up -d")
                && list[0].stop.contains("docker compose down")
        );
        assert_eq!(store.get(id).unwrap().state, State::Done);
        let audit = crate::audit::AuditLog::new(dir.join("audit"), vec![]).read_all();
        assert_eq!(audit.len(), 3);
        // An approval works once.
        let again = deploy(&store, id, &req, &tools, &ctl(&dir), &apps_file, 4).unwrap_err();
        assert!(again.contains("no approved deploy"), "{again}");
    }

    #[test]
    fn reports_an_app_that_never_answers_and_updates_the_list_in_place() {
        let dir = temp("down");
        let p = project(&dir);
        let (tools, _server) = fake_tools(&dir);
        let store = Store::in_memory().unwrap();
        let req = Request::new(&p, None, free_port(), "fake-host", "127.0.0.1").unwrap();
        let apps_file = dir.join("apps.txt");
        std::fs::write(
            &apps_file,
            "# mine\nother | http://h:1 | a | b\ncoffee | http://old:9 | a | b\n",
        )
        .unwrap();
        let (id, _) = request_approval(&store, &req, 1).unwrap();
        Gates::new(&store).unwrap().approve(id, 2).unwrap();
        let err = deploy(&store, id, &req, &tools, &ctl(&dir), &apps_file, 3).unwrap_err();
        assert!(err.contains("does not answer"), "{err}");
        assert_eq!(store.get(id).unwrap().state, State::Failed);
        let text = std::fs::read_to_string(&apps_file).unwrap();
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(text.contains("# mine") && text.contains("other | http://h:1"));
        assert!(!text.contains("http://old:9") && text.contains("coffee | http://127.0.0.1:"));
    }

    #[test]
    fn a_failing_copy_stops_before_docker() {
        let dir = temp("fail");
        let p = project(&dir);
        let (mut tools, server) = fake_tools(&dir);
        script(&dir.join("bad-rsync"), "exit 23");
        tools.rsync = dir.join("bad-rsync");
        let store = Store::in_memory().unwrap();
        let req = Request::new(&p, None, free_port(), "fake-host", "127.0.0.1").unwrap();
        let (id, _) = request_approval(&store, &req, 1).unwrap();
        Gates::new(&store).unwrap().approve(id, 2).unwrap();
        let err = deploy(
            &store,
            id,
            &req,
            &tools,
            &ctl(&dir),
            &dir.join("apps.txt"),
            3,
        )
        .unwrap_err();
        assert!(err.contains("exit code 23"), "{err}");
        assert!(!server.join("docker.log").exists());
        assert!(!dir.join("apps.txt").exists());
        assert_eq!(store.get(id).unwrap().state, State::Failed);
    }

    #[test]
    fn apps_line_parses() {
        let dir = temp("line");
        let req = Request::new(&project(&dir), None, 8123, "dhruv@arch", "arch").unwrap();
        let (list, errors) = apps::parse(&apps_line(&req));
        assert!(errors.is_empty());
        assert_eq!(
            list[0].start,
            "ssh -o BatchMode=yes -- dhruv@arch 'cd apps/coffee && docker compose up -d'"
        );
    }
}
