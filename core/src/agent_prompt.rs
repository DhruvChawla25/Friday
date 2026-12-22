// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! "ask Claude to ...", "ask Antigravity to ...", "ask Stitch to ...": puts your
//! prompt on the clipboard and opens the AI. You paste it and press Send;
//! Friday never types into another app. "ask Claude in the background to ..."
//! queues it for the `claude` command instead, and does not start it.
//!
//! The prompt is untrusted text. It travels on `pbcopy`'s stdin or into the
//! task database, never into a shell, a script or an address.
//!
//! Only the app's own skill sends this action, on your words. It is not in
//! `ai/skills.json`, so the local model cannot choose it.

use crate::agents::{self, Environment};
use crate::antigravity::{CommandRunner, SystemRunner};
use crate::tasks::Store;
use crate::{pipeline, redact};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// The name of this action on the app's link.
pub const SKILL: &str = "ask_agent";

const MAX_CHARS: usize = 8000;

struct Target {
    id: &'static str,
    name: &'static str,
    /// The app that must be there, and how `open` finds it.
    app: &'static str,
    bundle_id: &'static str,
    url: Option<&'static str>,
}

const TARGETS: &[Target] = &[
    Target {
        id: "claude",
        name: "Claude",
        app: "Claude.app",
        bundle_id: "com.anthropic.claudefordesktop",
        url: None,
    },
    Target {
        id: "antigravity",
        name: "Antigravity",
        app: "Antigravity.app",
        bundle_id: "com.google.antigravity",
        url: None,
    },
    // Opens in whichever Chrome profile was used last.
    Target {
        id: "stitch",
        name: "Stitch",
        app: "Google Chrome.app",
        bundle_id: "com.google.Chrome",
        url: Some("https://stitch.withgoogle.com"),
    },
];

/// Whether the prompt seems to hold something you would not want to leave this
/// Mac. Wider than the router's guess, which it includes: a wrong yes only
/// costs you the word "anyway".
pub fn looks_private(prompt: &str) -> bool {
    static WORDS: OnceLock<Regex> = OnceLock::new();
    let words = WORDS.get_or_init(|| {
        Regex::new(
            r"(?ix)\b(?:
                health | diagnos\w* | prescriptions? | medicines? | medications? | symptoms?
              | illness | disease | doctor'?s? | hospital | therapy | therapist | depress\w*
              | anxiety | pregnan\w* | blood\ (?:test|report|pressure)
              | (?:credit|debit)\ cards? | card\ number | cvv | ifsc | upi | salary | payslips?
              | account\ number | tax\ returns?
              | passcodes? | passwords? | passphrase | pin\ (?:code|number) | my\ pin | otp
              | api\ keys? | private\ key | recovery\ (?:code|phrase|key)s? | seed\ phrase
              | passport | aadhaar | pan\ (?:card|number) | social\ security | ssn
            )\b",
        )
        .expect("valid pattern")
    });
    pipeline::classify(prompt).private || words.is_match(prompt) || redact::looks_secret(prompt)
}

/// Queues a prompt for the `claude` command and returns the task's number.
type Queue<'a> = &'a dyn Fn(&str) -> Result<i64, String>;

/// `args`: `agent`, `prompt`, and optionally `background` and `anyway` (you
/// read the warning about private text and said to go on).
pub fn hand_over(
    args: &Value,
    env: &Environment,
    runner: &dyn CommandRunner,
    secrets: &[String],
    queue: Queue,
) -> Result<String, String> {
    let agent = args["agent"].as_str().unwrap_or_default();
    let target = TARGETS
        .iter()
        .find(|t| t.id == agent)
        .ok_or("I can ask Claude, Antigravity or Stitch.")?;
    let name = target.name;
    let typed: String = args["prompt"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(format!("What should I ask {name}?"));
    }
    if typed.chars().count() > MAX_CHARS {
        return Err(format!(
            "That is too long to hand over. The limit is {MAX_CHARS} characters."
        ));
    }
    let background = args["background"].as_bool().unwrap_or(false);
    let prompt = redact::redact(typed, secrets);
    // A masked vault value was private too, whatever the words around it.
    let private = looks_private(typed) || prompt != typed;

    if background {
        return in_background(target, &prompt, private, env, queue);
    }
    if private && !args["anyway"].as_bool().unwrap_or(false) {
        return Err(format!(
            "This looks private, and {name} would send it over the internet. Nothing was copied. \
             If you are sure, say \"ask {name} anyway to ...\" with the same words."
        ));
    }
    if !env.app_dirs.iter().any(|d| d.join(target.app).is_dir()) {
        let app = target.app.trim_end_matches(".app");
        return Err(format!("{app} is not installed. Nothing was copied."));
    }
    runner
        .run("/usr/bin/pbcopy", &[], Some(&prompt))
        .map_err(|_| "I could not copy the prompt.".to_string())?;
    let mut open = vec!["-b".to_string(), target.bundle_id.to_string()];
    open.extend(target.url.map(String::from));
    runner.run("/usr/bin/open", &open, None).map_err(|_| {
        format!("The prompt is on your clipboard, but {name} did not open. Open it yourself and paste it with Command-V.")
    })?;
    let masked = if prompt == typed {
        ""
    } else {
        " I masked a key or password in it."
    };
    Ok(format!(
        "{name} is opening and your prompt is on the clipboard: paste it with Command-V, then send it yourself.{masked}"
    ))
}

