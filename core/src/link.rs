// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The Mac app's link to Core (`docs/CORE_LINK.md`): small JSON messages over
//! local XPC, never a network socket. Every operation goes through
//! [`api::handle`], so the app and the HTTP API can never behave differently.
//!
//! Request: `{"op": "approve", "id": 3}`.
//! Reply: `{"ok": true, "result": ...}` or `{"ok": false, "error": "..."}`.
//!
//! The message handling builds everywhere; the XPC listener is macOS only.

use crate::api::{self, Hooks, Request};
use crate::tasks::{State, Store};
use serde_json::{Value, json};

/// The Mach service launchd declares for Core.
pub const SERVICE: &str = "com.dhruvchawla.friday.core";
/// The only program Core answers.
pub const APP_IDENTIFIER: &str = "com.dhruvchawla.friday";

/// `tasks.list` sends every unfinished task and this many finished ones.
const FINISHED_TASKS: usize = 30;
/// Longest message the brain is asked about, in characters.
const ASK_CHARS: usize = 2000;
/// Longest task result sent in a list, in characters (`tasks.get` sends it all).
const LIST_RESULT_CHARS: usize = 300;

/// The code-signing rule a caller must satisfy. `same_signer` is the clause
/// for "whoever signed Core".
pub fn caller_requirement(same_signer: &str) -> String {
    format!("identifier \"{APP_IDENTIFIER}\" and {same_signer}")
}

/// Answers one message from the app.
pub fn answer(store: &Store, message: &[u8], status: &dyn Fn() -> Value, now: i64) -> Value {
    match route(message) {
        Ok((op, method, path, body)) => {
            // Checked by the code signature instead of a token, so the token
            // and host the HTTP side needs are fixed here.
            let request = Request {
                method: method.into(),
                path,
                host: "localhost".into(),
                token: Some(String::new()),
                body,
            };
            let hooks = Hooks {
                status,
                start: &|_| Err("not available here".into()),
                log: &|_, _| None,
                server: &|| Value::Null,
            };
            let (code, value) = api::handle(store, &request, "", &[], &hooks, now);
            if code >= 400 {
                let error = value["error"].as_str().unwrap_or("something went wrong");
                return json!({"ok": false, "error": error});
            }
            let result = if op == "tasks.list" {
                shorten(value)
            } else {
                value
            };
            json!({"ok": true, "result": result})
        }
        Err(error) => json!({"ok": false, "error": error}),
    }
}

