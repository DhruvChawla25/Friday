// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Brightness, Bluetooth and Focus. macOS has no public way for a program to
//! change these, and Friday uses no private ones. So Core runs a shortcut you
//! made yourself, found by its exact name; without one it opens the right
//! System Settings pane and says that the switch is yours.

use crate::mac_actions::open_pane;
use serde_json::Value;
use std::path::Path;

const SHORTCUTS: &str = "/usr/bin/shortcuts";

/// One switch only you, or your shortcut, can flip.
#[derive(Debug, Clone, PartialEq)]
pub struct Switch {
    /// The shortcut to run. Always one of the names in this file.
    pub shortcut: &'static str,
    /// The number the shortcut gets as its input.
    pub input: Option<u32>,
    /// What `input` is, for the reply: "40%", "25 minutes".
    unit: &'static str,
    pane: &'static str,
    /// What to do in that pane, e.g. "turn Bluetooth off".
    by_hand: String,
}

/// A whole number, which the model writes as 40 or "40".
fn whole(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
        .map(f64::round)
}

pub fn brightness(level: &Value) -> Result<Switch, String> {
    let switch = |shortcut, input, by_hand: String| Switch {
        shortcut,
        input,
        unit: "%",
        pane: "Displays",
        by_hand,
    };
    if let Some(n) = whole(level) {
        if !(0.0..=100.0).contains(&n) {
            return Err("Brightness goes from 0 to 100.".into());
        }
        return Ok(switch(
            "Friday Brightness",
            Some(n as u32),
            format!("set the brightness to {n}%"),
        ));
    }
    match level.as_str() {
        Some("up") => Ok(switch(
            "Friday Brightness Up",
            None,
            "turn the brightness up".into(),
        )),
        Some("down") => Ok(switch(
            "Friday Brightness Down",
            None,
            "turn the brightness down".into(),
        )),
        _ => Err("What brightness, from 0 to 100?".into()),
    }
}

pub fn bluetooth(on: Option<bool>) -> Result<Switch, String> {
    let on = on.ok_or("On or off?")?;
    Ok(Switch {
        shortcut: if on {
            "Friday Bluetooth On"
        } else {
            "Friday Bluetooth Off"
        },
        input: None,
        unit: "",
        pane: "Bluetooth",
        by_hand: format!("turn Bluetooth {}", if on { "on" } else { "off" }),
    })
}

pub fn focus(mode: &Value, minutes: &Value) -> Result<Switch, String> {
    let (shortcut, by_hand) = match mode.as_str() {
        Some("do_not_disturb") => ("Friday Do Not Disturb", "turn on Do Not Disturb"),
        Some("work") => ("Friday Focus Work", "turn on your Work focus"),
        Some("study") => ("Friday Focus Study", "turn on your Study focus"),
        Some("off") => ("Friday Focus Off", "turn Focus off"),
        _ => return Err("Which Focus: Do Not Disturb, work, study, or off?".into()),
    };
    let input = match (mode.as_str(), minutes) {
        (Some("off"), _) | (_, Value::Null) => None,
        (_, given) => match whole(given) {
            Some(n) if (1.0..=1440.0).contains(&n) => Some(n as u32),
            _ => return Err("For how many minutes, up to 1440?".into()),
        },
    };
    Ok(Switch {
        shortcut,
        input,
        unit: " minutes",
        pane: "Focus",
        by_hand: by_hand.into(),
    })
}