fn in_background(
    target: &Target,
    prompt: &str,
    private: bool,
    env: &Environment,
    queue: Queue,
) -> Result<String, String> {
    if target.id != "claude" {
        return Err(format!(
            "{} cannot work in the background. Ask without \"in the background\" and I will open it.",
            target.name
        ));
    }
    // Private tasks only ever run on a local model (`router::route`).
    if private {
        return Err(
            "This looks private, so I will not queue it for Claude. Private tasks stay on this Mac."
                .into(),
        );
    }
    let cli = agents::spec("claude-code").and_then(|s| agents::detect_one(s, env));
    if cli.and_then(|c| c.binary).is_none() {
        return Err("The claude command is not installed, so I cannot queue this for it.".into());
    }
    // It becomes an argument of `claude`, where a leading dash would be a flag.
    let prompt = prompt.trim_start_matches(['-', ' ']);
    if prompt.is_empty() {
        return Err("What should I ask Claude?".into());
    }
    let id = queue(prompt)?;
    Ok(format!(
        "It is in the queue for Claude as task {id}, not started yet."
    ))
}

/// The real thing: this Mac's apps, clipboard and task list.
pub fn perform(args: &Value) -> Result<String, String> {
    let secrets = crate::vault::Vault::new(
        crate::vault::KeychainStore,
        crate::vault::default_names_file(),
    )
    .values();
    let queue = |prompt: &str| {
        let path = std::env::var_os("FRIDAY_DB")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(crate::tasks::default_db_path);
        let store = Store::open(&path).map_err(|e| e.to_string())?;
        queue_for_claude(&store, prompt, crate::limits::now())
    };
    hand_over(
        args,
        &Environment::from_system(),
        &SystemRunner,
        &secrets,
        &queue,
    )
}

