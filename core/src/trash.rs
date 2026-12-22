// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Emptying the Trash. It cannot be undone, so the local model can only make
//! Friday *offer* it ([`offer`]): how many items there are, and the sentence
//! that empties it. [`confirm`] does it, and only the app calls that, with
//! words you typed or said yourself; they never pass through the model. The
//! offer holds for two minutes, once, and only for the items it counted.
//!
//! Finder does the work: it knows the Trash of every disk, and reading
//! `~/.Trash` would need Full Disk Access.

use crate::limits;
use serde_json::{Value, json};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The same words are in `TrashSkill.swift`.
pub const SENTENCE: &str = "empty the trash for good";
/// The reply when it is done, and only then.
pub const EMPTIED: &str = "The Trash is empty.";
/// How long an offer holds, in seconds.
const HOLDS: i64 = 120;

const LIST: &str =
    "tell application \"Finder\" to get {count of items of trash, name of items of trash}";
const EMPTY: &str = "tell application \"Finder\" to empty trash";
// Looking, emptying and looking again must fit in the app's 30 seconds.
const LIST_LIMIT: Duration = Duration::from_secs(8);
const EMPTY_LIMIT: Duration = Duration::from_secs(12);

/// Runs one of the two scripts above and returns what it printed.
type Finder<'a> = &'a dyn Fn(&str) -> Option<String>;

struct Offer {
    at: i64,
    /// What was in the Trash, so nothing you did not hear about is deleted.
    listing: String,
}

/// The one offer that may be open. Kept in memory: a restart forgets it.
#[derive(Default)]
pub struct Trash(Mutex<Option<Offer>>);

static TRASH: Trash = Trash(Mutex::new(None));

impl Trash {
    fn set(&self, offer: Option<Offer>) -> Option<Offer> {
        let mut open = self.0.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut open, offer)
    }

    /// Says what is in the Trash and how to empty it. Deletes nothing.
    pub fn offer(&self, finder: Finder, now: i64) -> Result<String, String> {
        self.set(None);
        let (count, listing) = look(finder)?;
        if count == 0 {
            return Ok("The Trash is already empty.".into());
        }
        self.set(Some(Offer { at: now, listing }));
        Ok(format!(
            "The Trash has {}. Emptying it cannot be undone. To do it, say \"{SENTENCE}\".",
            items(count)
        ))
    }

    /// Empties the Trash if `words` are the sentence and answer an open offer.
    /// Otherwise it only makes an offer.
    pub fn confirm(&self, words: &str, finder: Finder, now: i64) -> Result<String, String> {
        if words != SENTENCE {
            return Err(format!("To empty the Trash, say exactly \"{SENTENCE}\"."));
        }
        let Some(offer) = self
            .set(None)
            .filter(|o| (0..=HOLDS).contains(&(now - o.at)))
        else {
            return self.offer(finder, now);
        };
        if look(finder)?.1 != offer.listing {
            return self
                .offer(finder, now)
                .map(|text| format!("The Trash has changed since you asked. {text}"));
        }
        finder(EMPTY);
        // Look instead of trusting the script: Finder may still be at it.
        match look(finder)? {
            (0, _) => Ok(EMPTIED.into()),
            (left, _) => Err(format!(
                "The Trash still has {}. Finder is not done, is asking you something, or could not delete them.",
                items(left)
            )),
        }
    }
}

