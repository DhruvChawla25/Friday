// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The secrets vault. Values live in the system keychain (macOS Keychain,
//! Linux Secret Service) and are never printed. Prompts refer to a secret as
//! `vault:<name>`; Friday swaps in the value only when it starts the agent,
//! as an environment variable.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The keychain service name every Friday secret is stored under.
pub const SERVICE: &str = "com.dhruvchawla.friday.vault";

#[derive(Debug)]
pub enum Error {
    BadName(String),
    NotFound(String),
    Store(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadName(n) => write!(
                f,
                "\"{n}\" is not a valid secret name (use letters, digits, - and _, up to 64)"
            ),
            Error::NotFound(n) => write!(f, "no secret called \"{n}\""),
            Error::Store(e) => write!(f, "keychain: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Where secret values are kept.
pub trait SecretStore: Send + Sync {
    fn set(&self, name: &str, value: &str) -> Result<(), Error>;
    fn get(&self, name: &str) -> Result<String, Error>;
    fn delete(&self, name: &str) -> Result<(), Error>;
}

/// Names are letters, digits, `-` and `_` (so `vault:<name>` is unambiguous).
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The system keychain, through the `keyring` crate.
pub struct KeychainStore;

impl KeychainStore {
    fn entry(name: &str) -> Result<keyring::Entry, Error> {
        keyring::Entry::new(SERVICE, name).map_err(|e| Error::Store(e.to_string()))
    }
}

impl SecretStore for KeychainStore {
    fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        Self::entry(name)?
            .set_password(value)
            .map_err(|e| Error::Store(e.to_string()))
    }
    fn get(&self, name: &str) -> Result<String, Error> {
        Self::entry(name)?.get_password().map_err(|e| match e {
            keyring::Error::NoEntry => Error::NotFound(name.into()),
            e => Error::Store(e.to_string()),
        })
    }
    fn delete(&self, name: &str) -> Result<(), Error> {
        Self::entry(name)?.delete_credential().map_err(|e| match e {
            keyring::Error::NoEntry => Error::NotFound(name.into()),
            e => Error::Store(e.to_string()),
        })
    }
}

/// An in-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<String, String>>);

impl SecretStore for MemoryStore {
    fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        self.0.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
    fn get(&self, name: &str) -> Result<String, Error> {
        self.0
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .ok_or_else(|| Error::NotFound(name.into()))
    }
    fn delete(&self, name: &str) -> Result<(), Error> {
        self.0
            .lock()
            .unwrap()
            .remove(name)
            .map(|_| ())
            .ok_or_else(|| Error::NotFound(name.into()))
    }
}

/// The vault: a store for values plus a plain list of names (keychains cannot
/// list entries portably). The names file never contains a value.
pub struct Vault<S: SecretStore> {
    store: S,
    names_file: PathBuf,
}

/// `vault-names.txt` next to the task database.
pub fn default_names_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("vault-names.txt")
}

impl<S: SecretStore> Vault<S> {
    pub fn new(store: S, names_file: PathBuf) -> Self {
        Vault { store, names_file }
    }

    pub fn names(&self) -> Vec<String> {
        std::fs::read_to_string(&self.names_file)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| valid_name(l))
            .map(String::from)
            .collect()
    }

    fn write_names(&self, names: &[String]) -> Result<(), Error> {
        if let Some(dir) = self.names_file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::Store(e.to_string()))?;
        }
        let mut text = names.join("\n");
        text.push('\n');
        std::fs::write(&self.names_file, text).map_err(|e| Error::Store(e.to_string()))
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        if !valid_name(name) {
            return Err(Error::BadName(name.into()));
        }
        self.store.set(name, value)?;
        let mut names = self.names();
        if !names.iter().any(|n| n == name) {
            names.push(name.into());
            names.sort();
            self.write_names(&names)?;
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> Result<String, Error> {
        if !valid_name(name) {
            return Err(Error::BadName(name.into()));
        }
        self.store.get(name)
    }

    pub fn delete(&self, name: &str) -> Result<(), Error> {
        let result = self.store.delete(name);
        let names: Vec<String> = self.names().into_iter().filter(|n| n != name).collect();
        self.write_names(&names)?;
        result
    }

    /// Every stored value, for redaction (T23). Missing entries are skipped.
    pub fn values(&self) -> Vec<String> {
        self.names()
            .iter()
            .filter_map(|n| self.store.get(n).ok())
            .collect()
    }
}

