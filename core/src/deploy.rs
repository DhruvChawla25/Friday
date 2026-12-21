// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Deploying a project to the Friday server: check it (a compose file, no
//! secrets), ask you, copy it over Tailscale SSH, start it with Docker
//! Compose, add it to `apps.txt`, and check that it answers. Always asks
//! first: deploying is an approval gate.

use std::path::{Path, PathBuf};

/// Where the project goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Another folder on this machine (also used in tests as a fake server).
    Local(PathBuf),
    /// A server reached with `ssh <host>` (Tailscale SSH); projects go to `~/apps/<name>`.
    Ssh(String),
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub name: String,
    pub source: PathBuf,
    pub url: String,
    pub upstream: Option<String>,
    pub target: Target,
    /// How to start it in its folder (default: `docker compose up -d --build`).
    pub start: String,
    pub stop: String,
}

const SKIP: &[&str] = &[".git", "node_modules", "target", ".next", "dist"];

fn skipped(name: &str) -> bool {
    SKIP.contains(&name) || name.starts_with(".env")
}

impl Plan {
    pub fn new(
        name: &str,
        source: PathBuf,
        url: &str,
        upstream: Option<String>,
        target: Target,
    ) -> Result<Plan, String> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "\"{name}\" is not a valid app name (letters, digits, - and _)"
            ));
        }
        if !url.starts_with("http://") {
            return Err(
                "the address must start with http:// (it is reached over Tailscale)".into(),
            );
        }
        if let Target::Ssh(host) = &target
            && (host.is_empty()
                || !host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.@".contains(c)))
        {
            return Err(format!("\"{host}\" is not a valid server name"));
        }
        if upstream
            .as_deref()
            .is_some_and(|u| !crate::apps::is_loopback_upstream(u))
        {
            return Err("the upstream must be 127.0.0.1:<port> or localhost:<port>".into());
        }
        Ok(Plan {
            name: name.into(),
            source,
            url: url.into(),
            upstream,
            target,
            start: "docker compose up -d --build".into(),
            stop: "docker compose down".into(),
        })
    }

    /// The project folder on the server.
    pub fn dest(&self) -> String {
        match &self.target {
            Target::Local(root) => root.join(&self.name).display().to_string(),
            Target::Ssh(_) => format!("apps/{}", self.name),
        }
    }

    /// A command that runs `cmd` inside the project folder on the server.
    pub fn in_dest(&self, cmd: &str) -> String {
        match &self.target {
            Target::Local(_) => format!("cd '{}' && {cmd}", self.dest()),
            Target::Ssh(host) => format!("ssh {host} 'cd {} && {cmd}'", self.dest()),
        }
    }

    /// What will happen, for the approval question.
    pub fn describe(&self) -> String {
        let to = match &self.target {
            Target::Local(_) => format!("this machine, {}", self.dest()),
            Target::Ssh(host) => format!("{host}, ~/{}", self.dest()),
        };
        format!(
            "Deploy {} from {} to {to}, start it with `{}`, and serve it at {}.",
            self.name,
            self.source.display(),
            self.start,
            self.url
        )
    }
}

/// The project must have a compose file and no secrets in its files.
pub fn check_source(src: &Path) -> Result<(), String> {
    let has_compose = [
        "compose.yaml",
        "compose.yml",
        "docker-compose.yml",
        "docker-compose.yaml",
    ]
    .iter()
    .any(|f| src.join(f).is_file());
    if !has_compose {
        return Err(format!(
            "{} has no compose.yaml; Friday deploys with Docker Compose",
            src.display()
        ));
    }
    let mut found = Vec::new();
    scan(src, src, &mut found);
    if !found.is_empty() {
        return Err(format!(
            "not deploying: these files look like they contain a key or token: {}. Move it to an environment variable.",
            found.join(", ")
        ));
    }
    Ok(())
}

fn scan(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if skipped(&name) {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            scan(root, &path, found);
        } else if e.metadata().is_ok_and(|m| m.len() < 1_000_000)
            && let Ok(text) = std::fs::read_to_string(&path)
            && crate::redact::looks_secret(&text)
        {
            found.push(
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
        }
    }
}