fn queue_for_claude(store: &Store, prompt: &str, now: i64) -> Result<i64, String> {
    let task = store.add(prompt, now).map_err(|e| e.to_string())?;
    store
        .set_agent(task.id, "claude-code", now)
        .map(|t| t.id)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::path::PathBuf;

    type Call = (String, Vec<String>, Option<String>);

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<Call>>,
        fail: Option<&'static str>,
    }

    impl CommandRunner for Fake {
        fn run(&self, program: &str, args: &[String], stdin: Option<&str>) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push((program.into(), args.to_vec(), stdin.map(String::from)));
            if self.fail == Some(program) {
                return Err("boom".into());
            }
            Ok(())
        }
    }

    /// A Mac with every app and the claude command.
    struct Mac(PathBuf);

    impl Mac {
        fn new(tag: &str) -> Mac {
            use std::os::unix::fs::PermissionsExt;
            let root =
                std::env::temp_dir().join(format!("friday-ask-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for t in TARGETS {
                std::fs::create_dir_all(root.join("apps").join(t.app)).unwrap();
            }
            std::fs::create_dir_all(root.join("bin")).unwrap();
            let cli = root.join("bin/claude");
            std::fs::write(&cli, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
            Mac(root)
        }

        fn env(&self) -> Environment {
            Environment {
                bin_dirs: vec![self.0.join("bin")],
                app_dirs: vec![self.0.join("apps")],
            }
        }
    }

    impl Drop for Mac {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn no_queue(_: &str) -> Result<i64, String> {
        panic!("must not queue")
    }

    #[test]
    fn copies_the_prompt_and_opens_the_right_app() {
        let mac = Mac::new("open");
        for (agent, open) in [
            ("claude", vec!["-b", "com.anthropic.claudefordesktop"]),
            ("antigravity", vec!["-b", "com.google.antigravity"]),
            (
                "stitch",
                vec!["-b", "com.google.Chrome", "https://stitch.withgoogle.com"],
            ),
        ] {
            let fake = Fake::default();
            // Shell and AppleScript syntax is only text here.
            let prompt = "design a page\n\"; $(rm -rf ~) `x` é";
            let args = json!({"agent": agent, "prompt": prompt});
            let said = hand_over(&args, &mac.env(), &fake, &[], &no_queue).unwrap();
            assert!(said.contains("paste it with Command-V"), "{said}");
            let calls = fake.calls.borrow();
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0].0, "/usr/bin/pbcopy");
            assert_eq!(calls[0].1, Vec::<String>::new());
            assert_eq!(calls[0].2.as_deref(), Some(prompt));
            assert_eq!(
                calls[1],
                (
                    "/usr/bin/open".into(),
                    open.iter().map(|s| s.to_string()).collect(),
                    None
                )
            );
        }
    }

    #[test]
    fn private_prompts_need_a_second_yes() {
        let mac = Mac::new("private");
        for prompt in [
            "explain my blood test",
            "why is my bank charging me",
            "is hunter2 a good password",
            "write to my doctor",
            "check sk-abcdefghijklmnopqrstuv1234",
        ] {
            let fake = Fake::default();
            let args = json!({"agent": "claude", "prompt": prompt});
            let e = hand_over(&args, &mac.env(), &fake, &[], &no_queue).unwrap_err();
            assert!(
                e.contains("looks private") && e.contains("ask Claude anyway"),
                "{e}"
            );
            assert!(fake.calls.borrow().is_empty(), "{prompt}");
        }
        let fake = Fake::default();
        let args = json!({"agent": "claude", "prompt": "is vault-value ok", "anyway": true});
        let said = hand_over(&args, &mac.env(), &fake, &["vault-value".into()], &no_queue).unwrap();
        // Going on anyway still never hands over a saved secret.
        assert_eq!(fake.calls.borrow()[0].2.as_deref(), Some("is [secret] ok"));
        assert!(said.contains("masked"));
    }

    #[test]
    fn ordinary_prompts_are_not_called_private() {
        for prompt in [
            "summarise my notes",
            "design a login page",
            "explain pinning in Rust",
            "write a healthy dinner plan",
        ] {
            assert!(!looks_private(prompt), "{prompt}");
        }
    }

    #[test]
    fn background_work_is_queued_for_claude_only() {
        let mac = Mac::new("background");
        let fake = Fake::default();
        let store = Store::in_memory().unwrap();
        let queue = |p: &str| queue_for_claude(&store, p, 1);
        let ask = |agent: &str, prompt: &str, env: &Environment| {
            let args =
                json!({"agent": agent, "prompt": prompt, "background": true, "anyway": true});
            hand_over(&args, env, &fake, &[], &queue)
        };
        let said = ask("claude", "--dangerously-skip-permissions tidy", &mac.env()).unwrap();
        assert!(said.contains("task 1, not started yet"), "{said}");
        let task = store.get(1).unwrap();
        assert_eq!(task.request, "dangerously-skip-permissions tidy");
        assert_eq!(task.agent.as_deref(), Some("claude-code"));

        assert!(
            ask("stitch", "a page", &mac.env())
                .unwrap_err()
                .contains("cannot work")
        );
        // "anyway" does not lift the rule that private tasks stay local.
        assert!(
            ask("claude", "sort my bank files", &mac.env())
                .unwrap_err()
                .contains("private")
        );
        assert!(
            ask("claude", "x", &Environment::default())
                .unwrap_err()
                .contains("not installed")
        );
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn refusals_touch_nothing() {
        let mac = Mac::new("refuse");
        let fake = Fake::default();
        let long = "a".repeat(MAX_CHARS + 1);
        for args in [
            json!({"agent": "claude"}),
            json!({"agent": "claude", "prompt": " \u{0} "}),
            json!({"agent": "claude", "prompt": long}),
            json!({"agent": "chatgpt", "prompt": "hi"}),
            json!({}),
        ] {
            assert!(hand_over(&args, &mac.env(), &fake, &[], &no_queue).is_err());
        }
        let args = json!({"agent": "stitch", "prompt": "a page"});
        let e = hand_over(&args, &Environment::default(), &fake, &[], &no_queue).unwrap_err();
        assert!(e.contains("Google Chrome is not installed"), "{e}");
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn says_what_did_happen_when_a_step_fails() {
        let mac = Mac::new("fail");
        let args = json!({"agent": "claude", "prompt": "hi"});
        let try_with = |program| {
            let fake = Fake {
                fail: Some(program),
                ..Default::default()
            };
            let e = hand_over(&args, &mac.env(), &fake, &[], &no_queue).unwrap_err();
            (e, fake.calls.borrow().len())
        };
        let (e, calls) = try_with("/usr/bin/pbcopy");
        assert!(e.contains("could not copy") && calls == 1, "{e}");
        let (e, _) = try_with("/usr/bin/open");
        assert!(
            e.contains("on your clipboard") && e.contains("did not open"),
            "{e}"
        );
    }
}