/// The `vault:<name>` references in a prompt, in order, without repeats.
pub fn references(prompt: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (i, _) in prompt.match_indices("vault:") {
        let rest = &prompt[i + 6..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        if valid_name(name) && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// The environment variable a referenced secret is passed in:
/// `vault:vercel-token` → `FRIDAY_SECRET_VERCEL_TOKEN`.
pub fn env_name(name: &str) -> String {
    format!("FRIDAY_SECRET_{}", name.to_uppercase().replace('-', "_"))
}

/// Resolves the prompt's references into environment variables for the agent.
/// The prompt itself keeps `vault:<name>`, so the value never enters it.
pub fn env_for<S: SecretStore>(
    vault: &Vault<S>,
    prompt: &str,
) -> Result<Vec<(String, String)>, Error> {
    references(prompt)
        .into_iter()
        .map(|n| vault.get(&n).map(|v| (env_name(&n), v)))
        .collect()
}

/// `fridayd secret set|list|delete`. `read_value` asks for the value without
/// echoing it (it is never taken from the command line, so it stays out of
/// shell history).
pub fn run_cli<S: SecretStore>(
    vault: &Vault<S>,
    args: &[String],
    read_value: &mut dyn FnMut() -> Option<String>,
) -> Result<String, String> {
    let usage = "USAGE:\n  fridayd secret set <name>     (asks for the value)\n  fridayd secret list\n  fridayd secret delete <name>\n";
    let name = || args.get(1).cloned().ok_or_else(|| usage.to_string());
    match args.first().map(String::as_str) {
        Some("set") => {
            let name = name()?;
            if !valid_name(&name) {
                return Err(Error::BadName(name).to_string());
            }
            let value = read_value()
                .filter(|v| !v.is_empty())
                .ok_or("no value given")?;
            vault
                .set(&name, value.trim_end_matches(['\n', '\r']))
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Saved {name}. Use it in a request as vault:{name}.\n"
            ))
        }
        Some("list") => {
            let names = vault.names();
            Ok(if names.is_empty() {
                "No secrets saved. Add one with: fridayd secret set <name>\n".into()
            } else {
                names.iter().map(|n| format!("vault:{n}\n")).collect()
            })
        }
        Some("delete") => {
            let name = name()?;
            vault.delete(&name).map_err(|e| e.to_string())?;
            Ok(format!("Deleted {name}.\n"))
        }
        _ => Err(usage.into()),
    }
}

/// Reads a line from the terminal without echoing it (Unix), or from stdin.
pub fn read_hidden(prompt: &str) -> Option<String> {
    use std::io::{BufRead, Write};
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    #[cfg(unix)]
    let restore = hide_input();
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    #[cfg(unix)]
    if let Some(saved) = restore {
        unsafe {
            libc::tcsetattr(0, libc::TCSANOW, &saved);
        }
        eprintln!();
    }
    read.ok().filter(|n| *n > 0).map(|_| line)
}

#[cfg(unix)]
fn hide_input() -> Option<libc::termios> {
    unsafe {
        if libc::isatty(0) != 1 {
            return None;
        }
        let mut term: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut term) != 0 {
            return None;
        }
        let saved = term;
        term.c_lflag &= !libc::ECHO;
        libc::tcsetattr(0, libc::TCSANOW, &term);
        Some(saved)
    }
}

/// True when `path` holds no secret values (used by tests on the names file).
pub fn file_has_no_values(path: &Path, values: &[&str]) -> bool {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    values.iter().all(|v| !text.contains(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(tag: &str) -> Vault<MemoryStore> {
        let file = std::env::temp_dir()
            .join(format!("friday-vault-{tag}-{}", std::process::id()))
            .join("vault-names.txt");
        let _ = std::fs::remove_file(&file);
        Vault::new(MemoryStore::default(), file)
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn set_list_delete_never_prints_values() {
        let v = vault("cli");
        let secret = "sk-test-1234567890abcdef";
        let mut input = || Some(format!("{secret}\n"));
        let out = run_cli(&v, &args(&["set", "openai"]), &mut input).unwrap();
        assert_eq!(out, "Saved openai. Use it in a request as vault:openai.\n");
        assert_eq!(v.get("openai").unwrap(), secret, "newline trimmed");
        let list = run_cli(&v, &args(&["list"]), &mut || None).unwrap();
        assert_eq!(list, "vault:openai\n");
        assert!(!out.contains(secret) && !list.contains(secret));
        assert!(file_has_no_values(&v.names_file, &[secret]));
        run_cli(&v, &args(&["delete", "openai"]), &mut || None).unwrap();
        assert!(v.names().is_empty());
        assert!(matches!(v.get("openai"), Err(Error::NotFound(_))));
    }

    #[test]
    fn bad_names_and_empty_values_are_refused() {
        let v = vault("bad");
        assert!(run_cli(&v, &args(&["set", "has space"]), &mut || Some("x".into())).is_err());
        assert!(run_cli(&v, &args(&["set", "ok"]), &mut || Some(String::new())).is_err());
        assert!(
            run_cli(&v, &args(&["set"]), &mut || None)
                .unwrap_err()
                .contains("USAGE")
        );
        assert!(run_cli(&v, &args(&["delete", "nope"]), &mut || None).is_err());
        assert!(valid_name("vercel-token_2") && !valid_name("a:b") && !valid_name(""));
    }

    #[test]
    fn prompts_refer_by_name_and_values_go_in_env() {
        let v = vault("refs");
        v.set("vercel-token", "tok-abc").unwrap();
        let prompt = "Deploy with vault:vercel-token. Then vault:vercel-token again, not vault:";
        assert_eq!(references(prompt), vec!["vercel-token"]);
        let env = env_for(&v, prompt).unwrap();
        assert_eq!(
            env,
            vec![("FRIDAY_SECRET_VERCEL_TOKEN".into(), "tok-abc".into())]
        );
        assert!(env_for(&v, "use vault:missing").is_err());
        assert_eq!(v.values(), vec!["tok-abc".to_string()]);
    }

    #[test]
    fn names_stay_sorted_and_unique() {
        let v = vault("names");
        v.set("b", "1").unwrap();
        v.set("a", "2").unwrap();
        v.set("b", "3").unwrap();
        assert_eq!(v.names(), vec!["a", "b"]);
        assert_eq!(v.get("b").unwrap(), "3");
    }
}
