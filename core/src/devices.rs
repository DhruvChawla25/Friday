// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Device actions over Tailscale: "start the Arch server", "what's using my
//! Mac", "lock my iPad". This module only understands the request: which
//! device, which action, and whether it needs your approval. Running it on
//! the device over Tailscale comes with the Arch laptop node (T41).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Mac,
    ArchLaptop,
    IPad,
    Phone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Wake or start it (Wake-on-LAN or a service start).
    Start,
    Shutdown,
    Restart,
    Sleep,
    Lock,
    /// What is using the CPU and memory.
    Usage,
    /// Is it online on the tailnet, battery, uptime.
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub device: Device,
    pub action: Action,
}

impl Command {
    /// Power actions can lose unsaved work, so they always ask first.
    pub fn needs_approval(self) -> bool {
        matches!(self.action, Action::Shutdown | Action::Restart)
    }

    /// Whether this action makes sense on this device.
    pub fn supported(self) -> bool {
        match (self.device, self.action) {
            // iPad and phone: only status and lock (via MDM-free shortcuts later).
            (Device::IPad | Device::Phone, Action::Status | Action::Lock) => true,
            (Device::IPad | Device::Phone, _) => false,
            // The Mac runs Friday itself; "start" means nothing there.
            (Device::Mac, Action::Start) => false,
            _ => true,
        }
    }
}

fn device_of(text: &str) -> Option<Device> {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    if has("arch") || has("server") || has("laptop") || has("linux") {
        Some(Device::ArchLaptop)
    } else if has("ipad") || has("tablet") {
        Some(Device::IPad)
    } else if has("phone") || has("mobile") || has("android") {
        Some(Device::Phone)
    } else if has("mac") || has("macbook") || has("computer") {
        Some(Device::Mac)
    } else {
        None
    }
}

fn action_of(text: &str) -> Option<Action> {
    let has = |w: &str| text.contains(w);
    if has("restart") || has("reboot") {
        Some(Action::Restart)
    } else if has("shut down")
        || has("shutdown")
        || has("turn off")
        || has("power off")
        || has("band karo")
    {
        Some(Action::Shutdown)
    } else if has("lock") {
        Some(Action::Lock)
    } else if has("sleep") {
        Some(Action::Sleep)
    } else if has("what's using")
        || has("whats using")
        || has("what is using")
        || has("slow")
        || has("cpu")
        || has("memory")
    {
        Some(Action::Usage)
    } else if has("start") || has("wake") || has("turn on") || has("boot") || has("chalu") {
        Some(Action::Start)
    } else if has("status") || has("online") || has("battery") || has("is my") || has("up?") {
        Some(Action::Status)
    } else {
        None
    }
}

/// Understands a device request, or `None` when it is not one (or unclear).
pub fn parse(request: &str) -> Option<Command> {
    let text = request.to_lowercase();
    let cmd = Command {
        device: device_of(&text)?,
        action: action_of(&text)?,
    };
    Some(cmd)
}

/// One line for the user.
pub fn describe(cmd: Command) -> String {
    let device = match cmd.device {
        Device::Mac => "your Mac",
        Device::ArchLaptop => "the Arch laptop",
        Device::IPad => "your iPad",
        Device::Phone => "your phone",
    };
    if !cmd.supported() {
        return format!("Friday can't do that on {device} yet.");
    }
    let what = match cmd.action {
        Action::Start => "start",
        Action::Shutdown => "shut down",
        Action::Restart => "restart",
        Action::Sleep => "put to sleep",
        Action::Lock => "lock",
        Action::Usage => "check what is using",
        Action::Status => "check",
    };
    let ask = if cmd.needs_approval() {
        " (asks you first)"
    } else {
        ""
    };
    format!("Friday will {what} {device}{ask}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Device::*;

    #[test]
    fn parsing_table() {
        let cases = [
            ("start the Arch server", Some((ArchLaptop, Start))),
            ("wake up my laptop", Some((ArchLaptop, Start))),
            ("what's using my Mac", Some((Mac, Usage))),
            ("why is my macbook so slow", Some((Mac, Usage))),
            ("lock my iPad", Some((IPad, Lock))),
            ("restart the server", Some((ArchLaptop, Restart))),
            ("shut down the arch laptop", Some((ArchLaptop, Shutdown))),
            ("is my phone online?", Some((Phone, Status))),
            ("put my mac to sleep", Some((Mac, Sleep))),
            ("server chalu karo", Some((ArchLaptop, Start))),
            ("open spotify", None),
            ("start the build", None),
        ];
        for (text, expected) in cases {
            let got = parse(text).map(|c| (c.device, c.action));
            assert_eq!(got, expected, "{text}");
        }
    }

    #[test]
    fn power_actions_ask_and_unsupported_ones_say_so() {
        let restart = parse("restart the arch server").unwrap();
        assert!(restart.needs_approval());
        assert_eq!(
            describe(restart),
            "Friday will restart the Arch laptop (asks you first)."
        );
        let usage = parse("what's using my mac").unwrap();
        assert!(!usage.needs_approval());
        assert_eq!(describe(usage), "Friday will check what is using your Mac.");
        let ipad = Command {
            device: IPad,
            action: Shutdown,
        };
        assert!(!ipad.supported());
        assert_eq!(describe(ipad), "Friday can't do that on your iPad yet.");
        assert_eq!(
            describe(Command {
                device: Mac,
                action: Start
            }),
            "Friday can't do that on your Mac yet."
        );
    }
}
