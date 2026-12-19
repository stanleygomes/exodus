//! JWT: decode a token to read its header and claims (owner, 2026-12-19:
//! the Solomon dev tool, from the terminal selection). Reading only: the
//! signature is not checked and nothing is signed here.

use super::{Indent, json};

/// Time claims shown as dates, in display order.
pub const TIME_CLAIMS: [&str; 3] = ["exp", "iat", "nbf"];

/// Why a text is not a readable JWT.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JwtError {
    /// Not three base64url parts separated by dots.
    #[error("not a JWT")]
    Shape,
    /// The header or payload is not base64url-encoded JSON.
    #[error("JWT part is not JSON")]
    Part,
}

/// A decoded token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jwt {
    /// The `{"header": …, "payload": …}` object, pretty printed, with
    /// numbers and key order as they were in the token.
    pub pretty: String,
    /// The time claims of the payload that are integers (`exp`…), in
    /// Unix seconds.
    pub times: Vec<(&'static str, i64)>,
}

impl Jwt {
    /// The `exp` claim, if any.
    #[must_use]
    pub fn expires(&self) -> Option<i64> {
        self.times
            .iter()
            .find(|(k, _)| *k == "exp")
            .map(|(_, v)| *v)
    }
}

/// The token without the whitespace a terminal wrap puts in it.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether the text has the shape of a JWT (`eyJ….….…`).
#[must_use]
pub fn looks_like(text: &str) -> bool {
    let t = compact(text);
    let parts: Vec<&str> = t.split('.').collect();
    parts.len() == 3
        && t.starts_with("eyJ")
        && parts[..2].iter().all(|p| !p.is_empty())
        && parts.iter().all(|p| p.bytes().all(is_b64url))
}

/// Decodes header and payload.
pub fn decode(text: &str) -> Result<Jwt, JwtError> {
    if !looks_like(text) {
        return Err(JwtError::Shape);
    }
    let t = compact(text);
    let mut parts = t.split('.');
    let mut part = || -> Result<String, JwtError> {
        let raw = parts.next().ok_or(JwtError::Shape)?;
        let bytes = b64url(raw).ok_or(JwtError::Part)?;
        String::from_utf8(bytes).map_err(|_| JwtError::Part)
    };
    let (header, payload) = (part()?, part()?);
    let joined = format!("{{\"header\":{header},\"payload\":{payload}}}");
    let pretty = json::pretty(&joined, Indent::Spaces(2)).map_err(|_| JwtError::Part)?;
    let claims: serde_json::Value = serde_json::from_str(&payload).map_err(|_| JwtError::Part)?;
    let times = TIME_CLAIMS
        .iter()
        .filter_map(|k| claims.get(*k)?.as_i64().map(|v| (*k, v)))
        .collect();
    Ok(Jwt { pretty, times })
}

fn is_b64url(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// base64url without padding (a trailing `=` is tolerated).
fn b64url(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in text.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // {"alg":"HS256","typ":"JWT"} . {"sub":"davi","exp":1797000000,"iat":1796990000,"big":12345678901234567890}
    const TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJkYXZpIiwiZXhwIjoxNzk3MDAwMDAwLCJpYXQiOjE3OTY5OTAwMDAsImJpZyI6MTIzNDU2Nzg5MDEyMzQ1Njc4OTB9.c2ln";

    #[test]
    fn decodifica_header_payload_e_tempos() {
        let jwt = decode(TOKEN).unwrap();
        assert!(jwt.pretty.contains("\"alg\": \"HS256\""));
        assert!(jwt.pretty.contains("\"big\": 12345678901234567890"));
        assert_eq!(
            jwt.times,
            vec![("exp", 1_797_000_000), ("iat", 1_796_990_000)]
        );
        assert_eq!(jwt.expires(), Some(1_797_000_000));
    }

    #[test]
    fn aceita_token_quebrado_em_linhas() {
        let wrapped = format!("{}\n  {}", &TOKEN[..40], &TOKEN[40..]);
        assert_eq!(decode(&wrapped).unwrap(), decode(TOKEN).unwrap());
    }

    #[test]
    fn recusa_o_que_nao_e_jwt() {
        assert!(!looks_like("a.b.c"));
        assert!(!looks_like("eyJhbGciOiJIUzI1NiJ9.e30"));
        assert_eq!(decode("eyJub3Rqc29u.e30.x"), Err(JwtError::Part));
        assert_eq!(b64url("aGk"), Some(b"hi".to_vec()));
    }
}
