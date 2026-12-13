//! Splits the terminal byte stream into snapshot, raw VT and Rex messages.
//!
//! Stream = GHOSTSNP snapshot, then VT bytes with in-band APCs
//! `ESC _ rex1;<nonce>;<json> ESC \`. APCs with another nonce were printed by
//! a program and stay in the output untouched.

use bytes::Bytes;
use serde::Deserialize;

use super::{DataEvent, Theme};

/// Bigger unterminated Rex APCs are treated as plain output (defensive).
const MAX_APC: usize = 1 << 20;
const ST: &[u8] = b"\x1b\\";

/// Incremental parser; state survives resumes (chunk boundaries mean nothing).
#[derive(Debug)]
pub struct StreamParser {
    marker: Vec<u8>,
    in_snapshot: bool,
    pending: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Apc {
    Resize { cols: u16, rows: u16 },
    Theme(Theme),
    ChildExited { exit_code: i32 },
}

impl StreamParser {
    /// Parser for a fresh stream (expects a snapshot first).
    pub fn new(nonce: u64) -> Self {
        Self {
            marker: format!("\x1b_rex1;{nonce};").into_bytes(),
            in_snapshot: true,
            pending: Vec::new(),
        }
    }

    /// Feeds the next stream bytes and returns the events they complete.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<DataEvent> {
        let mut out = Vec::new();
        // Only the new bytes (plus a marker-sized overlap) need searching.
        let search_from = self.pending.len().saturating_sub(self.marker.len());
        self.pending.extend_from_slice(chunk);
        let buf = std::mem::take(&mut self.pending);
        let mut start = 0;
        if self.in_snapshot {
            match find(&buf[search_from..], &self.marker) {
                Some(off) => {
                    let end = search_from + off;
                    out.push(DataEvent::Snapshot(buf[..end].to_vec()));
                    self.in_snapshot = false;
                    start = end;
                }
                None => {
                    self.pending = buf;
                    return out;
                }
            }
        }
        let keep = self.scan(&buf, start, &mut out);
        self.pending = buf[keep..].to_vec();
        out
    }

    /// Emits output and messages from `buf[start..]`; returns where the
    /// unfinished tail (kept for the next chunk) begins.
    fn scan(&self, buf: &[u8], start: usize, out: &mut Vec<DataEvent>) -> usize {
        let mut text_from = start;
        let mut i = start;
        while let Some(off) = buf[i..].iter().position(|&b| b == 0x1b) {
            let esc = i + off;
            let rest = &buf[esc..];
            if rest.len() < self.marker.len() {
                if self.marker.starts_with(rest) {
                    emit_output(&buf[text_from..esc], out);
                    return esc;
                }
                i = esc + 1;
                continue;
            }
            if !rest.starts_with(&self.marker) {
                i = esc + 1;
                continue;
            }
            let body_from = esc + self.marker.len();
            let Some(len) = find(&buf[body_from..], ST) else {
                if buf.len() - esc > MAX_APC {
                    tracing::warn!("unterminated Rex message; passing it through");
                    i = esc + 1;
                    continue;
                }
                emit_output(&buf[text_from..esc], out);
                return esc;
            };
            emit_output(&buf[text_from..esc], out);
            push_apc(&buf[body_from..body_from + len], out);
            i = body_from + len + ST.len();
            text_from = i;
        }
        emit_output(&buf[text_from..], out);
        buf.len()
    }

    /// Bytes held back waiting for the rest of a message or the snapshot.
    pub fn buffered(&self) -> usize {
        self.pending.len()
    }
}

fn emit_output(bytes: &[u8], out: &mut Vec<DataEvent>) {
    if !bytes.is_empty() {
        out.push(DataEvent::Output(Bytes::copy_from_slice(bytes)));
    }
}

/// Message types this client understands; a failure on one of them means
/// state (size, theme, exit) was lost, unlike an unknown type.
const KNOWN_TYPES: &[&str] = &["resize", "theme", "child_exited"];

fn push_apc(json: &[u8], out: &mut Vec<DataEvent>) {
    match serde_json::from_slice::<Apc>(json) {
        Ok(Apc::Resize { cols, rows }) => out.push(DataEvent::Size { cols, rows }),
        Ok(Apc::Theme(t)) => out.push(DataEvent::Theme(t)),
        Ok(Apc::ChildExited { exit_code }) => out.push(DataEvent::Exit { exit_code }),
        Err(e) => out.extend(skipped(json, &e)),
    }
}