/// Runs your shortcut if you made it, otherwise opens the pane. `read` runs a
/// program and returns its output; `temp` holds the shortcut's input meanwhile.
pub fn flip(
    switch: &Switch,
    temp: &Path,
    read: &dyn Fn(&str, &[&str]) -> Option<String>,
) -> Result<String, String> {
    let name = switch.shortcut;
    let made = read(SHORTCUTS, &["list"]).is_some_and(|list| list.lines().any(|l| l == name));
    if !made {
        let opened = open_pane(switch.pane).and_then(|run| {
            let args: Vec<&str> = run.args.iter().map(String::as_str).collect();
            read(run.program, &args)
        });
        let advice = format!(
            "To let me do it next time, make a shortcut called \"{name}\" in the Shortcuts app."
        );
        return match opened {
            Some(_) => Ok(format!(
                "macOS does not let me change this myself. I opened {} settings: {} there. {advice}",
                switch.pane, switch.by_hand
            )),
            None => Err(format!(
                "macOS does not let me change this myself, and {} settings did not open. {advice}",
                switch.pane
            )),
        };
    }
    let failed = format!("Your shortcut \"{name}\" did not finish.");
    let Some(input) = switch.input else {
        return read(SHORTCUTS, &["run", name])
            .map(|_| format!("Ran your shortcut \"{name}\"."))
            .ok_or(failed);
    };
    let file = temp.join(format!("friday-shortcut-{}.txt", std::process::id()));
    std::fs::write(&file, input.to_string()).map_err(|_| failed.clone())?;
    let ran = read(
        SHORTCUTS,
        &["run", name, "--input-path", &file.display().to_string()],
    );
    let _ = std::fs::remove_file(&file);
    // What the shortcut does with it is up to you, so this claims no more.
    ran.map(|_| {
        format!(
            "Ran your shortcut \"{name}\" and gave it {input}{}.",
            switch.unit
        )
    })
    .ok_or(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    /// Flips it on a Mac with these shortcuts, and returns the reply and what ran.
    fn flipped(switch: &Switch, shortcuts: &str) -> (Result<String, String>, Vec<String>) {
        let ran = RefCell::new(Vec::new());
        let reply = flip(switch, &std::env::temp_dir(), &|program, args| {
            if args == ["list"] {
                return Some(shortcuts.into());
            }
            let mut line = format!("{program} {}", args.join(" "));
            if let Some(i) = args.iter().position(|a| *a == "--input-path") {
                let input = std::fs::read_to_string(args[i + 1]).unwrap();
                line = format!("{program} {} < {input}", args[..i].join(" "));
            }
            ran.borrow_mut().push(line);
            Some(String::new())
        });
        (reply, ran.into_inner())
    }

    #[test]
    fn your_shortcut_does_it() {
        let off = bluetooth(Some(false)).unwrap();
        let (reply, ran) = flipped(&off, "New Shortcut\nFriday Bluetooth Off\n");
        assert_eq!(
            reply.unwrap(),
            "Ran your shortcut \"Friday Bluetooth Off\"."
        );
        assert_eq!(ran, ["/usr/bin/shortcuts run Friday Bluetooth Off"]);

        let (reply, ran) = flipped(&brightness(&json!("40")).unwrap(), "Friday Brightness\n");
        assert!(reply.unwrap().ends_with("gave it 40%."));
        assert_eq!(ran, ["/usr/bin/shortcuts run Friday Brightness < 40"]);

        let study = focus(&json!("study"), &json!(25)).unwrap();
        let (reply, ran) = flipped(&study, "Friday Focus Study\n");
        assert!(reply.unwrap().ends_with("gave it 25 minutes."));
        assert_eq!(ran, ["/usr/bin/shortcuts run Friday Focus Study < 25"]);
    }

    #[test]
    fn without_one_the_switch_is_yours() {
        // A name that only looks like it does not count.
        let (reply, ran) = flipped(&bluetooth(Some(true)).unwrap(), "My Friday Bluetooth On\n");
        let reply = reply.unwrap();
        assert!(reply.contains("turn Bluetooth on there"), "{reply}");
        assert!(reply.contains("\"Friday Bluetooth On\""), "{reply}");
        assert_eq!(
            ran,
            ["/usr/bin/open x-apple.systempreferences:com.apple.BluetoothSettings"]
        );
        for (switch, pane) in [
            (brightness(&json!("up")).unwrap(), "Displays-Settings"),
            (focus(&json!("off"), &json!(5)).unwrap(), "Focus-Settings"),
        ] {
            assert!(flipped(&switch, "").1[0].contains(pane));
        }
    }

    #[test]
    fn a_failure_is_not_called_done() {
        let on = bluetooth(Some(true)).unwrap();
        let temp = std::env::temp_dir();
        let stuck = flip(&on, &temp, &|_, args| {
            (args == ["list"]).then(|| "Friday Bluetooth On\n".into())
        });
        assert!(stuck.unwrap_err().contains("did not finish"));
        let shut = flip(&on, &temp, &|_, _| None);
        assert!(shut.unwrap_err().contains("did not open"));
    }

    #[test]
    fn only_known_values() {
        for bad in [json!(101), json!(-1), json!("bright"), json!(null)] {
            assert!(brightness(&bad).is_err(), "{bad}");
        }
        assert!(bluetooth(None).is_err());
        assert!(focus(&json!("Sleep\"; rm"), &json!(null)).is_err());
        for bad in [json!(0), json!(2000), json!("soon")] {
            assert!(focus(&json!("work"), &bad).is_err(), "{bad}");
        }
        assert_eq!(focus(&json!("off"), &json!("x")).unwrap().input, None);
    }
}
