//! Finds out which process accepts TCP connections on which port. Reads `/proc` only.

use std::collections::{BTreeSet, HashSet};
use std::fs;

use super::containment::all_processes;

/// The ports on which any of `processes` accepts connections.
pub fn listening(processes: &BTreeSet<i32>) -> Vec<u16> {
    let sockets: HashSet<u64> = processes.iter().copied().flat_map(sockets_of).collect();
    let ports: BTreeSet<u16> = listeners()
        .filter(|(_, socket)| sockets.contains(socket))
        .map(|(port, _)| port)
        .collect();
    ports.into_iter().collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum PortUse {
    Free,
    UsedBy {
        name: String,
        pid: i32,
    },
    /// By a process of another user.
    UsedByUnknown,
}

impl PortUse {
    /// Who uses the port, as part of a sentence.
    pub fn description(&self) -> Option<String> {
        match self {
            Self::Free => None,
            Self::UsedBy { name, pid } => Some(format!("{name} (process {pid})")),
            Self::UsedByUnknown => Some("a program of another user".to_owned()),
        }
    }
}

pub fn use_of(port: u16) -> PortUse {
    let sockets: HashSet<u64> = listeners()
        .filter(|(used, _)| *used == port)
        .map(|(_, socket)| socket)
        .collect();
    if sockets.is_empty() {
        return PortUse::Free;
    }
    all_processes()
        .find(|pid| sockets_of(*pid).any(|socket| sockets.contains(&socket)))
        .map_or(PortUse::UsedByUnknown, |pid| PortUse::UsedBy {
            name: fs::read_to_string(format!("/proc/{pid}/comm"))
                .map_or_else(|_| "unknown".to_owned(), |name| name.trim().to_owned()),
            pid,
        })
}

/// Port and socket number of everything that listens, for IPv4 and IPv6.
fn listeners() -> impl Iterator<Item = (u16, u64)> {
    ["/proc/self/net/tcp", "/proc/self/net/tcp6"]
        .into_iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .flat_map(|table| table.lines().filter_map(parse_listener).collect::<Vec<_>>())
}

fn parse_listener(line: &str) -> Option<(u16, u64)> {
    const LISTEN: &str = "0A";
    let mut fields = line.split_whitespace();
    let port = fields.nth(1)?.rsplit_once(':')?.1;
    if fields.nth(1)? != LISTEN {
        return None;
    }
    let socket = fields.nth(5)?.parse().ok()?;
    Some((u16::from_str_radix(port, 16).ok()?, socket))
}

fn sockets_of(pid: i32) -> impl Iterator<Item = u64> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let target = fs::read_link(entry.ok()?.path()).ok()?;
            let number = target.to_str()?.strip_prefix("socket:[")?;
            number.strip_suffix(']')?.parse().ok()
        })
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn only_listening_sockets_count() {
        let listening = "   0: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1 x";
        let connected = listening.replace(" 0A ", " 01 ");
        assert_eq!(parse_listener(listening), Some((3000, 4242)));
        assert_eq!(parse_listener(&connected), None);
        assert_eq!(parse_listener("  sl  local_address rem_address   st"), None);
    }

    #[test]
    fn finds_the_process_behind_a_port() {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = TcpListener::bind(address) else {
                continue; // No IPv6 on this machine.
            };
            let port = listener.local_addr().unwrap().port();
            let this = std::process::id() as i32;
            assert!(super::listening(&BTreeSet::from([this])).contains(&port));
            assert!(!super::listening(&BTreeSet::from([1])).contains(&port));
            assert!(matches!(use_of(port), PortUse::UsedBy { pid, .. } if pid == this));
            drop(listener);
            assert_eq!(use_of(port), PortUse::Free);
        }
    }
}
