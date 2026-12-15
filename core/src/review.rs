// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Review before push: quick local checks on the changes that are not on
//! `main` yet, and a review request for a free or local AI. The diff is
//! redacted before it goes into the request.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Looks like a key or token (never push this).
    Secret,
    /// A leftover debug print.
    Debug,
    /// A new TODO / FIXME.
    Todo,
    /// A binary file or a file with a very large change.
    Big,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Secret => "SECRET",
            Kind::Debug => "debug print",
            Kind::Todo => "new TODO",
            Kind::Big => "big change",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: Kind,
    pub file: String,
    /// The offending line (redacted) or a short note.
    pub detail: String,
}

/// More added lines than this in one file counts as a big change.
pub const BIG_FILE_LINES: usize = 1000;
/// The longest diff sent in a review request.
pub const MAX_DIFF_CHARS: usize = 60_000;

/// The changes on this branch and in the working tree compared with `base`.
pub fn diff(repo: &Path, base: &str) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "--no-color", "--no-ext-diff", base])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Checks only the added lines of a unified diff.
pub fn quick_checks(diff: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut file = String::new();
    let mut added_in_file = 0usize;
    let flush = |file: &str, added: usize, findings: &mut Vec<Finding>| {
        if added > BIG_FILE_LINES {
            findings.push(Finding {
                kind: Kind::Big,
                file: file.to_string(),
                detail: format!("{added} lines added"),
            });
        }
    };
    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ ") {
            flush(&file, added_in_file, &mut findings);
            file = path.trim_start_matches("b/").to_string();
            added_in_file = 0;
            continue;
        }
        if line.starts_with("Binary files ") {
            let name = line
                .split(" and ")
                .nth(1)
                .unwrap_or("")
                .trim_end_matches(" differ");
            findings.push(Finding {
                kind: Kind::Big,
                file: name.trim_start_matches("b/").to_string(),
                detail: "binary file".into(),
            });
            continue;
        }
        let Some(added) = line.strip_prefix('+') else {
            continue;
        };
        added_in_file += 1;
        let shown = || crate::redact::redact(added.trim(), &[]);
        if crate::redact::looks_secret(added) {
            findings.push(Finding {
                kind: Kind::Secret,
                file: file.clone(),
                detail: shown(),
            });
        } else if is_debug(added) {
            findings.push(Finding {
                kind: Kind::Debug,
                file: file.clone(),
                detail: shown(),
            });
        } else if added
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "TODO" || w == "FIXME")
        {
            findings.push(Finding {
                kind: Kind::Todo,
                file: file.clone(),
                detail: shown(),
            });
        }
    }
    flush(&file, added_in_file, &mut findings);
    findings
}

fn is_debug(line: &str) -> bool {
    let t = line.trim_start();
    [
        "console.log(",
        "dbg!(",
        "debugger;",
        "print(\"debug",
        "println!(\"debug",
        "NSLog(",
        "breakpoint()",
        "import pdb",
        "pdb.set_trace(",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

/// The request for the reviewing AI. The diff is redacted and trimmed.
pub fn request(diff: &str, findings: &[Finding]) -> String {
    let mut diff = crate::redact::redact(diff, &[]);
    if diff.chars().count() > MAX_DIFF_CHARS {
        diff = diff.chars().take(MAX_DIFF_CHARS).collect::<String>() + "\n[diff trimmed]\n";
    }
    let notes: String = findings
        .iter()
        .map(|f| format!("- {} in {}: {}\n", f.kind.label(), f.file, f.detail))
        .collect();
    format!(
        "Review this change before it is pushed. Do not edit any files: report only.\n\
         List, most important first: bugs, security problems, missing tests, and confusing code. \
         For each: the file and line, what is wrong, and a one-line fix. End with \"OK to push\" or \"Fix first\".\n\
         {}\n```diff\n{diff}```\n",
        if notes.is_empty() {
            String::new()
        } else {
            format!("Friday's quick checks already found:\n{notes}")
        }
    )
}

/// The report printed by `fridayd review`.
pub fn render(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "Quick checks: nothing found.\n".into();
    }
    let mut out = String::from("Quick checks:\n");
    for f in findings {
        out.push_str(&format!(
            "  {:<11} {}  {}\n",
            f.kind.label(),
            f.file,
            f.detail
        ));
    }
    if findings.iter().any(|f| f.kind == Kind::Secret) {
        out.push_str(
            "Do not push: remove the secret first (and rotate it if it was ever pushed).\n",
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/src/app.js b/src/app.js
--- a/src/app.js
+++ b/src/app.js
@@ -1,2 +1,5 @@
 const x = 1;
+console.log(\"here\", x);
+const token = \"ghp_0123456789abcdefABCDEF0123456789abcd\";
+// TODO: handle errors
-const y = 2;
+const y = 3;
diff --git a/logo.png b/logo.png
Binary files a/logo.png and b/logo.png differ
";

    #[test]
    fn finds_secrets_debug_todos_and_binaries() {
        let f = quick_checks(DIFF);
        let kinds: Vec<Kind> = f.iter().map(|f| f.kind).collect();
        assert_eq!(
            kinds,
            vec![Kind::Debug, Kind::Secret, Kind::Todo, Kind::Big]
        );
        assert!(
            f.iter().all(|f| !f.detail.contains("ghp_0123")),
            "secret is redacted"
        );
        assert_eq!(f[0].file, "src/app.js");
        assert_eq!(f[3].file, "logo.png");
        assert!(render(&f).contains("Do not push"));
    }

    #[test]
    fn removed_lines_and_context_are_ignored() {
        let diff = "+++ b/a.rs\n-// TODO old\n dbg!(x);\n+let y = 2;\n+// list the TODOs later\n";
        assert!(quick_checks(diff).is_empty());
        assert_eq!(render(&[]), "Quick checks: nothing found.\n");
    }

    #[test]
    fn big_files_are_flagged() {
        let mut diff = String::from("+++ b/big.json\n");
        for i in 0..=BIG_FILE_LINES {
            diff.push_str(&format!("+{i}\n"));
        }
        let f = quick_checks(&diff);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].detail, format!("{} lines added", BIG_FILE_LINES + 1));
    }

    #[test]
    fn request_is_redacted_and_trimmed() {
        let r = request(DIFF, &quick_checks(DIFF));
        assert!(r.contains("Do not edit any files"));
        assert!(!r.contains("ghp_0123") && r.contains("[secret]"));
        assert!(r.contains("- SECRET in src/app.js"));
        let huge = "+x\n".repeat(MAX_DIFF_CHARS);
        assert!(request(&huge, &[]).contains("[diff trimmed]"));
    }

    #[test]
    fn diff_against_a_real_repo() {
        let dir = std::env::temp_dir().join(format!("friday-review-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(&dir)
                    .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success(),
                "{args:?}"
            );
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.py"), "x = 1\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);
        std::fs::write(dir.join("a.py"), "x = 1\nimport pdb\n").unwrap();
        let d = diff(&dir, "main").unwrap();
        assert_eq!(quick_checks(&d).first().map(|f| f.kind), Some(Kind::Debug));
        assert!(diff(&dir, "no-such-branch").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
