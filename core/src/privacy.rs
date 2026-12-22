// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Is a request about private matters: health, money, passwords, mail and
//! messages? Plain rules, no model, because the model gets this wrong and a
//! mistake would send private words to a search engine or an online AI.
//! [`crate::brain`] uses it to stop web searches and [`crate::pipeline`] to
//! keep the task on local models. When a request could be either, it is private.

use regex::Regex;
use std::sync::OnceLock;

/// Private wherever they appear.
const ALWAYS: &[&str] = &[
    "private",
    "privately",
    "confidential",
    "secret",
    "diary",
    "diaries",
    "passcode",
    "passphrase",
    "otp",
    "cvv",
    "payslip",
    "prescription",
    "my pin",
    "atm pin",
    "my file",
    "my document",
    "my journal",
];

const HEALTH: &[&str] = &[
    "medical",
    "medicine",
    "medication",
    "doctor",
    "hospital",
    "clinic",
    "diagnosis",
    "disease",
    "symptom",
    "therapy",
    "therapist",
    "mri",
    "x ray",
    "ecg",
    "biopsy",
    "ultrasound",
    "blood",
    "cholesterol",
    "diabetes",
    "insulin",
    "cancer",
    "pregnant",
    "pregnancy",
    "depression",
    "depressed",
    "anxiety",
    "hiv",
    "fever",
    "rash",
    "allergy",
    "allergies",
    "allergic",
    "infection",
    "surgery",
    "vaccine",
    "health",
    "pain",
    "headache",
    "hurt",
    "dizzy",
    "pill",
];

/// Money, and the papers that identify you.
const MONEY: &[&str] = &[
    "bank",
    "banking",
    "salary",
    "salaries",
    "payroll",
    "income",
    "loan",
    "emi",
    "mortgage",
    "debt",
    "tax",
    "taxes",
    "itr",
    "insurance",
    "savings",
    "pension",
    "investment",
    "transaction",
    "invoice",
    "spend",
    "spent",
    "owe",
    "net worth",
    "credit card",
    "debit card",
    "credit score",
    "cibil",
    "upi",
    "account number",
    "account balance",
    "aadhaar",
    "aadhar",
    "pan card",
    "pan number",
    "passport",
    "driving licence",
    "driving license",
];

const MESSAGES: &[&str] = &[
    "mail",
    "email",
    "gmail",
    "inbox",
    "inboxes",
    "message",
    "chat",
    "sms",
    "dm",
    "texts",
    "conversation",
    "whatsapp",
    "imessage",
    "telegram",
];

/// "blood test *report*", "bank *statement*": someone's own papers.
const PAPERS: &[&str] = &[
    "report",
    "result",
    "statement",
    "record",
    "slip",
    "bill",
    "balance",
    "transaction",
    "history",
    "return",
];

/// Your own papers, when you say they are yours.
const DOCUMENTS: &[&str] = &[
    "pdf",
    "scan",
    "spreadsheet",
    "contract",
    "lease",
    "resume",
    "cv",
    "certificate",
    "marksheet",
    "transcript",
];

/// Things on this Mac that the request points at.
const MATERIAL: &[&str] = &[
    "folder",
    "file",
    "pdf",
    "scan",
    "photo",
    "picture",
    "attachment",
    "attached",
    "download",
    "spreadsheet",
    "notes",
    "document",
];

const OWNERS: &[&str] = &[
    "my",
    "mine",
    "our",
    "his",
    "her",
    "mum",
    "mom",
    "mother",
    "dad",
    "father",
    "parent",
    "wife",
    "husband",
    "sister",
    "brother",
    "girlfriend",
    "boyfriend",
    "son",
    "daughter",
    "grandma",
    "grandpa",
    "friend",
];

const SPEAKER: &[&str] = &["i", "i'm", "i've", "i'd", "im", "ive", "we", "we've"];

/// Signs of a question anyone could ask.
const PUBLIC: &[&str] = &[
    "best",
    "top",
    "which",
    "what",
    "what's",
    "how",
    "why",
    "when",
    "where",
    "who",
    "compare",
    "comparison",
    "vs",
    "versus",
    "difference",
    "average",
    "news",
    "latest",
    "near",
    "nearest",
    "research",
    "meaning",
    "define",
    "benefit",
    "price",
    "cost",
    "rate",
    "slab",
    "holiday",
    "college",
    "university",
    "universities",
    "course",
    "job",
    "career",
];

