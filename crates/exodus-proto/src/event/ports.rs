//! The TCP ports that programs in a terminal listen on: the reply of
//! `com.superlogical.terminal.ports` and the payload of its
//! `ports_changed` event (same shape, the whole list each time).
//!
//! The server rescans every second while a terminal has input or output,
//! so a port shows up about a second after it opens. Only processes still
//! attached to the terminal count: a daemon's ports (such as
//! `docker compose up -d`) never appear.

use serde::Deserialize;

use super::block::ProcessInfo;

/// Every port a terminal's programs listen on.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct TerminalPorts {
    /// `ok`, `partial` (some processes couldn't be looked at) or
    /// `unsupported`; anything else counts as partial.
    #[serde(default)]
    pub status: String,
    /// Sorted by port, then address; one entry per protocol, address and port.
    #[serde(default)]
    pub ports: Vec<ListeningPort>,
    /// The processes that hold the ports, by pid.
    #[serde(default)]
    pub processes: Vec<ProcessInfo>,
    /// Entries were left out so the reply fits in one message.
    #[serde(default)]
    pub truncated: bool,
}

/// One listening socket.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ListeningPort {
    /// Port number.
    pub port: u16,
    /// Bound address as an IP literal (`127.0.0.1`, `::`, `0.0.0.0`...).
    #[serde(default)]
    pub address: String,
    /// `tcp` today; skip what you don't know.
    #[serde(default)]
    pub protocol: String,
    /// When the server first saw it (RFC 3339).
    #[serde(default)]
    pub first_seen_at: String,
    /// Process holding the socket, when known.
    pub pid: Option<u32>,
}

impl TerminalPorts {
    /// The TCP ports, each number once (a port on IPv4 and IPv6 is one).
    #[must_use]
    pub fn tcp_ports(&self) -> Vec<u16> {
        let mut out: Vec<u16> = self
            .ports
            .iter()
            .filter(|p| p.protocol == "tcp")
            .map(|p| p.port)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Label of the program holding `port` (`node`, a script path...).
    #[must_use]
    pub fn holder(&self, port: u16) -> Option<&str> {
        let pid = self.ports.iter().find(|p| p.port == port)?.pid?;
        let process = self.processes.iter().find(|p| p.pid == pid)?;
        Some(process.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Captured from `rex events` while `python3 -m http.server` started.
    fn sample() -> TerminalPorts {
        serde_json::from_value(json!({
            "status": "ok",
            "ports": [
                {"port": 18765, "address": "127.0.0.1", "protocol": "tcp",
                 "first_seen_at": "2026-12-26T10:58:23Z", "pid": 45460},
                {"port": 18765, "address": "::1", "protocol": "tcp",
                 "first_seen_at": "2026-12-26T10:58:23Z", "pid": 45460},
                {"port": 53, "address": "0.0.0.0", "protocol": "udp",
                 "first_seen_at": "2026-12-26T10:58:23Z"}
            ],
            "processes": [{"pid": 45460, "user_id": 1000, "name": "python3.14",
                           "argv0": "python3", "cwd": "/home/x"}]
        }))
        .unwrap()
    }

    #[test]
    fn tcp_ports_once_each() {
        assert_eq!(sample().tcp_ports(), vec![18765]);
    }

    #[test]
    fn holder_is_the_process_label() {
        assert_eq!(sample().holder(18765), Some("python3"));
        assert_eq!(sample().holder(1), None);
    }
}
