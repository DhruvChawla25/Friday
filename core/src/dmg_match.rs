// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! "install Notion" → `Notion-4.2.1-arm64.dmg`. Only looks at file names;
//! [`crate::installer`] checks what is inside. When several files fit equally
//! well the answer is a question, never a guess.

/// Words in a disk image's name that do not say which app it is.
const NOISE: [&str; 24] = [
    "aarch64",
    "apple",
    "arm",
    "arm64",
    "darwin",
    "dmg",
    "installer",
    "intel",
    "latest",
    "mac",
    "macos",
    "osx",
    "release",
    "setup",
    "silicon",
    "stable",
    "universal",
    "universal2",
    "x64",
    "x86",
    "amd64",
    "signed",
    "notarized",
    "copy",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    One(String),
    /// Equally good; you choose.
    Several(Vec<String>),
    None,
}

/// Lowercase words of letters and digits.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// "4", "2b1", "v4".
fn is_version(word: &str) -> bool {
    word.trim_start_matches('v')
        .starts_with(|c: char| c.is_ascii_digit())
}

fn without_dmg(name: &str) -> &str {
    match name.char_indices().rev().nth(3) {
        Some((i, _)) if name[i..].eq_ignore_ascii_case(".dmg") => &name[..i],
        _ => name,
    }
}

/// How well a file fits, best first. `None`: not at all.
fn rank(file: &str, asked: &str) -> Option<u8> {
    let stem = without_dmg(file);
    let asked = without_dmg(asked);
    if stem.to_lowercase() == asked.to_lowercase() {
        return Some(0);
    }
    let query = words(asked).concat();
    if query.is_empty() {
        return None;
    }
    let all = words(stem);
    if all.concat() == query {
        return Some(1);
    }
    let named: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|w| !NOISE.contains(w) && !is_version(w))
        .collect();
    if named.concat() == query {
        return Some(2);
    }
    let long = query.chars().count();
    if long >= 2 && (0..all.len()).any(|i| all[i..].concat().starts_with(&query)) {
        return Some(3);
    }
    // "chrome" is in "googlechrome.dmg".
    (long >= 4 && all.concat().contains(&query)).then_some(4)
}

/// The words you used for the app, without "the" and "app" around them.
pub fn app_words(text: &str) -> String {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while words.len() > 1 && ["the", "my"].contains(&words[0].to_lowercase().as_str()) {
        words.remove(0);
    }
    while words.len() > 1 && words[words.len() - 1].eq_ignore_ascii_case("app") {
        words.pop();
    }
    words.join(" ")
}

/// The disk image in `files` that `asked` means.
pub fn choose(files: &[String], asked: &str) -> Match {
    let ranked: Vec<(u8, &String)> = files
        .iter()
        .filter_map(|f| Some((rank(f, asked)?, f)))
        .collect();
    let Some(best) = ranked.iter().map(|(r, _)| *r).min() else {
        return Match::None;
    };
    let mut fits: Vec<String> = ranked
        .into_iter()
        .filter(|(r, _)| *r == best)
        .map(|(_, f)| f.clone())
        .collect();
    fits.sort();
    if fits.len() == 1 {
        Match::One(fits.remove(0))
    } else {
        Match::Several(fits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(files: &[&str], asked: &str) -> Match {
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        choose(&files, asked)
    }

    fn one(name: &str) -> Match {
        Match::One(name.into())
    }

    #[test]
    fn versions_and_chips_do_not_matter() {
        let files = [
            "Notion-4.2.1-arm64.dmg",
            "Notion Calendar-1.9.dmg",
            "googlechrome.dmg",
            "VSCode-darwin-universal.dmg",
            "7-Zip.DMG",
            "barcode.dmg",
        ];
        assert_eq!(pick(&files, "notion"), one("Notion-4.2.1-arm64.dmg"));
        assert_eq!(
            pick(&files, "Notion Calendar"),
            one("Notion Calendar-1.9.dmg")
        );
        assert_eq!(pick(&files, "calendar"), one("Notion Calendar-1.9.dmg"));
        assert_eq!(pick(&files, "Google Chrome"), one("googlechrome.dmg"));
        assert_eq!(pick(&files, "chrome"), one("googlechrome.dmg"));
        assert_eq!(pick(&files, "vs code"), one("VSCode-darwin-universal.dmg"));
        assert_eq!(pick(&files, "7zip"), one("7-Zip.DMG"));
        assert_eq!(pick(&files, "slack"), Match::None);
        assert_eq!(pick(&files, "a"), Match::None);
        assert_eq!(pick(&files, "../"), Match::None);
        assert_eq!(pick(&files, ""), Match::None);
    }

    #[test]
    fn several_fits_are_a_question_until_you_name_the_file() {
        let files = ["Notion-4.1.dmg", "Notion-4.2.dmg", "Notion-4.2 (1).dmg"];
        assert!(matches!(pick(&files, "notion"), Match::Several(f) if f.len() == 3));
        assert_eq!(pick(&files, "notion-4.2.dmg"), one("Notion-4.2.dmg"));
        assert_eq!(pick(&files, "Notion 4.1"), one("Notion-4.1.dmg"));
        assert_eq!(pick(&files, "Notion-4.2 (1)"), one("Notion-4.2 (1).dmg"));
    }

    #[test]
    fn filler_words_are_dropped() {
        assert_eq!(app_words("the  Notion app"), "Notion");
        assert_eq!(app_words("app"), "app");
        assert_eq!(app_words("Cash App.dmg"), "Cash App.dmg");
        assert_eq!(without_dmg("é.dmg"), "é");
        assert_eq!(without_dmg("été"), "été");
    }
}
