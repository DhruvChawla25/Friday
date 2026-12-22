// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The agent registry: every AI Friday knows how to use, and detection of the
//! ones installed on this machine. Detection is local only: it looks at files
//! on disk and never runs anything or touches the network.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// What using an agent costs the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cost {
    /// Runs on this machine: unlimited and private.
    Local,
    /// Has a free tier (daily or monthly quota).
    FreeTier,
    /// Uses the user's paid plan and its limits.
    Plan,
}

/// How Friday can drive an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Control {
    /// A CLI that takes a prompt and prints the result, with no window.
    Headless,
    /// A local model server (Ollama).
    LocalServer,
    /// Only a GUI app: Friday must drive its window (last choice).
    AppOnly,
}

/// One AI Friday knows about. Adding a new AI means adding one entry to [`CATALOG`].
#[derive(Debug, Clone, Copy)]
pub struct AgentSpec {
    pub id: &'static str,
    pub name: &'static str,
    /// Executable names to look for, in order.
    pub binaries: &'static [&'static str],
    /// macOS app bundles that also count as "installed".
    pub apps: &'static [&'static str],
    pub control: Control,
    /// Argument template for a headless run. `{prompt}` and `{model}` are filled in.
    pub headless: &'static [&'static str],
    /// `true` once the headless flags were checked against the real tool on the
    /// user's Mac or in the maker's own documentation (linked at the entry).
    pub flags_verified: bool,
    pub strengths: &'static [&'static str],
    pub cost: Cost,
}

pub const CATALOG: &[AgentSpec] = &[
    AgentSpec {
        id: "claude-code",
        name: "Claude Code",
        binaries: &["claude"],
        apps: &["Claude.app"],
        control: Control::Headless,
        headless: &[
            "-p",
            "{prompt}",
            "--output-format",
            "stream-json",
            "--verbose",
        ],
        flags_verified: true,
        strengths: &["coding", "website", "planning", "refactor", "long-context"],
        cost: Cost::Plan,
    },
    AgentSpec {
        id: "opencode",
        name: "OpenCode",
        binaries: &["opencode"],
        apps: &[],
        control: Control::Headless,
        headless: &["run", "{prompt}"],
        flags_verified: true,
        strengths: &["coding", "website", "many-models", "free-models"],
        cost: Cost::FreeTier,
    },
    AgentSpec {
        id: "qwen-code",
        name: "Qwen Code",
        binaries: &["qwen"],
        apps: &[],
        control: Control::Headless,
        headless: &["-p", "{prompt}"],
        flags_verified: true,
        strengths: &["coding", "free-models"],
        cost: Cost::FreeTier,
    },
    AgentSpec {
        id: "gemini-cli",
        name: "Gemini CLI",
        binaries: &["gemini"],
        apps: &[],
        control: Control::Headless,
        headless: &["-p", "{prompt}"],
        flags_verified: true,
        strengths: &["research", "long-context", "coding"],
        cost: Cost::FreeTier,
    },
    AgentSpec {
        id: "codex",
        name: "Codex CLI",
        binaries: &["codex"],
        apps: &[],
        control: Control::Headless,
        headless: &["exec", "{prompt}"],
        flags_verified: true,
        strengths: &["coding"],
        cost: Cost::Plan,
    },
    AgentSpec {
        id: "qoder",
        name: "Qoder",
        binaries: &["qodercli"],
        apps: &["Qoder.app"],
        control: Control::Headless,
        // https://docs.qoder.com/cli/run-in-scripts (`qoder -p "..."`); anything
        // that would ask for permission is denied. The official npm package
        // installs the same CLI as `qoder` and `qodercli`
        // (https://registry.npmjs.org/@qoder-ai/qodercli/latest). Only the
        // second name is looked for: `qoder` could be the editor's launcher.
        headless: &["-p", "{prompt}"],
        flags_verified: true,
        strengths: &["coding"],
        cost: Cost::Plan,
    },
    AgentSpec {
        id: "cursor-agent",
        name: "Cursor Agent",
        binaries: &["cursor-agent"],
        apps: &["Cursor.app"],
        control: Control::Headless,
        // Not verified, so the router never picks it. On 2026-12-23
        // https://cursor.com/docs/cli/headless redirected to
        // https://docs.grok.com/build/cli/headless-scripting, which documents
        // `grok -p` and does not mention `cursor-agent`. Check
        // `cursor-agent --help` on a Mac that has it.
        headless: &["-p", "{prompt}"],
        flags_verified: false,
        strengths: &["coding"],
        cost: Cost::Plan,
    },
    AgentSpec {
        id: "copilot",
        name: "GitHub Copilot CLI",
        binaries: &["copilot"],
        apps: &[],
        control: Control::Headless,
        // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-programmatic-reference
        // `-s` prints only the answer. Without `--allow-…` flags, requests that
        // need approval are denied; Friday does not hand out blanket permission.
        headless: &["-p", "{prompt}", "-s"],
        flags_verified: true,
        strengths: &["coding"],
        cost: Cost::Plan,
    },
    AgentSpec {
        id: "aider",
        name: "Aider",
        binaries: &["aider"],
        apps: &[],
        control: Control::Headless,
        headless: &["--message", "{prompt}"],
        flags_verified: true,
        strengths: &["coding", "any-model"],
        cost: Cost::FreeTier,
    },
    AgentSpec {
        id: "ollama",
        name: "Ollama",
        binaries: &["ollama"],
        apps: &["Ollama.app"],
        control: Control::LocalServer,
        headless: &["run", "{model}", "{prompt}"],
        flags_verified: true,
        strengths: &["private", "offline", "friday-brain", "quick-question"],
        cost: Cost::Local,
    },
    AgentSpec {
        id: "lm-studio",
        name: "LM Studio",
        binaries: &["lms"],
        apps: &["LM Studio.app"],
        control: Control::LocalServer,
        // https://lmstudio.ai/docs/cli/local-models/chat: prints the answer and
        // exits. The model is always named, because without one it asks.
        headless: &["chat", "{model}", "-p", "{prompt}"],
        flags_verified: true,
        strengths: &["private", "offline"],
        cost: Cost::Local,
    },
    AgentSpec {
        id: "antigravity",
        name: "Antigravity",
        binaries: &[],
        apps: &["Antigravity.app"],
        control: Control::AppOnly,
        headless: &[],
        flags_verified: false,
        strengths: &["coding", "website"],
        cost: Cost::Plan,
    },
];