type Route = (String, &'static str, String, String);

/// `{"op": "ask", "request": "..."}`: what the local brain thinks the message
/// means. It only answers; the app decides what to run. `None` for other operations.
pub fn answer_ask(message: &[u8], ask: &dyn Fn(&str) -> Result<Value, String>) -> Option<Value> {
    let message: Value = serde_json::from_slice(message).ok()?;
    if message["op"] != "ask" {
        return None;
    }
    let text = message["request"].as_str().unwrap_or_default().trim();
    if text.is_empty() || text.chars().count() > ASK_CHARS {
        return Some(json!({"ok": false, "error": "nothing to ask, or too long"}));
    }
    Some(match ask(text) {
        Ok(intent) => json!({"ok": true, "result": intent}),
        Err(error) => json!({"ok": false, "error": error}),
    })
}

/// What an action said, or why not. `None`: there is no such action.
type Outcome = Option<Result<String, String>>;

/// `{"op": "act", "skill": "set_volume", "args": {"level": 40}}`: does one of
/// the actions in [`crate::mac_actions`]. `None` for other operations.
pub fn answer_act(message: &[u8], act: &dyn Fn(&str, &Value) -> Outcome) -> Option<Value> {
    let message: Value = serde_json::from_slice(message).ok()?;
    if message["op"] != "act" {
        return None;
    }
    let skill = message["skill"].as_str().unwrap_or_default();
    Some(match act(skill, &message["args"]) {
        Some(Ok(text)) => json!({"ok": true, "result": text}),
        Some(Err(error)) => json!({"ok": false, "error": error}),
        None => json!({"ok": false, "error": "unknown action"}),
    })
}

/// Turns `{"op": ...}` into the matching API call.
fn route(message: &[u8]) -> Result<Route, String> {
    let message: Value = serde_json::from_slice(message).map_err(|_| "not a JSON message")?;
    let op = message["op"].as_str().unwrap_or_default().to_string();
    let task = |action: &str| {
        message["id"]
            .as_i64()
            .map(|id| format!("/tasks/{id}{action}"))
            .ok_or("this needs a task id")
    };
    let (method, path, body) = match op.as_str() {
        "status" => ("GET", "/status".into(), String::new()),
        "tasks.list" => ("GET", "/tasks".into(), String::new()),
        "tasks.get" => ("GET", task("")?, String::new()),
        "tasks.add" => (
            "POST",
            "/tasks".into(),
            json!({"request": message["request"]}).to_string(),
        ),
        "tasks.cancel" => ("POST", task("/cancel")?, String::new()),
        "approvals.list" => ("GET", "/approvals".into(), String::new()),
        "approve" => ("POST", task("/approve")?, String::new()),
        "reject" => ("POST", task("/reject")?, String::new()),
        _ => return Err("unknown operation".into()),
    };
    Ok((op, method, path, body))
}

/// Keeps a long history from making every refresh large.
fn shorten(tasks: Value) -> Value {
    let Value::Array(tasks) = tasks else {
        return tasks;
    };
    let mut finished = 0;
    let kept = tasks.into_iter().filter_map(|mut task| {
        let state = task["state"].as_str().and_then(State::parse);
        if state.is_none_or(State::is_final) {
            finished += 1;
            if finished > FINISHED_TASKS {
                return None;
            }
        }
        if let Some((cut, _)) = task["result"]
            .as_str()
            .and_then(|r| r.char_indices().nth(LIST_RESULT_CHARS))
        {
            let short = format!("{}…", &task["result"].as_str().unwrap_or_default()[..cut]);
            task["result"] = json!(short);
        }
        Some(task)
    });
    Value::Array(kept.collect())
}

/// `fridayd link`: answers the app until launchd stops it.
pub fn serve_or_exit() -> ! {
    #[cfg(target_os = "macos")]
    let error = match xpc::same_signer() {
        Some(signer) => xpc::serve(SERVICE, &caller_requirement(&signer)),
        // Without a signer anyone could pose as the app, so there is no fallback.
        None => {
            "fridayd is not signed, so it cannot check who is calling. Use Mac/Scripts/core-agent.sh."
        }
    };
    #[cfg(not(target_os = "macos"))]
    let error = "the Mac app link only exists on macOS";
    eprintln!("{error}");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
mod xpc {
    use super::{answer, answer_act, answer_ask};
    use crate::{
        answer, audit, brain, installer, language, limits, mac_actions, models, status, tasks,
        trash,
    };
    use serde_json::json;
    use std::ffi::{CStr, CString, c_char, c_void};

    type Handler = extern "C" fn(*const u8, usize, *mut c_void);

    // src/link_shim.c
    unsafe extern "C" {
        fn friday_link_reply(ctx: *mut c_void, json: *const u8, len: usize);
        fn friday_link_serve(service: *const c_char, requirement: *const c_char, h: Handler) -> !;
        fn friday_link_same_signer(out: *mut c_char, size: usize) -> i32;
        #[cfg(test)]
        fn friday_link_loopback(
            requirement: *const c_char,
            h: Handler,
            json: *const u8,
            len: usize,
            out: *mut u8,
            size: usize,
        ) -> isize;
    }

    /// The clause for "signed by whoever signed this process", if anyone did.
    pub fn same_signer() -> Option<String> {
        let mut out = [0 as c_char; 256];
        // SAFETY: the shim writes at most `size` bytes, NUL included.
        let found = unsafe { friday_link_same_signer(out.as_mut_ptr(), out.len()) } == 0;
        // SAFETY: on success the buffer holds a NUL-terminated string.
        found.then(|| {
            unsafe { CStr::from_ptr(out.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        })
    }

    pub fn serve(service: &str, requirement: &str) -> ! {
        let service = CString::new(service).expect("no NUL");
        let requirement = CString::new(requirement).expect("no NUL");
        // SAFETY: both strings outlive the call, which never returns.
        unsafe { friday_link_serve(service.as_ptr(), requirement.as_ptr(), on_message) }
    }

    /// Asks the local model (Ollama on this Mac). Shorter than the app's own wait.
    fn ask_brain(text: &str) -> Result<serde_json::Value, String> {
        let model = std::env::var("FRIDAY_MODEL")
            .unwrap_or_else(|_| models::FRIDAY_BRAIN_DEFAULT.to_string());
        let prompt =
            std::fs::read_to_string(brain::prompt_path(&model)).map_err(|e| e.to_string())?;
        let mut brain = brain::Brain::new(&model, prompt)
            .with_reply_language(language::read(&language::default_file()));
        brain.timeout = std::time::Duration::from_secs(25);
        brain
            .understand(text)
            .map(|intent| json!(intent))
            .map_err(|e| e.to_string())
    }

    /// Does it and notes which action it was in the audit log, without the details.
    fn act(skill: &str, args: &serde_json::Value) -> Option<Result<String, String>> {
        let result = match skill {
            // Only talk, like `ask`: it does nothing to the Mac, so nothing is noted.
            answer::SKILL => return mac_actions::perform(skill, args),
            "install_app" => installer::request(args, Some(installer::REPLY_WITHIN)),
            _ => mac_actions::perform(skill, args)?,
        };
        note_action(skill, result.is_ok());
        Some(result)
    }

    fn note_action(skill: &str, ok: bool) {
        let _ = audit::AuditLog::new(audit::default_dir(), Vec::new()).record(audit::Entry {
            ts: limits::now(),
            task_id: None,
            actor: "you".into(),
            action: format!("mac_{skill}"),
            detail: if ok { "ok" } else { "failed" }.into(),
        });
    }

    /// Called by the shim for checked callers only. Messages on one connection
    /// come one by one; different connections run side by side.
    extern "C" fn on_message(json: *const u8, len: usize, ctx: *mut c_void) {
        // SAFETY: the shim passes a valid buffer for the length of this call.
        let message = unsafe { std::slice::from_raw_parts(json, len) };
        if let Some(reply) = answer_ask(message, &ask_brain) {
            return send(ctx, &reply);
        }
        if let Some(reply) = answer_act(message, &act) {
            return send(ctx, &reply);
        }
        let empty_trash = |words: &str| {
            let result = trash::confirm(words);
            // Being asked again is an answer too, but nothing was emptied.
            let done = result.as_deref() == Ok(trash::EMPTIED);
            note_action("empty_trash_confirmed", done);
            result
        };
        if let Some(reply) = trash::answer(message, &empty_trash) {
            return send(ctx, &reply);
        }
        let path = std::env::var_os("FRIDAY_DB")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(tasks::default_db_path);
        let reply = match tasks::Store::open(&path) {
            Ok(store) => {
                let now = limits::now();
                installer::answer_approve(&store, message, now, &installer::start).unwrap_or_else(
                    || answer(&store, message, &|| json!(status::collect_system()), now),
                )
            }
            Err(e) => json!({"ok": false, "error": e.to_string()}),
        };
        send(ctx, &reply);
    }

    fn send(ctx: *mut c_void, reply: &serde_json::Value) {
        let bytes = reply.to_string().into_bytes();
        // SAFETY: `ctx` is the reply being built; the shim copies the bytes.
        unsafe { friday_link_reply(ctx, bytes.as_ptr(), bytes.len()) }
    }

    #[cfg(test)]
    mod tests {
        use super::super::caller_requirement;
        use super::*;

        extern "C" fn echo(json: *const u8, len: usize, ctx: *mut c_void) {
            // SAFETY: as in `on_message`.
            let message = unsafe { std::slice::from_raw_parts(json, len) };
            let message = String::from_utf8_lossy(message);
            send(ctx, &json!({"echo": message}));
        }

        fn call(requirement: &str) -> Option<String> {
            let rule = CString::new(requirement).unwrap();
            let mut out = [0u8; 256];
            // SAFETY: every buffer outlives the call, which is synchronous.
            let n = unsafe {
                friday_link_loopback(
                    rule.as_ptr(),
                    echo,
                    b"hi".as_ptr(),
                    2,
                    out.as_mut_ptr(),
                    256,
                )
            };
            usize::try_from(n)
                .ok()
                .map(|n| String::from_utf8_lossy(&out[..n]).into_owned())
        }

        #[test]
        fn answers_a_caller_that_meets_the_rule() {
            let reply = call("! identifier \"someone.else\"");
            assert_eq!(reply.as_deref(), Some(r#"{"echo":"hi"}"#));
        }

        #[test]
        fn never_answers_anyone_else() {
            let zeros = "0".repeat(40);
            // This test program is not the Friday app.
            assert_eq!(
                call(&caller_requirement(&format!(
                    "certificate leaf = H\"{zeros}\""
                ))),
                None
            );
            assert_eq!(call("identifier \"com.dhruvchawla.friday\""), None);
            // A rule that cannot be parsed refuses everyone.
            assert_eq!(call("not a rule ("), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{Action, Gates};

    fn ask(store: &Store, message: Value) -> Value {
        answer(
            store,
            message.to_string().as_bytes(),
            &|| json!([{"id": "ollama"}]),
            10,
        )
    }

    #[test]
    fn actions_answer_or_say_why_not() {
        let act = |skill: &str, args: &Value| match skill {
            "set_volume" => Some(Ok(format!("Volume is at {}.", args["level"]))),
            "open_website" => Some(Err("blocked".to_string())),
            _ => None,
        };
        let ask = |m: &str| answer_act(m.as_bytes(), &act);
        let done = ask(r#"{"op":"act","skill":"set_volume","args":{"level":40}}"#).unwrap();
        assert_eq!(done, json!({"ok": true, "result": "Volume is at 40."}));
        let no = ask(r#"{"op":"act","skill":"open_website","args":{}}"#).unwrap();
        assert_eq!(no["error"], "blocked");
        assert_eq!(ask(r#"{"op":"act","skill":"rm"}"#).unwrap()["ok"], false);
        assert_eq!(ask(r#"{"op":"status"}"#), None);
    }

    #[test]
    fn ask_goes_to_the_brain_and_nothing_else_does() {
        let brain = |text: &str| match text {
            "spotify khol" => Ok(json!({"intent": "system_action", "skill": "open_app"})),
            _ => Err("Ollama is not reachable".to_string()),
        };
        let call = |m: Value| answer_ask(m.to_string().as_bytes(), &brain);
        let ok = call(json!({"op": "ask", "request": " spotify khol "})).unwrap();
        assert_eq!(ok["result"]["skill"], "open_app");
        let down = call(json!({"op": "ask", "request": "hi"})).unwrap();
        assert_eq!(down["ok"], false);
        for bad in [json!(""), json!(7), json!("x".repeat(2001))] {
            let reply = call(json!({"op": "ask", "request": bad})).unwrap();
            assert_eq!(reply["ok"], false);
        }
        assert!(call(json!({"op": "tasks.list"})).is_none());
        assert!(answer_ask(b"not json", &brain).is_none());
    }

    #[test]
    fn tasks_and_status() {
        let store = Store::in_memory().unwrap();
        let added = ask(&store, json!({"op": "tasks.add", "request": "fix my code"}));
        assert_eq!(added["result"]["state"], "queued");
        let list = ask(&store, json!({"op": "tasks.list"}));
        assert_eq!(list["result"][0]["request"], "fix my code");
        assert_eq!(
            ask(&store, json!({"op": "tasks.get", "id": 1}))["result"]["id"],
            1
        );
        assert_eq!(
            ask(&store, json!({"op": "status"}))["result"][0]["id"],
            "ollama"
        );
        let cancelled = ask(&store, json!({"op": "tasks.cancel", "id": 1}));
        assert_eq!(cancelled["result"]["state"], "cancelled");
    }

    #[test]
    fn approve_and_reject() {
        let store = Store::in_memory().unwrap();
        let gates = Gates::new(&store).unwrap();
        for id in 1..=2 {
            store.add("deploy", 1).unwrap();
            store.transition(id, State::Planning, None, 2).unwrap();
            store.transition(id, State::Running, None, 3).unwrap();
            gates
                .check(id, &Action::Install("brew install x".into()), 5)
                .unwrap();
        }
        let waiting = ask(&store, json!({"op": "approvals.list"}));
        assert_eq!(waiting["result"][0]["detail"], "brew install x");
        let approved = ask(&store, json!({"op": "approve", "id": 1}));
        assert_eq!(approved["result"]["state"], "running");
        let rejected = ask(&store, json!({"op": "reject", "id": 2}));
        assert_eq!(rejected["result"]["state"], "cancelled");
        assert_eq!(ask(&store, json!({"op": "approve", "id": 2}))["ok"], false);
    }

    #[test]
    fn bad_messages_get_an_error() {
        let store = Store::in_memory().unwrap();
        for message in [
            json!({}),
            json!({"op": "tasks.start", "id": 1}),
            json!({"op": "approve"}),
            json!({"op": "approve", "id": "1/../2"}),
            json!({"op": "tasks.add"}),
            json!({"op": "tasks.get", "id": 9}),
        ] {
            let reply = ask(&store, message.clone());
            assert_eq!(reply["ok"], false, "{message}");
            assert!(reply["error"].is_string());
        }
        assert_eq!(answer(&store, b"nope", &|| json!([]), 1)["ok"], false);
    }

    #[test]
    fn lists_stay_small() {
        let store = Store::in_memory().unwrap();
        store.add("still waiting", 1).unwrap();
        for id in 2..=41 {
            store.add("old", 1).unwrap();
            store.transition(id, State::Planning, None, 2).unwrap();
            store
                .transition(id, State::Failed, Some(&"é".repeat(1000)), 3)
                .unwrap();
        }
        let list = ask(&store, json!({"op": "tasks.list"}));
        let list = list["result"].as_array().unwrap();
        assert_eq!(list.len(), FINISHED_TASKS + 1);
        assert!(list.iter().any(|t| t["request"] == "still waiting"));
        let result = list[0]["result"].as_str().unwrap();
        assert_eq!(result.chars().count(), LIST_RESULT_CHARS + 1);
    }

    #[test]
    fn the_caller_must_be_the_app() {
        assert_eq!(
            caller_requirement("certificate leaf = H\"ab\""),
            "identifier \"com.dhruvchawla.friday\" and certificate leaf = H\"ab\""
        );
    }
}
