//! Ports of remote terminals opened on this machine (dono, 2026-12-26: o
//! painel "Ports" do VS Code Remote): which ports are new and deserve the
//! notice, which port to listen on here and the URL to open.
//!
//! - [`Watch`]: the ports of each terminal; a port that opens after the
//!   first reading is new (the ones already open when the app connects go
//!   only to the chip). A port the person ignored stays quiet.
//! - [`bind_near`]: the same port as on the host by default, because apps
//!   put `localhost:<port>` in `APP_URL`, cookies and OAuth redirects; the
//!   next free one only when it's taken here.
//! - [`browser_url`]: `http://localhost:<port>/`, or `<sub>.localhost`
//!   for apps that read the tenant from the host name (browsers send every
//!   `*.localhost` to this machine).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

/// How many ports after the wanted one [`bind_near`] tries.
const NEARBY: u16 = 20;

/// The ports of every terminal of one host, keyed by `K` (session and
/// block).
#[derive(Debug)]
pub struct Watch<K> {
    terminals: HashMap<K, Vec<u16>>,
    /// Ignored ports, by session ID.
    ignored: HashSet<(String, u16)>,
}

impl<K> Default for Watch<K> {
    fn default() -> Self {
        Self {
            terminals: HashMap::new(),
            ignored: HashSet::new(),
        }
    }
}

impl<K: Eq + Hash + Clone> Watch<K> {
    /// The reading taken when the terminal appeared: nothing is new.
    pub fn seed(&mut self, key: K, ports: Vec<u16>) {
        self.terminals.insert(key, ports);
    }

    /// A `ports_changed`: stores the list and returns the ports that
    /// opened since the last one and that `session` doesn't ignore.
    pub fn update(&mut self, key: K, session: &str, ports: Vec<u16>) -> Vec<u16> {
        let before = self.terminals.get(&key).cloned().unwrap_or_default();
        let new = ports
            .iter()
            .copied()
            .filter(|p| !before.contains(p))
            .filter(|p| !self.ignored.contains(&(session.to_owned(), *p)))
            .collect();
        self.terminals.insert(key, ports);
        new
    }

    /// The ports of one terminal, in order.
    #[must_use]
    pub fn ports(&self, key: &K) -> &[u16] {
        self.terminals.get(key).map_or(&[], Vec::as_slice)
    }

    /// Every terminal and its ports.
    pub fn all(&self) -> impl Iterator<Item = (&K, &[u16])> {
        self.terminals.iter().map(|(k, v)| (k, v.as_slice()))
    }

    /// The terminal is gone.
    pub fn forget(&mut self, key: &K) {
        self.terminals.remove(key);
    }

    /// Everything is gone (the host disconnected).
    pub fn clear(&mut self) {
        self.terminals.clear();
    }

    /// Never announce `port` of `session` again (until the app restarts).
    pub fn ignore(&mut self, session: &str, port: u16) {
        self.ignored.insert((session.to_owned(), port));
    }
}

/// A port bound here for a forward.
#[derive(Debug)]
pub struct Bound {
    /// The listener on `127.0.0.1`.
    pub listener: TcpListener,
    /// Its port.
    pub port: u16,
    /// Not the wanted port: that one is taken on this machine.
    pub moved: bool,
}

/// Listens on `127.0.0.1:wanted` or, if it's taken here, on the next free
/// port (then any free one). A port counts as taken when something holds
/// it on `::1` too: the browser may try `localhost` there first.
pub fn bind_near(wanted: u16) -> io::Result<Bound> {
    let mut tries = (0..=NEARBY).filter_map(|i| wanted.checked_add(i));
    let found = tries.find_map(|port| {
        let listener = bind_v4(port).ok()?;
        v6_free(port).then_some(listener)
    });
    let (listener, moved) = match found {
        Some(l) => {
            let moved = l.local_addr()?.port() != wanted;
            (l, moved)
        }
        None => (bind_v4(0)?, true),
    };
    let port = listener.local_addr()?.port();
    Ok(Bound {
        listener,
        port,
        moved,
    })
}

/// Nothing listens on `port` here (`127.0.0.1` and `::1`).
#[must_use]
pub fn port_free(port: u16) -> bool {
    bind_v4(port).is_ok() && v6_free(port)
}

fn bind_v4(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
}