/// Copies `src` into `dest`, skipping `.git`, `node_modules`, build output and `.env*`.
pub fn copy_local(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for e in std::fs::read_dir(src)?.flatten() {
        let name = e.file_name();
        if skipped(&name.to_string_lossy()) {
            continue;
        }
        let (from, to) = (e.path(), dest.join(&name));
        if from.is_dir() {
            copy_local(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// The copy command for an SSH target: tar over ssh (present on macOS and Arch).
pub fn ssh_copy_command(plan: &Plan) -> Option<String> {
    let Target::Ssh(host) = &plan.target else {
        return None;
    };
    let excludes: String = SKIP.iter().map(|s| format!(" --exclude='{s}'")).collect();
    Some(format!(
        "tar -C '{}'{excludes} --exclude='.env*' -cf - . | ssh {host} 'mkdir -p {d} && tar -C {d} -xf -'",
        plan.source.display(),
        d = plan.dest()
    ))
}

/// Adds or replaces the app's line in `apps.txt`.
pub fn update_apps_file(file: &Path, plan: &Plan) -> std::io::Result<()> {
    let line = format!(
        "{} | {} | {} | {}{}",
        plan.name,
        plan.url,
        plan.in_dest(&plan.start.replace(" --build", "")),
        plan.in_dest(&plan.stop),
        plan.upstream
            .as_deref()
            .map(|u| format!(" | {u}"))
            .unwrap_or_default()
    );
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let prefix = format!("{} |", plan.name);
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| !l.trim_start().starts_with(&prefix))
        .map(String::from)
        .collect();
    lines.push(line);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, lines.join("\n") + "\n")
}

/// Runs the deploy. `approve` gets the plan and returns your answer; `run`
/// runs a shell command; `is_up` checks the address. All three are passed in
/// so tests use fakes and the CLI uses the real ones.
pub fn deploy(
    plan: &Plan,
    apps_file: &Path,
    approve: &mut dyn FnMut(&str) -> bool,
    run: &dyn Fn(&str) -> Result<(), String>,
    is_up: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    check_source(&plan.source)?;
    if !approve(&plan.describe()) {
        return Err("Not deployed: you said no.".into());
    }
    match &plan.target {
        Target::Local(_) => {
            copy_local(&plan.source, Path::new(&plan.dest())).map_err(|e| e.to_string())?
        }
        Target::Ssh(_) => run(&ssh_copy_command(plan).expect("ssh target"))?,
    }
    run(&plan.in_dest(&plan.start))?;
    update_apps_file(apps_file, plan).map_err(|e| e.to_string())?;
    // Give it a moment to come up.
    for _ in 0..10 {
        if is_up(&plan.url) {
            return Ok(format!(
                "Deployed {}: it answers at {}.",
                plan.name, plan.url
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(format!(
        "{} was started but does not answer at {} yet. Check: fridayd app \"is {} running\"",
        plan.name, plan.url, plan.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("friday-deploy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn project(root: &Path) -> PathBuf {
        let p = root.join("project");
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::create_dir_all(p.join("node_modules/x")).unwrap();
        std::fs::write(p.join("compose.yaml"), "services: {}\n").unwrap();
        std::fs::write(p.join("src/index.html"), "<h1>Coffee</h1>\n").unwrap();
        std::fs::write(p.join(".env"), "TOKEN=whatever\n").unwrap();
        std::fs::write(p.join("node_modules/x/big.js"), "x").unwrap();
        p
    }

    fn sh(cmd: &str) -> Result<(), String> {
        let ok = Command::new("sh")
            .args(["-c", cmd])
            .status()
            .map_err(|e| e.to_string())?
            .success();
        ok.then_some(()).ok_or(format!("failed: {cmd}"))
    }

    #[test]
    fn deploys_to_a_fake_server_folder() {
        let root = temp("ok");
        let src = project(&root);
        let mut plan = Plan::new(
            "coffee",
            src,
            "http://arch-laptop:8080",
            Some("127.0.0.1:3000".into()),
            Target::Local(root.join("server/apps")),
        )
        .unwrap();
        plan.start = "echo started > started.txt".into();
        let apps_file = root.join("apps.txt");
        std::fs::write(
            &apps_file,
            "coffee | http://old:1 | a | b\nother | http://h:2 | a | b\n",
        )
        .unwrap();
        let mut asked = String::new();
        let msg = deploy(
            &plan,
            &apps_file,
            &mut |q| {
                asked = q.into();
                true
            },
            &sh,
            &|_| true,
        )
        .unwrap();
        assert_eq!(
            msg,
            "Deployed coffee: it answers at http://arch-laptop:8080."
        );
        assert!(asked.starts_with("Deploy coffee from"));
        let dest = root.join("server/apps/coffee");
        assert!(dest.join("src/index.html").exists());
        assert!(
            dest.join("started.txt").exists(),
            "start command ran in the project folder"
        );
        assert!(
            !dest.join(".env").exists() && !dest.join("node_modules").exists(),
            "secrets and deps not copied"
        );
        let apps = std::fs::read_to_string(&apps_file).unwrap();
        assert_eq!(apps.lines().count(), 2, "{apps}");
        assert!(apps.contains("coffee | http://arch-laptop:8080 | cd '"));
        assert!(apps.ends_with("| 127.0.0.1:3000\n"));
        let (parsed, errors) = crate::apps::parse(&apps);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(parsed[1].upstream.as_deref(), Some("127.0.0.1:3000"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn saying_no_changes_nothing() {
        let root = temp("no");
        let plan = Plan::new(
            "coffee",
            project(&root),
            "http://h:8080",
            None,
            Target::Local(root.join("server")),
        )
        .unwrap();
        let err = deploy(&plan, &root.join("apps.txt"), &mut |_| false, &sh, &|_| {
            true
        })
        .unwrap_err();
        assert_eq!(err, "Not deployed: you said no.");
        assert!(!root.join("server").exists() && !root.join("apps.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_secrets_and_missing_compose() {
        let root = temp("checks");
        let src = project(&root);
        std::fs::write(
            src.join("src/config.js"),
            "const key = 'ghp_0123456789abcdefABCDEF0123456789abcd';\n",
        )
        .unwrap();
        let err = check_source(&src).unwrap_err();
        assert!(
            err.contains("src/config.js") && !err.contains(".env"),
            "{err}"
        );
        std::fs::remove_file(src.join("compose.yaml")).unwrap();
        assert!(check_source(&src).unwrap_err().contains("no compose.yaml"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ssh_commands_and_validation() {
        let plan = Plan::new(
            "coffee",
            PathBuf::from("/p"),
            "http://h:8080",
            None,
            Target::Ssh("arch-laptop".into()),
        )
        .unwrap();
        let copy = ssh_copy_command(&plan).unwrap();
        assert!(copy.starts_with("tar -C '/p' --exclude='.git'"));
        assert!(
            copy.ends_with("| ssh arch-laptop 'mkdir -p apps/coffee && tar -C apps/coffee -xf -'")
        );
        assert_eq!(
            plan.in_dest("docker compose down"),
            "ssh arch-laptop 'cd apps/coffee && docker compose down'"
        );
        assert!(
            Plan::new(
                "bad name",
                PathBuf::new(),
                "http://h:1",
                None,
                Target::Ssh("h".into())
            )
            .is_err()
        );
        assert!(
            Plan::new(
                "ok",
                PathBuf::new(),
                "https://h:1",
                None,
                Target::Ssh("h".into())
            )
            .is_err()
        );
        assert!(
            Plan::new(
                "ok",
                PathBuf::new(),
                "http://h:1",
                None,
                Target::Ssh("h; rm -rf ~".into())
            )
            .is_err()
        );
        assert!(
            Plan::new(
                "ok",
                PathBuf::new(),
                "http://h:1",
                Some("10.0.0.1:80".into()),
                Target::Ssh("h".into())
            )
            .is_err()
        );
    }

    #[test]
    fn not_answering_is_reported() {
        let root = temp("down");
        let mut plan = Plan::new(
            "coffee",
            project(&root),
            "http://h:8080",
            None,
            Target::Local(root.join("server")),
        )
        .unwrap();
        plan.start = "true".into();
        let err = deploy(&plan, &root.join("apps.txt"), &mut |_| true, &sh, &|_| {
            false
        })
        .unwrap_err();
        assert!(err.contains("does not answer"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