fn items(count: u64) -> String {
    match count {
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

/// `3, a.txt, b, c.png` → 3 and the whole line.
fn look(finder: Finder) -> Result<(u64, String), String> {
    finder(LIST)
        .and_then(|listing| {
            let count = listing.split(',').next()?.trim().parse().ok()?;
            Some((count, listing))
        })
        .ok_or("I cannot see the Trash. Friday Core needs permission to control Finder, in System Settings, Privacy & Security, Automation.".into())
}

/// The model's `empty_trash`, whatever its arguments.
pub fn offer() -> Result<String, String> {
    TRASH.offer(&osascript, limits::now())
}

/// Your own words, from the app.
pub fn confirm(words: &str) -> Result<String, String> {
    TRASH.confirm(words, &osascript, limits::now())
}

/// `{"op": "trash.empty", "request": "<your words>"}`. An operation of its own,
/// so no skill name the model could write leads here. `None` for other operations.
pub fn answer(message: &[u8], confirm: &dyn Fn(&str) -> Result<String, String>) -> Option<Value> {
    let message: Value = serde_json::from_slice(message).ok()?;
    if message["op"] != "trash.empty" {
        return None;
    }
    Some(
        match confirm(message["request"].as_str().unwrap_or_default()) {
            Ok(text) => json!({"ok": true, "result": text}),
            Err(error) => json!({"ok": false, "error": error}),
        },
    )
}

/// Reads while it waits: the names in a full Trash do not fit in a pipe.
fn osascript(script: &str) -> Option<String> {
    let limit = if script == EMPTY {
        EMPTY_LIMIT
    } else {
        LIST_LIMIT
    };
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        out.read_to_string(&mut text).ok().map(|_| text)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = reader.join().ok().flatten();
                return text.filter(|_| status.success());
            }
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A Finder with these items, which counts how often it emptied the Trash.
    struct Fake {
        names: RefCell<Vec<&'static str>>,
        emptied: RefCell<u32>,
        stuck: bool,
    }

    impl Fake {
        fn new(names: &[&'static str]) -> Self {
            Fake {
                names: RefCell::new(names.to_vec()),
                emptied: RefCell::new(0),
                stuck: false,
            }
        }

        fn run(&self, script: &str) -> Option<String> {
            if script == EMPTY {
                *self.emptied.borrow_mut() += 1;
                if !self.stuck {
                    self.names.borrow_mut().clear();
                }
                return Some(String::new());
            }
            assert_eq!(script, LIST);
            let names = self.names.borrow();
            Some(format!("{}, {}\n", names.len(), names.join(", ")))
        }
    }

    #[test]
    fn asking_only_counts() {
        let (trash, finder) = (Trash::default(), Fake::new(&["a", "b"]));
        for _ in 0..3 {
            let text = trash.offer(&|s| finder.run(s), 0).unwrap();
            assert!(
                text.contains("2 items") && text.contains(SENTENCE),
                "{text}"
            );
        }
        assert_eq!(*finder.emptied.borrow(), 0);
        let nothing = Trash::default().offer(&|s| Fake::new(&[]).run(s), 0);
        assert_eq!(nothing.unwrap(), "The Trash is already empty.");
    }

    #[test]
    fn the_sentence_empties_it_once() {
        let (trash, finder) = (Trash::default(), Fake::new(&["a"]));
        let run = |s: &str| finder.run(s);
        assert!(trash.offer(&run, 0).unwrap().contains("1 item."));
        assert_eq!(
            trash.confirm(SENTENCE, &run, HOLDS).unwrap(),
            "The Trash is empty."
        );
        finder.names.borrow_mut().push("a");
        // The offer is used up, so the same words only ask again.
        assert!(
            trash
                .confirm(SENTENCE, &run, HOLDS)
                .unwrap()
                .contains("1 item")
        );
        assert_eq!(*finder.emptied.borrow(), 1);
    }

    #[test]
    fn nothing_else_does() {
        let (trash, finder) = (Trash::default(), Fake::new(&["a"]));
        let run = |s: &str| finder.run(s);
        // Without an offer, or with an old one, the sentence only asks.
        assert!(trash.confirm(SENTENCE, &run, 0).is_ok());
        assert!(trash.confirm(SENTENCE, &run, HOLDS + 1).is_ok());
        // A clock set back does not stretch an offer.
        assert!(trash.confirm(SENTENCE, &run, 0).is_ok());
        for words in ["", "yes", "empty the trash", "Empty the trash for good now"] {
            assert!(trash.confirm(words, &run, 0).is_err(), "{words}");
        }
        assert_eq!(*finder.emptied.borrow(), 0);
    }

    #[test]
    fn new_items_need_a_new_yes() {
        let (trash, finder) = (Trash::default(), Fake::new(&["a"]));
        let run = |s: &str| finder.run(s);
        trash.offer(&run, 0).unwrap();
        *finder.names.borrow_mut() = vec!["thesis.pdf"];
        let text = trash.confirm(SENTENCE, &run, 1).unwrap();
        assert!(text.contains("has changed"), "{text}");
        assert_eq!(*finder.emptied.borrow(), 0);
    }

    #[test]
    fn leftovers_and_a_silent_finder_are_told() {
        let mut finder = Fake::new(&["locked"]);
        finder.stuck = true;
        let trash = Trash::default();
        trash.offer(&|s| finder.run(s), 0).unwrap();
        let left = trash.confirm(SENTENCE, &|s| finder.run(s), 1).unwrap_err();
        assert!(left.contains("still has 1 item"), "{left}");
        assert!(
            trash
                .offer(&|_| None, 0)
                .unwrap_err()
                .contains("Automation")
        );
        assert!(trash.offer(&|_| Some("missing value".into()), 0).is_err());
    }

    #[test]
    fn only_its_own_operation_confirms() {
        let confirm = |words: &str| Ok(words.to_string());
        let ask = |m: &str| answer(m.as_bytes(), &confirm);
        assert_eq!(
            ask(r#"{"op":"trash.empty","request":"x"}"#).unwrap(),
            json!({"ok": true, "result": "x"})
        );
        assert_eq!(ask(r#"{"op":"act","skill":"trash.empty"}"#), None);
        assert_eq!(ask("nope"), None);
        let no = answer(br#"{"op":"trash.empty"}"#, &|_| Err("no".into())).unwrap();
        assert_eq!(no, json!({"ok": false, "error": "no"}));
    }
}
