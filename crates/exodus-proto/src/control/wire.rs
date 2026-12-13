//! Control-connection messages (`rex.control.v1`) and `seq` tracking.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result, ServerError};
use crate::event::{Event, EventMsg};
use crate::ids::ClientId;

/// API revision this client is written for.
pub const API_REVISION: u32 = 31;
/// Control subprotocol.
pub const CONTROL_SUBPROTOCOL: &str = "rex.control.v1";
/// The hello must stay under this many bytes.
const MAX_HELLO_BYTES: usize = 512;

/// How this client describes itself in the hello.
#[derive(Debug, Clone, Serialize)]
pub struct ClientInfo {
    /// `app`, `cli`, `agent` or `other`.
    pub kind: String,
    /// `linux`, ...
    pub platform: String,
    /// Program name.
    pub name: String,
    /// Program version.
    pub version: String,
    /// Optional label shared by a user's devices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl Default for ClientInfo {
    fn default() -> Self {
        Self {
            kind: "app".into(),
            platform: "linux".into(),
            name: "exodus".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            label: None,
        }
    }
}

#[derive(Serialize)]
struct Hello<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    api_revision: u32,
    client: &'a ClientInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    reconnect_token: Option<&'a str>,
}

/// Encodes the hello, enforcing the 512-byte limit.
pub fn hello_json(client: &ClientInfo, reconnect_token: Option<&str>) -> Result<String> {
    let json = serde_json::to_string(&Hello {
        kind: "hello",
        api_revision: API_REVISION,
        client,
        reconnect_token,
    })?;
    if json.len() >= MAX_HELLO_BYTES {
        return Err(Error::Protocol("hello exceeds 512 bytes".into()));
    }
    Ok(json)
}

/// The server's welcome, minus fields this client ignores.
#[derive(Debug, Clone, Deserialize)]
pub struct Welcome {
    /// Must be `rex.control.v1`.
    pub protocol: String,
    /// Connection limits.
    pub limits: Limits,
    /// Client identity; absent on servers that can't resume clients.
    pub client: Option<WelcomeClient>,
    /// Negotiated API revision.
    #[serde(default)]
    pub api_revision: u32,
    /// Newest revision the server speaks.
    #[serde(default)]
    pub api_server_revision: u32,
}

/// `welcome.limits`.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Limits {
    /// Largest message in either direction.
    pub max_message_bytes: usize,
}

/// `welcome.client`.
#[derive(Clone, Deserialize)]
pub struct WelcomeClient {
    /// Client ID, stable across reconnects.
    pub id: ClientId,
    /// Secret for the next hello. Never log it.
    pub reconnect_token: String,
    /// True when this connection continued an existing client.
    #[serde(default)]
    pub resumed: bool,
}

impl std::fmt::Debug for WelcomeClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WelcomeClient")
            .field("id", &self.id)
            .field("resumed", &self.resumed)
            .finish_non_exhaustive()
    }
}

/// Error for a close frame that came instead of the welcome. Close 1008
/// with `no common API revision: ...` means the versions can't talk.
pub fn closed_before_welcome(code: u16, reason: String) -> Error {
    if code == 1008 && reason.starts_with("no common API revision") {
        Error::Incompatible(reason)
    } else {
        Error::Closed { code, reason }
    }
}

/// Parses and checks the welcome.
pub fn parse_welcome(text: &str) -> Result<Welcome> {
    let value: Value = serde_json::from_str(text)?;
    if value.get("type").and_then(Value::as_str) != Some("welcome") {
        return Err(Error::Protocol("first message is not a welcome".into()));
    }
    let welcome: Welcome = serde_json::from_value(value)?;
    if welcome.protocol != CONTROL_SUBPROTOCOL {
        return Err(Error::Protocol(format!("protocol {}", welcome.protocol)));
    }
    Ok(welcome)
}

/// A successful response.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// Last event seq queued before the request ran: apply later events on top.
    pub seq: u64,
    /// Result payload (`null` when absent).
    pub payload: Value,
}

/// A message from the server after the welcome.
#[derive(Debug)]
pub enum ServerMsg {
    /// Answer to request `id`.
    Response {
        /// Request ID.
        id: String,
        /// Result or server error.
        result: std::result::Result<Response, ServerError>,
    },
    /// An event.
    Event(EventMsg),
    /// A message type this client doesn't know (skip it).
    Unknown(String),
}

#[derive(Deserialize)]
struct RawMsg {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    #[serde(default)]
    seq: u64,
    #[serde(default)]
    payload: Value,
    error: Option<ServerError>,
}

/// Classifies one text message.
pub fn parse_server_msg(text: &str) -> Result<ServerMsg> {
    let raw: RawMsg = serde_json::from_str(text)?;
    Ok(match raw.kind.as_str() {
        "response" => ServerMsg::Response {
            id: raw.id.unwrap_or_default(),
            result: match raw.error {
                Some(err) => Err(err),
                None => Ok(Response {
                    seq: raw.seq,
                    payload: raw.payload,
                }),
            },
        },
        "event" => ServerMsg::Event(EventMsg {
            seq: raw.seq,
            event: Event::parse(&raw.payload),
        }),
        other => ServerMsg::Unknown(other.to_owned()),
    })
}

/// Encodes a request.
pub fn request_json(id: &str, method: &str, payload: &Value) -> Result<String> {
    let mut req = serde_json::json!({ "type": "request", "id": id, "method": method });
    if !payload.is_null() {
        req["payload"] = payload.clone();
    }
    Ok(serde_json::to_string(&req)?)
}

/// Detects gaps in the per-connection event `seq` (must be 1, 2, 3...).
#[derive(Debug, Default)]
pub struct SeqTracker {
    last: u64,
}

/// A hole in the event sequence: events were lost, so state must be re-read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeqGap {
    /// Seq that should have come.
    pub expected: u64,
    /// Seq that came.
    pub got: u64,
}

impl SeqTracker {
    /// Records an event seq; returns the gap if it isn't `last + 1`.
    pub fn observe(&mut self, seq: u64) -> Option<SeqGap> {
        let expected = self.last + 1;
        self.last = seq;
        (seq != expected).then_some(SeqGap { expected, got: seq })
    }

    /// Last seq seen.
    pub fn last(&self) -> u64 {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_mismatch_close_is_typed() {
        let e = closed_before_welcome(1008, "no common API revision: update the client".into());
        assert!(matches!(e, Error::Incompatible(r) if r.contains("update the client")));
        let e = closed_before_welcome(1008, "event backlog exceeded".into());
        assert!(matches!(e, Error::Closed { code: 1008, .. }));
    }

    #[test]
    fn hello_shape_and_limit() {
        let json = hello_json(&ClientInfo::default(), Some("tok")).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["type"], "hello");
        assert_eq!(v["api_revision"], 31);
        assert_eq!(v["reconnect_token"], "tok");
        let long = ClientInfo {
            name: "x".repeat(600),
            ..ClientInfo::default()
        };
        assert!(hello_json(&long, None).is_err());
    }

    #[test]
    fn seq_gaps() {
        let mut t = SeqTracker::default();
        assert_eq!(t.observe(1), None);
        assert_eq!(t.observe(2), None);
        assert_eq!(
            t.observe(5),
            Some(SeqGap {
                expected: 3,
                got: 5
            })
        );
        assert_eq!(t.observe(6), None);
    }

    #[test]
    fn unknown_type_is_skipped() {
        let m = parse_server_msg(r#"{"type":"telemetry","x":1}"#).unwrap();
        assert!(matches!(m, ServerMsg::Unknown(t) if t == "telemetry"));
    }
}