/// A bank *website* or a chat *app* is something to build, not your data.
const SOFTWARE: &[&str] = &[
    "app",
    "website",
    "site",
    "page",
    "module",
    "script",
    "code",
    "api",
    "server",
    "endpoint",
    "component",
    "button",
    "form",
    "field",
    "feature",
    "function",
    "bug",
    "bot",
    "clone",
    "calculator",
    "generator",
    "tool",
    "template",
    "portfolio",
    "blog",
    "project",
];

const READING: &[&str] = &[
    "read",
    "summarise",
    "summarize",
    "reply",
    "sort",
    "organise",
    "organize",
    "forward",
    "translate",
    "scan",
    "through",
];

/// The word itself or its plural.
fn same(word: &str, entry: &str) -> bool {
    word == entry || word.strip_suffix('s') == Some(entry)
}

/// Where the entries (one or more words each) appear, as (first, last) word.
fn find(words: &[&str], entries: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for start in 0..words.len() {
        for entry in entries {
            let parts: Vec<&str> = entry.split(' ').collect();
            let rest = &words[start..];
            if rest.len() >= parts.len() && parts.iter().zip(rest).all(|(p, w)| same(w, p)) {
                found.push((start, start + parts.len() - 1));
            }
        }
    }
    found
}

/// Phone, account and card numbers: ten digits or more, or four groups of four.
fn has_long_number(text: &str) -> bool {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    NUMBER
        .get_or_init(|| Regex::new(r"\d{10,}|\b\d{4}(?:[ -]\d{4}){3}\b").expect("valid pattern"))
        .is_match(text)
}

