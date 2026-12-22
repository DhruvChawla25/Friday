// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! "open a new terminal window", "open OpenCode": opens Terminal, with one of
//! the AI tools in it if you named one. Terminal is given a folder or the
//! tool's own program to open, never a command line, so no words of yours or
//! the model's reach a shell.
//!
//! Only the app's own skill sends this action, on your words. It is not in
//! `ai/skills.json`, so the local model cannot choose it.

use crate::agents::{self, Environment};
use crate::antigravity::{CommandRunner, SystemRunner};
use serde_json::Value;
use std::path::Path;

/// The name of this action on the app's link.
pub const SKILL: &str = "open_terminal";

const TOOLS: &[&str] = &[
    "claude-code",
    "opencode",
    "qwen-code",
    "gemini-cli",
    "codex",
];

/// `args`: `tool`, one of [`TOOLS`], or nothing for a plain new window.
pub fn open(
    args: &Value,
    env: &Environment,
    home: &Path,
    runner: &dyn CommandRunner,
) -> Result<String, String> {
    let (target, done) = match args["tool"].as_str() {
        None => (home.to_path_buf(), "Opened a new Terminal window.".into()),
        Some(id) => {
            let spec = TOOLS
                .contains(&id)
                .then(|| agents::spec(id))
                .flatten()
                .ok_or("I do not know that Terminal tool.")?;
            let program = agents::detect_one(spec, env)
                .and_then(|found| found.binary)
                .ok_or(format!("{} is not installed on this Mac.", spec.name))?;
            (program, format!("Opened {} in Terminal.", spec.name))
        }
    };
    let open = [
        "-b".to_string(),
        "com.apple.Terminal".to_string(),
        target.display().to_string(),
    ];
    runner
        .run("/usr/bin/open", &open, None)
        .map_err(|_| "Terminal did not open.".to_string())?;
    Ok(done)
}

pub fn perform(args: &Value) -> Result<String, String> {
    let home = std::env::var_os("HOME").ok_or("I cannot find your home folder.")?;
    open(
        args,
        &Environment::from_system(),
        Path::new(&home),
        &SystemRunner,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake(RefCell<Vec<Vec<String>>>);

    impl CommandRunner for Fake {
        fn run(&self, program: &str, args: &[String], stdin: Option<&str>) -> Result<(), String> {
            assert_eq!((program, stdin), ("/usr/bin/open", None));
            self.0.borrow_mut().push(args.to_vec());
            Ok(())
        }
    }

    #[test]
    fn opens_a_window_or_a_known_tool_and_nothing_else() {
        use std::os::unix::fs::PermissionsExt;
        let bin = std::env::temp_dir().join(format!("friday-terminal-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("opencode");
        std::fs::write(&tool, "").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut env = Environment::from_system();
        env.bin_dirs = vec![bin.clone()];
        let runner = Fake::default();
        let ask = |args: Value| open(&args, &env, Path::new("/Users/me"), &runner);

        assert_eq!(ask(json!({})).unwrap(), "Opened a new Terminal window.");
        assert_eq!(
            ask(json!({"tool": "opencode"})).unwrap(),
            "Opened OpenCode in Terminal."
        );
        assert!(ask(json!({"tool": "/bin/sh"})).is_err());
        assert!(ask(json!({"tool": "ollama"})).is_err());
        let calls = runner.0.borrow();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0], ["-b", "com.apple.Terminal", "/Users/me"]);
        assert_eq!(calls[1][2], tool.display().to_string());
        std::fs::remove_dir_all(&bin).unwrap();
    }
}