/// `::1:port` is free (or this machine has no IPv6 loopback).
fn v6_free(port: u16) -> bool {
    match TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))) {
        Ok(_) => true,
        Err(e) => e.kind() != io::ErrorKind::AddrInUse,
    }
}

/// A valid `<sub>` for `<sub>.localhost`: labels of letters, digits and
/// `-`, split by dots, none empty and none starting or ending in `-`.
#[must_use]
pub fn valid_subdomain(sub: &str) -> bool {
    !sub.is_empty()
        && sub.len() <= 200
        && sub.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// The address to open: `http://localhost:<port>/` or, with a valid
/// subdomain, `http://<sub>.localhost:<port>/`.
#[must_use]
pub fn browser_url(port: u16, sub: Option<&str>) -> String {
    match sub.map(str::trim).filter(|s| valid_subdomain(s)) {
        Some(s) => format!("http://{}.localhost:{port}/", s.to_ascii_lowercase()),
        None => format!("http://localhost:{port}/"),
    }
}

/// A port typed by hand (`8010`, ` 8010 `); 0 and junk are `None`.
#[must_use]
pub fn parse_port(text: &str) -> Option<u16> {
    text.trim().parse().ok().filter(|p| *p != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_ports_are_not_new() {
        let mut w = Watch::default();
        w.seed("t1", vec![3000]);
        assert_eq!(w.update("t1", "s", vec![3000, 8010]), vec![8010]);
        assert_eq!(w.update("t1", "s", vec![8010]), Vec::<u16>::new());
        // Closed and opened again: new again.
        assert_eq!(w.update("t1", "s", vec![8010, 3000]), vec![3000]);
        assert_eq!(w.ports(&"t1"), &[8010, 3000]);
    }

    #[test]
    fn an_event_before_the_seed_announces() {
        let mut w = Watch::default();
        assert_eq!(w.update("t1", "s", vec![5173]), vec![5173]);
    }

    #[test]
    fn ignored_ports_stay_quiet_in_that_session() {
        let mut w = Watch::default();
        w.ignore("s", 9229);
        assert_eq!(w.update("t1", "s", vec![9229, 8010]), vec![8010]);
        assert_eq!(w.update("t2", "other", vec![9229]), vec![9229]);
    }

    #[test]
    fn forget_and_clear() {
        let mut w = Watch::default();
        w.seed("t1", vec![1]);
        w.seed("t2", vec![2]);
        w.forget(&"t1");
        assert!(w.ports(&"t1").is_empty());
        assert_eq!(w.all().count(), 1);
        w.clear();
        assert_eq!(w.all().count(), 0);
    }

    #[test]
    fn binds_the_same_port_when_free() {
        let probe = bind_v4(0).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let b = bind_near(port).unwrap();
        assert_eq!((b.port, b.moved), (port, false));
    }

    #[test]
    fn moves_to_another_port_when_taken() {
        let taken = bind_v4(0).unwrap();
        let port = taken.local_addr().unwrap().port();
        let b = bind_near(port).unwrap();
        assert!(b.moved);
        assert_ne!(b.port, port);
        assert_eq!(b.listener.local_addr().unwrap().port(), b.port);
    }

    #[test]
    fn free_and_taken() {
        let taken = bind_v4(0).unwrap();
        assert!(!port_free(taken.local_addr().unwrap().port()));
    }

    #[test]
    fn urls() {
        assert_eq!(browser_url(8010, None), "http://localhost:8010/");
        assert_eq!(
            browser_url(8010, Some(" Acme ")),
            "http://acme.localhost:8010/"
        );
        assert_eq!(
            browser_url(8010, Some("a.b-c")),
            "http://a.b-c.localhost:8010/"
        );
        assert_eq!(browser_url(8010, Some("x/y")), "http://localhost:8010/");
        assert_eq!(browser_url(8010, Some("")), "http://localhost:8010/");
    }

    #[test]
    fn subdomains() {
        assert!(valid_subdomain("tenant-1"));
        assert!(!valid_subdomain("-x"));
        assert!(!valid_subdomain("a..b"));
        assert!(!valid_subdomain("a_b"));
    }

    #[test]
    fn typed_ports() {
        assert_eq!(parse_port(" 8010 "), Some(8010));
        assert_eq!(parse_port("0"), None);
        assert_eq!(parse_port("http"), None);
        assert_eq!(parse_port("70000"), None);
    }
}