pub fn is_private(text: &str) -> bool {
    if crate::redact::looks_secret(text) || has_long_number(text) {
        return true;
    }
    let text = text.to_lowercase().replace('’', "'");
    if text.contains("password") || text.contains("passwd") {
        return true;
    }
    // "mum's" counts as "mum", but "what's" and "i'm" stay whole.
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\''))
        .map(|w| {
            let owner = w.strip_suffix("'s");
            owner.filter(|o| OWNERS.contains(o)).unwrap_or(w)
        })
        .filter(|w| !w.is_empty())
        .collect();
    let words = words.as_slice();
    let has = |entries: &[&str]| !find(words, entries).is_empty();
    let is = |at: usize, entries: &[&str]| {
        words
            .get(at)
            .is_some_and(|w| entries.iter().any(|e| same(w, e)))
    };
    if has(ALWAYS)
        || find(words, &["personal"])
            .iter()
            .any(|&(_, end)| !is(end + 1, SOFTWARE) && !is(end + 1, &["trainer"]))
    {
        return true;
    }

    // A topic right before a software word ("my bank app") is not your data.
    let topics = |entries: &[&str]| -> Vec<(usize, usize)> {
        find(words, entries)
            .into_iter()
            .filter(|&(_, end)| !is(end + 1, SOFTWARE))
            .collect()
    };
    let owned = |start: usize| (start.saturating_sub(5)..start).any(|i| is(i, OWNERS));
    let building = has(&["build", "make", "create", "design", "redesign"])
        && has(&["website", "site", "app", "page"]);
    // "How do I open an account" is a general question.
    let general = has(&["how do i", "how can i", "how should i"]);

    let health = topics(HEALTH);
    let money: Vec<_> = topics(MONEY)
        .into_iter()
        .filter(|&(start, _)| start == 0 || !is(start - 1, &["database", "sql"]))
        .collect();
    let papers = find(words, HEALTH)
        .into_iter()
        .chain(find(words, MONEY))
        .any(|(start, end)| {
            // "bank statement", "blood test report", "results of the blood test"
            (end + 1..=end + 3).any(|i| is(i, PAPERS))
                || (start.saturating_sub(3)..start)
                    .any(|i| is(i, PAPERS) && is(i + 1, &["of", "from"]))
        });
    if papers || topics(DOCUMENTS).iter().any(|&(start, _)| owned(start)) {
        return true;
    }
    if !health.is_empty() || !money.is_empty() {
        let pointed_at = words.windows(2).any(|w| {
            matches!(w[0], "this" | "these")
                && !["week", "month", "year", "quarter", "morning", "evening"].contains(&w[1])
        });
        let material = has(MATERIAL) && !has(&["needed", "required", "need"]);
        let owner = health.iter().chain(&money).any(|&(start, _)| owned(start))
            || (has(OWNERS) && !has(SOFTWARE));
        let speaker = has(SPEAKER) && !building && (!health.is_empty() || !general);
        if owner || speaker || pointed_at || material {
            return true;
        }
        // Nothing says whose it is: private unless it is clearly a public question.
        if !has(PUBLIC) && !has(SOFTWARE) {
            return true;
        }
    }
    topics(MESSAGES).into_iter().any(|(start, end)| {
        // Error and commit messages are not mail.
        let technical = start > 0 && is(start - 1, &["error", "commit", "log", "warning"]);
        !technical
            && (owned(start)
                || (has(SPEAKER) && !building && !general)
                || (start.saturating_sub(3)..start).any(|i| is(i, READING))
                || is(end + 1, &["from"])
                || (words[start].starts_with("conversation") && is(end + 1, &["with"])))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(expected: bool, texts: &[&str]) {
        for text in texts {
            assert_eq!(is_private(text), expected, "{text}");
        }
    }

    #[test]
    fn health_money_and_passwords_are_private() {
        all(
            true,
            &[
                "summarise my blood test report",
                "summarise the blood test report",
                "what do the results of the blood test mean",
                "I have a fever and a rash, what should I take",
                "is mum's insulin dose too high",
                "Research my symptoms",
                "how do I treat this infection",
                "go through my bank statements and find subscriptions",
                "add up the bank transactions in the spreadsheet",
                "which bank did I open an account with",
                "how much tax did I pay last year",
                "write a script that renames my bank statements",
                "make a website that shows my salary slips",
                "sort the medical scans by date",
                "what does this hospital letter say",
                "look up the passport photo in downloads",
                "find my wifi password",
                "what is a strong password",
                "check my personal documents",
                "check my apartment lease PDF for the notice period",
                "how much did I spend last month",
                "read my diary",
            ],
        );
    }

    #[test]
    fn mail_and_messages_are_private() {
        all(
            true,
            &[
                "summarise my emails from this week",
                "what did Rahul's email from Monday say, check my inbox",
                "read the mail from the hostel office",
                "translate the WhatsApp messages",
                "find what I said in the chat about rent",
                "look through the conversation with Priya",
                "what does her message mean",
            ],
        );
    }

    #[test]
    fn numbers_and_keys_are_private() {
        all(
            true,
            &[
                "who owns 9876543210",
                "is 4111 1111 1111 1111 valid",
                "what is ghp_0123456789abcdefABCDEF0123456789abcd",
            ],
        );
        all(
            false,
            &["what happened in 2019 2020 and 2021", "80000 vs 90000"],
        );
    }

    #[test]
    fn ordinary_questions_are_not() {
        all(
            false,
            &[
                "best bank in India to work for",
                "compare health insurance plans",
                "how do I open a bank account",
                "home loan interest rates",
                "average salary of a data scientist",
                "top medical colleges in Delhi",
                "nearest hospital",
                "what documents are needed for a passport",
                "bank holidays this week",
                "how does a vaccine work",
                "research the best laptops for machine learning",
                "best email app for Mac",
                "WhatsApp outage news",
                "who won the match yesterday",
                "how much do people spend on food in Mumbai",
                "how to write a good resume",
                "",
            ],
        );
    }

    #[test]
    fn building_software_is_not() {
        all(
            false,
            &[
                "build a website for a hospital",
                "I want to build a website for a dental clinic",
                "add a chat feature to my app",
                "fix my bank app",
                "add a loan calculator to my app",
                "build me a personal website",
                "add login to the email app I'm building",
                "fix my commit message",
                "refactor the payment module to use async",
                "add a health check to the server",
            ],
        );
    }

    #[test]
    fn unclear_requests_count_as_private() {
        all(true, &["the bank thing", "medical stuff from Tuesday"]);
    }
}