/// What a message that failed to parse becomes: a resync request if its type
/// is known (state was lost), nothing if it is a type we don't know.
fn skipped(json: &[u8], error: &serde_json::Error) -> Option<DataEvent> {
    let Some(message_type) = known_type(json) else {
        tracing::debug!(msg = %String::from_utf8_lossy(json), "skipping Rex message");
        return None;
    };
    tracing::warn!(%message_type, %error, "malformed Rex message");
    Some(DataEvent::Resync { message_type })
}

/// The `type` of a Rex message, if it is one of [`KNOWN_TYPES`].
fn known_type(json: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let kind = value.get("type")?.as_str()?;
    KNOWN_TYPES.contains(&kind).then(|| kind.to_owned())
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONCE: u64 = 42;

    fn apc(json: &str) -> Vec<u8> {
        format!("\x1b_rex1;{NONCE};{json}\x1b\\").into_bytes()
    }

    fn output(events: &[DataEvent]) -> Vec<u8> {
        events
            .iter()
            .filter_map(|e| match e {
                DataEvent::Output(b) => Some(b.to_vec()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn stream() -> Vec<u8> {
        let mut s = b"GHOSTSNP\x01\x00snap".to_vec();
        s.extend(apc(r#"{"type":"resize","cols":80,"rows":24,"owner":null}"#));
        s.extend(b"hi\x1b[31m red\x1b_rex1;7;{\"type\":\"resize\"}\x1b\\");
        s.extend(apc(r#"{"type":"future_thing"}"#));
        s.extend(apc(r#"{"type":"child_exited","exit_code":3}"#));
        s
    }

    #[test]
    fn whole_stream_at_once() {
        let mut p = StreamParser::new(NONCE);
        let ev = p.feed(&stream());
        assert_eq!(ev[0], DataEvent::Snapshot(b"GHOSTSNP\x01\x00snap".to_vec()));
        assert_eq!(ev[1], DataEvent::Size { cols: 80, rows: 24 });
        assert_eq!(
            output(&ev),
            b"hi\x1b[31m red\x1b_rex1;7;{\"type\":\"resize\"}\x1b\\".to_vec()
        );
        assert_eq!(ev.last(), Some(&DataEvent::Exit { exit_code: 3 }));
        assert_eq!(p.buffered(), 0);
    }

    #[test]
    fn every_split_point_gives_same_result() {
        let s = stream();
        let mut whole = StreamParser::new(NONCE);
        let reference = whole.feed(&s);
        for cut in 0..s.len() {
            let mut p = StreamParser::new(NONCE);
            let mut ev = p.feed(&s[..cut]);
            ev.extend(p.feed(&s[cut..]));
            assert_eq!(output(&ev), output(&reference), "cut at {cut}");
            let typed = |v: &[DataEvent]| {
                v.iter()
                    .filter(|e| !matches!(e, DataEvent::Output(_)))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(typed(&ev), typed(&reference), "cut at {cut}");
        }
    }

    #[test]
    fn malformed_known_message_asks_for_resync() {
        let mut p = StreamParser::new(NONCE);
        p.feed(&stream());
        let mut bytes = apc(r#"{"type":"resize","cols":"wide","rows":24}"#);
        bytes.extend(apc(r#"{"type":"theme","foreground":5}"#));
        bytes.extend(apc(r#"{"type":"future_thing","x":1}"#));
        bytes.extend(apc("not json"));
        let ev = p.feed(&bytes);
        assert_eq!(
            ev,
            vec![
                DataEvent::Resync {
                    message_type: "resize".into()
                },
                DataEvent::Resync {
                    message_type: "theme".into()
                },
            ]
        );
    }

    #[test]
    fn trailing_esc_is_flushed_when_not_a_marker() {
        let mut p = StreamParser::new(NONCE);
        p.feed(&stream());
        let ev = p.feed(b"x\x1b");
        assert_eq!(output(&ev), b"x");
        let ev = p.feed(b"[0m");
        assert_eq!(output(&ev), b"\x1b[0m");
    }
}