pub fn spec(id: &str) -> Option<&'static AgentSpec> {
    CATALOG.iter().find(|s| s.id == id)
}

/// An agent found on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedAgent {
    pub id: &'static str,
    pub name: &'static str,
    pub binary: Option<PathBuf>,
    pub app: Option<PathBuf>,
    pub control: Control,
    /// Friday can send it a prompt without opening a window.
    pub headless: bool,
    pub cost: Cost,
    pub strengths: &'static [&'static str],
}

/// Where to look. Built from the real system by [`Environment::from_system`],
/// or by hand in tests.
#[derive(Debug, Clone, Default)]
pub struct Environment {
    pub bin_dirs: Vec<PathBuf>,
    pub app_dirs: Vec<PathBuf>,
}

impl Environment {
    /// `PATH` plus the folders installers commonly use but that a GUI app's
    /// `PATH` often misses (Homebrew, npm, bun, cargo, ~/.local/bin, …).
    pub fn from_system() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let mut bin_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        let extra_home = [
            ".local/bin",
            ".cargo/bin",
            ".bun/bin",
            ".npm-global/bin",
            ".opencode/bin",
            ".claude/local",
            ".lmstudio/bin",
            ".volta/bin",
        ];
        bin_dirs.extend(extra_home.iter().map(|d| home.join(d)));
        bin_dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
        dedup(&mut bin_dirs);
        let app_dirs = vec![PathBuf::from("/Applications"), home.join("Applications")];
        Environment { bin_dirs, app_dirs }
    }
}

fn dedup(dirs: &mut Vec<PathBuf>) {
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
}

/// All catalogued agents that are installed, in catalog order.
pub fn detect(env: &Environment) -> Vec<DetectedAgent> {
    CATALOG
        .iter()
        .filter_map(|spec| detect_one(spec, env))
        .collect()
}

pub fn detect_one(spec: &'static AgentSpec, env: &Environment) -> Option<DetectedAgent> {
    let binary = spec
        .binaries
        .iter()
        .find_map(|name| env.bin_dirs.iter().find_map(|dir| executable_in(dir, name)));
    let app = spec
        .apps
        .iter()
        .flat_map(|a| env.app_dirs.iter().map(move |d| d.join(a)))
        .find(|p| p.is_dir());
    if binary.is_none() && app.is_none() {
        return None;
    }
    let headless =
        binary.is_some() && !spec.headless.is_empty() && spec.control != Control::AppOnly;
    Some(DetectedAgent {
        id: spec.id,
        name: spec.name,
        binary,
        app,
        control: spec.control,
        headless,
        cost: spec.cost,
        strengths: spec.strengths,
    })
}

