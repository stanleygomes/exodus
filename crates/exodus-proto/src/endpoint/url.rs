//! Parsing of remote server addresses (`https://host[:port]`).
//!
//! Hand-written instead of pulling a URL crate: Rex addresses are just a
//! scheme, a host and an optional port, such as `https://rex.example.ts.net`.

use crate::error::{Error, Result};

/// Default port of `https://` and `wss://`.
const HTTPS_PORT: u16 = 443;

/// A parsed remote address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAddr {
    /// Host name or IP address, without brackets (used for DNS and SNI).
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Value of the HTTP `Host` header (`host` or `host:port`).
    pub authority: String,
}

/// Parses `https://host[:port][/]` (or `wss://`).
///
/// A path, query or user part is refused: Rex serves its API at the root, and
/// account selection through a login server (`https://ACCOUNT@host`) is not
/// supported yet.
pub fn parse(url: &str) -> Result<RemoteAddr> {
    let invalid = |why: &str| Error::InvalidUrl(format!("{url}: {why}"));
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("wss://"))
        .ok_or_else(|| invalid("must start with https://"))?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.contains(['/', '?', '#']) {
        return Err(invalid("only the server address is allowed, no path"));
    }
    if authority.contains('@') {
        return Err(invalid("login server accounts are not supported"));
    }
    let (host, port) = split_host_port(authority).ok_or_else(|| invalid("bad host or port"))?;
    if host.is_empty() {
        return Err(invalid("missing host"));
    }
    Ok(RemoteAddr {
        authority: authority.to_owned(),
        host: host.to_owned(),
        port,
    })
}

/// Splits `host`, `host:port`, `[v6]` or `[v6]:port`.
fn split_host_port(authority: &str) -> Option<(&str, u16)> {
    if let Some(v6) = authority.strip_prefix('[') {
        let (host, after) = v6.split_once(']')?;
        return match after {
            "" => Some((host, HTTPS_PORT)),
            _ => Some((host, parse_port(after.strip_prefix(':')?)?)),
        };
    }
    match authority.split_once(':') {
        None => Some((authority, HTTPS_PORT)),
        Some((host, port)) => Some((host, parse_port(port)?)),
    }
}

fn parse_port(s: &str) -> Option<u16> {
    s.parse().ok().filter(|p| *p != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(url: &str) -> (String, u16, String) {
        let a = parse(url).unwrap();
        (a.host, a.port, a.authority)
    }

    #[test]
    fn parses_hosts_and_ports() {
        let t = |h: &str, p, a: &str| (h.to_owned(), p, a.to_owned());
        assert_eq!(
            ok("https://rex.example.ts.net"),
            t("rex.example.ts.net", 443, "rex.example.ts.net")
        );
        assert_eq!(ok("https://h:8443/"), t("h", 8443, "h:8443"));
        assert_eq!(ok("wss://127.0.0.1:9"), t("127.0.0.1", 9, "127.0.0.1:9"));
        assert_eq!(ok("https://[::1]:7297"), t("::1", 7297, "[::1]:7297"));
        assert_eq!(ok("https://[::1]"), t("::1", 443, "[::1]"));
    }

    #[test]
    fn refuses_what_rex_does_not_serve() {
        for bad in [
            "http://h",
            "h:443",
            "https://",
            "https://h/api",
            "https://h?x",
            "https://me@h",
            "https://h:0",
            "https://h:99999",
            "https://h:x",
            "https://[::1",
            "https://[::1]x",
        ] {
            assert!(matches!(parse(bad), Err(Error::InvalidUrl(_))), "{bad}");
        }
    }
}
