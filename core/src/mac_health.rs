// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The network and heat lines of `system_status`. Only reads what macOS
//! already knows: nothing is sent, not even a ping.

/// Runs a program and returns its output.
type Read<'a> = &'a dyn Fn(&str, &[&str]) -> Option<String>;

/// "Network: Wi-Fi, address 192.168.1.11. A VPN is on."
pub fn network(read: Read) -> Option<String> {
    let used = interfaces(&read("/usr/sbin/scutil", &["--nwi"])?);
    let (vpns, links): (Vec<_>, Vec<_>) = used.into_iter().partition(|(name, _)| is_vpn(name));
    let vpn = if vpns.is_empty() { "" } else { " A VPN is on." };
    let Some((name, address)) = links.first() else {
        return Some(format!("Network: not connected.{vpn}"));
    };
    let ports = read("/usr/sbin/networksetup", &["-listallhardwareports"]).unwrap_or_default();
    let port = port_name(&ports, name).unwrap_or(name);
    Some(format!("Network: {port}, address {address}.{vpn}"))
}

fn is_vpn(interface: &str) -> bool {
    ["utun", "ipsec", "ppp"]
        .iter()
        .any(|kind| interface.starts_with(kind))
}

/// `scutil --nwi` → the interfaces in use with their addresses, best first.
/// One with IPv4 and IPv6 is listed once, with its IPv4 address.
fn interfaces(text: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut current = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(" : ") else {
            continue;
        };
        match (key.trim(), value.trim()) {
            ("address", address) => {
                if let Some(name) = current.take()
                    && !found.iter().any(|(n, _)| *n == name)
                {
                    found.push((name, address.to_string()));
                }
            }
            (name, value) if value.starts_with("flags") => current = Some(name.to_string()),
            _ => {}
        }
    }
    found
}

/// `networksetup -listallhardwareports` → what `device` is called, e.g. `Wi-Fi`.
fn port_name<'a>(listing: &'a str, device: &str) -> Option<&'a str> {
    let mut port = None;
    for line in listing.lines() {
        if let Some(name) = line.strip_prefix("Hardware Port: ") {
            port = Some(name.trim());
        } else if line.strip_prefix("Device: ").map(str::trim) == Some(device) {
            return port;
        }
    }
    None
}

/// Apple silicon tells `pmset` nothing about heat, so this asks for the level
/// in `<libkern/OSThermalNotification.h>` first.
pub fn heat(read: Read) -> Option<String> {
    let level = read(
        "/usr/bin/notifyutil",
        &["-g", "com.apple.system.thermalpressurelevel"],
    )
    .and_then(|t| t.split_whitespace().last()?.parse::<u8>().ok());
    let line = match level {
        Some(0) => "No heat warning.",
        Some(1) => "Heat: moderate. macOS may slow the Mac a little.",
        Some(2..) => "Heat: high. macOS is slowing the Mac to cool it.",
        None if read("/usr/bin/pmset", &["-g", "therm"])?.contains("No thermal warning") => {
            "No heat warning."
        }
        None => "macOS reports a heat warning.",
    };
    Some(line.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORTS: &str = "\nHardware Port: Thunderbolt Bridge\nDevice: bridge0\n\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: 00:00:00:00:00:00\n";
    const WIFI_AND_VPN: &str = "Network information\n\nIPv4 network interface information\n     en0 : flags      : 0x7 (IPv4,IPv6,DNS)\n           address    : 192.168.1.11\n           reach      : 0x00000002 (Reachable)\n   utun0 : flags      : 0x7 (IPv4,IPv6,DNS)\n           address    : 172.16.0.2\n           reach      : 0x00000002 (Reachable)\n\n   REACH : flags 0x00000002 (Reachable)\n\nIPv6 network interface information\n     en0 : flags      : 0x7 (IPv4,IPv6,DNS)\n           address    : 2401:db8::1\n           reach      : 0x00000002 (Reachable)\n\n   REACH : flags 0x00000002 (Reachable)\n\nNetwork interfaces: en0 utun0\n";

    fn network_of(nwi: &str) -> Option<String> {
        network(&|program, _| {
            Some(
                if program.ends_with("scutil") {
                    nwi
                } else {
                    PORTS
                }
                .to_string(),
            )
        })
    }

    #[test]
    fn names_the_network_in_use() {
        assert_eq!(
            network_of(WIFI_AND_VPN).unwrap(),
            "Network: Wi-Fi, address 192.168.1.11. A VPN is on."
        );
        let six = "IPv6 network interface information\n     en9 : flags      : 0x6 (IPv6,DNS)\n           address    : 2401:db8::1\n";
        assert_eq!(
            network_of(six).unwrap(),
            "Network: en9, address 2401:db8::1."
        );
    }

    #[test]
    fn says_when_there_is_none() {
        let none = "Network information\n\nIPv4 network interface information\n   No IPv4 states found\n\n   REACH : flags 0x00000000 (Not Reachable)\n";
        assert_eq!(network_of(none).unwrap(), "Network: not connected.");
        // Not being able to look is not the same as being offline.
        assert_eq!(network(&|_, _| None), None);
    }

    #[test]
    fn heat_comes_from_the_level_and_then_from_pmset() {
        let level = |n: &'static str| {
            heat(&|program, _| {
                program
                    .ends_with("notifyutil")
                    .then(|| format!("com.apple.system.thermalpressurelevel {n}\n"))
            })
            .unwrap()
        };
        assert_eq!(level("0"), "No heat warning.");
        assert!(level("1").contains("moderate"));
        assert!(level("3").contains("high"));
        let pmset = |text: &'static str| {
            heat(&|program, _| program.ends_with("pmset").then(|| text.to_string()))
        };
        assert_eq!(
            pmset("Note: No thermal warning level has been recorded").unwrap(),
            "No heat warning."
        );
        assert!(
            pmset("CPU_Speed_Limit = 50")
                .unwrap()
                .contains("heat warning")
        );
        assert_eq!(heat(&|_, _| None), None);
    }
}