fn executable_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| dir.join(format!("{name}.{ext}")))
            .collect()
    } else {
        vec![dir.join(name)]
    };
    candidates.into_iter().find(|p| is_executable(p))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The full argument list for a headless run (without the binary itself).
/// Returns `None` if the agent cannot run headless.
pub fn headless_args(spec: &AgentSpec, prompt: &str, model: Option<&str>) -> Option<Vec<String>> {
    if spec.headless.is_empty() || spec.control == Control::AppOnly {
        return None;
    }
    let needs_model = spec.headless.contains(&"{model}");
    if needs_model && model.is_none() {
        return None;
    }
    Some(
        spec.headless
            .iter()
            .map(|a| match *a {
                "{prompt}" => prompt.to_string(),
                "{model}" => model.unwrap_or_default().to_string(),
                other => other.to_string(),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("friday-core-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn make_executable(dir: &Path, name: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn catalog_ids_are_unique() {
        let mut ids: Vec<_> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len());
    }

    #[test]
    fn every_headless_agent_takes_a_prompt() {
        for spec in CATALOG.iter().filter(|s| !s.headless.is_empty()) {
            assert!(
                spec.headless.contains(&"{prompt}"),
                "{} has no {{prompt}}",
                spec.id
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn detects_installed_binaries_and_apps_only() {
        let bin = temp_dir("bin");
        let apps = temp_dir("apps");
        make_executable(&bin, "claude");
        make_executable(&bin, "ollama");
        std::fs::write(bin.join("qwen"), "not executable").unwrap();
        std::fs::create_dir_all(apps.join("Antigravity.app")).unwrap();

        let env = Environment {
            bin_dirs: vec![bin.clone()],
            app_dirs: vec![apps.clone()],
        };
        let found: Vec<_> = detect(&env).into_iter().map(|a| a.id).collect();
        assert_eq!(found, vec!["claude-code", "ollama", "antigravity"]);

        let ag = detect_one(spec("antigravity").unwrap(), &env).unwrap();
        assert!(!ag.headless, "app-only agents are never headless");
        let claude = detect_one(spec("claude-code").unwrap(), &env).unwrap();
        assert!(claude.headless);
        assert_eq!(claude.binary, Some(bin.join("claude")));
    }

    #[test]
    fn nothing_found_in_empty_environment() {
        assert!(detect(&Environment::default()).is_empty());
    }

    #[test]
    fn headless_args_fill_prompt_and_model() {
        let claude = spec("claude-code").unwrap();
        let args = headless_args(claude, "build a site", None).unwrap();
        assert_eq!(args[0], "-p");
        assert_eq!(args[1], "build a site");

        let ollama = spec("ollama").unwrap();
        assert_eq!(
            headless_args(ollama, "hi", None),
            None,
            "ollama needs a model"
        );
        assert_eq!(
            headless_args(ollama, "hi", Some("qwen2.5:7b")).unwrap(),
            vec!["run", "qwen2.5:7b", "hi"]
        );
        let lms = spec("lm-studio").unwrap();
        assert_eq!(headless_args(lms, "hi", None), None);
        assert_eq!(
            headless_args(lms, "hi", Some("my-model")).unwrap(),
            vec!["chat", "my-model", "-p", "hi"]
        );
        assert_eq!(
            headless_args(spec("antigravity").unwrap(), "hi", None),
            None
        );
    }

    #[test]
    fn only_checked_flags_count_as_verified() {
        let unverified: Vec<_> = CATALOG
            .iter()
            .filter(|s| !s.flags_verified)
            .map(|s| s.id)
            .collect();
        assert_eq!(unverified, vec!["cursor-agent", "antigravity"]);
        // No entry may switch off an agent's own permission checks.
        for spec in CATALOG {
            for flag in spec.headless {
                assert!(
                    !flag.contains("yolo") && !flag.contains("allow-all") && !flag.contains("skip"),
                    "{}: {flag}",
                    spec.id
                );
            }
        }
    }
}
