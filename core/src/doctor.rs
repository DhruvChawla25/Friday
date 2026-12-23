// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd doctor`: checks Friday's setup and says what to fix. The checks
//! take their facts as input (gathered by the command), so the advice is
//! testable on its own.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub level: Level,
    pub detail: String,
    /// What to do about a warning or failure.
    pub fix: Option<String>,
}

/// The facts the checks look at.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// Number of tasks, or why the store could not be opened.
    pub store: Option<Result<usize, String>>,
    /// (playbooks loaded, problems).
    pub playbooks: (usize, Vec<String>),
    /// (apps listed, problems in apps.txt).
    pub apps: (usize, Vec<String>),
    /// (exams listed, problems in exams.txt).
    pub exams: (usize, Vec<String>),
    /// Names of the AIs found that Friday can run headless.
    pub agents: Vec<String>,
    /// Ollama answered on 127.0.0.1:11434.
    pub ollama_up: bool,
    /// The Friday server's address and whether it answered, if one is set up.
    pub server: Option<(String, bool)>,
}

fn check(name: &'static str, level: Level, detail: impl Into<String>, fix: Option<&str>) -> Check {
    Check {
        name,
        level,
        detail: detail.into(),
        fix: fix.map(String::from),
    }
}

fn problems(name: &'static str, file: &str, n: usize, errs: &[String], none_fix: &str) -> Check {
    match (n, errs.is_empty()) {
        (_, false) => Check {
            name,
            level: Level::Warn,
            detail: format!("{n} read, {} problem(s): {}", errs.len(), errs[0]),
            fix: Some(format!("Fix the lines named in {file}")),
        },
        (0, true) => check(name, Level::Ok, format!("none in {file}"), Some(none_fix)),
        (n, true) => check(name, Level::Ok, format!("{n} in {file}"), None),
    }
}

pub fn run(f: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    out.push(match &f.store {
        Some(Ok(n)) => check("Task store", Level::Ok, format!("{n} task(s)"), None),
        Some(Err(e)) => check(
            "Task store",
            Level::Fail,
            e.clone(),
            Some("Check that Friday's data folder is writable"),
        ),
        None => check(
            "Task store",
            Level::Fail,
            "not opened",
            Some("Check that Friday's data folder is writable"),
        ),
    });
    out.push(if f.agents.is_empty() {
        check(
            "AIs",
            Level::Fail,
            "none Friday can run",
            Some("Install Claude Code, OpenCode or Ollama, then run fridayd status"),
        )
    } else {
        check("AIs", Level::Ok, f.agents.join(", "), None)
    });
    out.push(if f.ollama_up {
        check(
            "Friday brain",
            Level::Ok,
            "Ollama answers on 127.0.0.1:11434",
            None,
        )
    } else {
        check(
            "Friday brain",
            Level::Warn,
            "Ollama is not running",
            Some("Start Ollama and run: ollama pull qwen2.5:7b-instruct (private tasks need it)"),
        )
    });
    let (n, errs) = &f.playbooks;
    out.push(if !errs.is_empty() {
        check(
            "Playbooks",
            Level::Warn,
            format!("{n} loaded, {} skipped: {}", errs.len(), errs[0]),
            Some("Fix the playbook header named above"),
        )
    } else if *n == 0 {
        check(
            "Playbooks",
            Level::Warn,
            "none found",
            Some("Set FRIDAY_PLAYBOOKS to the ai/playbooks folder"),
        )
    } else {
        check("Playbooks", Level::Ok, format!("{n} loaded"), None)
    });
    out.push(problems(
        "Apps",
        "apps.txt",
        f.apps.0,
        &f.apps.1,
        "Optional: list your apps to open them by name (see core/src/apps.rs)",
    ));
    out.push(problems(
        "Exams",
        "exams.txt",
        f.exams.0,
        &f.exams.1,
        "Optional: add \"YYYY-MM-DD Subject\" lines for fridayd plan",
    ));
    out.push(match &f.server {
        None => check(
            "Friday server",
            Level::Ok,
            "not set up (optional)",
            Some("Later: fridayd server connect http://<laptop>:7341"),
        ),
        Some((addr, true)) => check("Friday server", Level::Ok, format!("{addr} answers"), None),
        Some((addr, false)) => check(
            "Friday server",
            Level::Warn,
            format!("{addr} does not answer"),
            Some("Is the laptop on and in Tailscale? On it: systemctl --user status fridayd"),
        ),
    });
    out
}

/// The report, one line per check plus the fixes.
pub fn render(checks: &[Check]) -> String {
    let mut out = String::new();
    for c in checks {
        let mark = match c.level {
            Level::Ok => "ok  ",
            Level::Warn => "WARN",
            Level::Fail => "FAIL",
        };
        out.push_str(&format!("{mark} {:<14} {}\n", c.name, c.detail));
        if c.level != Level::Ok
            && let Some(fix) = &c.fix
        {
            out.push_str(&format!("     → {fix}\n"));
        }
    }
    let fails = checks.iter().filter(|c| c.level == Level::Fail).count();
    let warns = checks.iter().filter(|c| c.level == Level::Warn).count();
    out.push_str(&match (fails, warns) {
        (0, 0) => "Everything looks good.\n".to_string(),
        (0, w) => format!("{w} warning(s); Friday works, with less.\n"),
        (f, _) => format!("{f} problem(s) to fix before Friday can work.\n"),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Facts {
        Facts {
            store: Some(Ok(12)),
            playbooks: (5, vec![]),
            apps: (2, vec![]),
            exams: (0, vec![]),
            agents: vec!["Claude Code".into(), "Ollama".into()],
            ollama_up: true,
            server: Some(("100.101.102.103:7341".into(), true)),
        }
    }

    #[test]
    fn healthy_setup() {
        let text = render(&run(&healthy()));
        assert!(
            text.starts_with("ok   Task store     12 task(s)\n"),
            "{text}"
        );
        assert!(text.contains("ok   Exams          none in exams.txt\n"));
        assert!(!text.contains("→"), "no fixes when all is ok");
        assert!(text.ends_with("Everything looks good.\n"));
    }

    #[test]
    fn warnings_and_failures_say_what_to_do() {
        let mut f = healthy();
        f.agents.clear();
        f.ollama_up = false;
        f.apps = (1, vec!["line 2: expected ...".into()]);
        f.server = Some(("100.101.102.103:7341".into(), false));
        let checks = run(&f);
        let level = |name: &str| checks.iter().find(|c| c.name == name).unwrap().level;
        assert_eq!(level("AIs"), Level::Fail);
        assert_eq!(level("Friday brain"), Level::Warn);
        assert_eq!(level("Apps"), Level::Warn);
        assert_eq!(level("Friday server"), Level::Warn);
        let text = render(&checks);
        assert!(
            text.contains("FAIL AIs            none Friday can run\n     → Install Claude Code")
        );
        assert!(text.contains("→ Start Ollama"));
        assert!(text.ends_with("1 problem(s) to fix before Friday can work.\n"));
    }

    #[test]
    fn store_errors_fail() {
        let mut f = healthy();
        f.store = Some(Err("database: unable to open".into()));
        assert_eq!(run(&f)[0].level, Level::Fail);
        f.store = None;
        assert_eq!(run(&f)[0].level, Level::Fail);
        let mut w = healthy();
        w.ollama_up = false;
        assert!(render(&run(&w)).ends_with("1 warning(s); Friday works, with less.\n"));
    }
}
