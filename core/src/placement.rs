// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Where a task runs: on the Mac or on the Arch server. Heavy and long jobs
//! go to the server when it is online, so the Mac stays fast and the job
//! keeps going when the lid closes. A pure decision, so it can be tested.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Mac,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Job {
    /// Touches the Mac itself (open an app, the screen, files only on the Mac).
    pub needs_mac: bool,
    /// Long or heavy (see `autopilot::is_big`).
    pub big: bool,
    pub private: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machines {
    /// The server answered on Tailscale just now.
    pub server_online: bool,
    /// The server is your own machine on your own tailnet (private data may
    /// go there; it never leaves your devices).
    pub server_is_yours: bool,
    pub mac_on_battery: bool,
    /// Tasks already running on the Mac.
    pub mac_running: usize,
}

/// Decides where a job runs, with a one-line reason.
pub fn decide(job: Job, m: Machines) -> (Place, &'static str) {
    if job.needs_mac {
        return (Place::Mac, "it needs the Mac itself");
    }
    if !m.server_online {
        return (Place::Mac, "the server is offline");
    }
    if job.private && !m.server_is_yours {
        return (
            Place::Mac,
            "private, and the server is not one of your own devices",
        );
    }
    if job.big {
        return (
            Place::Server,
            "a big job: the server keeps going when the Mac sleeps",
        );
    }
    if m.mac_running >= crate::queue::MAX_PARALLEL {
        return (Place::Server, "the Mac is already running 3 tasks");
    }
    if m.mac_on_battery {
        return (Place::Server, "the Mac is on battery");
    }
    (Place::Mac, "quick job: running it here is fastest")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;

    const ONLINE: Machines = Machines {
        server_online: true,
        server_is_yours: true,
        mac_on_battery: false,
        mac_running: 0,
    };

    fn job(needs_mac: bool, big: bool, private: bool) -> Job {
        Job {
            needs_mac,
            big,
            private,
        }
    }

    #[test]
    fn decision_table() {
        let offline = Machines {
            server_online: false,
            ..ONLINE
        };
        let shared = Machines {
            server_is_yours: false,
            ..ONLINE
        };
        let battery = Machines {
            mac_on_battery: true,
            ..ONLINE
        };
        let busy = Machines {
            mac_running: 3,
            ..ONLINE
        };
        let cases = [
            (job(true, true, false), ONLINE, Mac),
            (job(false, true, false), ONLINE, Server),
            (job(false, true, false), offline, Mac),
            (job(false, true, true), ONLINE, Server),
            (job(false, true, true), shared, Mac),
            (job(false, false, false), ONLINE, Mac),
            (job(false, false, false), battery, Server),
            (job(false, false, false), busy, Server),
            (job(true, false, false), battery, Mac),
        ];
        for (j, m, expected) in cases {
            assert_eq!(decide(j, m).0, expected, "{j:?} {m:?}");
        }
    }

    #[test]
    fn reasons_are_one_line() {
        let (_, why) = decide(job(false, true, false), ONLINE);
        assert_eq!(why, "a big job: the server keeps going when the Mac sleeps");
        let (_, why) = decide(
            job(false, false, true),
            Machines {
                server_is_yours: false,
                ..ONLINE
            },
        );
        assert!(why.starts_with("private"));
    }
}
