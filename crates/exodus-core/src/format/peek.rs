//! Peeks at a selected text (owner, 2026-12-19: the Solomon dev tools as
//! "read what the output shows"): Base64, percent-encoded URLs, query
//! strings, UUIDs and Unix timestamps. Each detector is strict, so the
//! selection menu only offers what really fits.

/// Shortest Base64 worth offering ("test" and "abcd" are valid Base64).
const MIN_BASE64: usize = 8;

/// Timestamps between 2001-09-09 and 2100-01-01, in seconds.
const TIMESTAMP_RANGE: std::ops::Range<i64> = 1_000_000_000..4_102_444_800;

/// Seconds between the Gregorian epoch (UUID v1) and the Unix epoch, in
/// 100 ns units.
const GREGORIAN_OFFSET: i64 = 0x01B2_1DD2_1381_4000;

/// Base64 (standard or URL-safe, padding optional) that decodes to
/// readable UTF-8 text.
#[must_use]
pub fn base64(text: &str) -> Option<String> {
    let t = text.trim();
    let body = t.trim_end_matches('=');
    let padded = body.len() != t.len();
    if body.len() < MIN_BASE64
        || (padded && !t.len().is_multiple_of(4))
        || body.len() % 4 == 1
        || !body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/-_".contains(&b))
    {
        return None;
    }
    let decoded = String::from_utf8(decode_base64(body)?).ok()?;
    let readable = !decoded.trim().is_empty()
        && decoded
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
    (readable && decoded != t).then_some(decoded)
}

/// Base64 decoding, any alphabet, no padding (a trailing `=` is ignored).
pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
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

/// Text with `%XX` escapes, decoded (`+` stays: it is a space only in
/// form data).
#[must_use]
pub fn url_decoded(text: &str) -> Option<String> {
    let t = text.trim();
    let out = percent_decode(t, false)?;
    (out != t).then_some(out)
}

fn percent_decode(text: &str, plus_is_space: bool) -> Option<String> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = text.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' if plus_is_space => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The query string of a URL as decoded `(key, value)` pairs, in order;
/// `None` without `?key=value`.
#[must_use]
pub fn query(text: &str) -> Option<(String, Vec<(String, String)>)> {
    let t = text.trim();
    if t.chars().any(char::is_whitespace) {
        return None;
    }
    let (base, rest) = t.split_once('?')?;
    let rest = rest.split_once('#').map_or(rest, |(q, _)| q);
    let pairs: Vec<(String, String)> = rest
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            Some((percent_decode(k, true)?, percent_decode(v, true)?))
        })
        .collect::<Option<_>>()?;
    rest.contains('=').then(|| (base.to_owned(), pairs))
}

/// What a UUID says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UuidInfo {
    /// The version (4 random, 7 time-ordered…).
    pub version: u8,
    /// When it was made, in Unix milliseconds (versions 1, 6 and 7).
    pub unix_ms: Option<i64>,
}

/// A UUID (`8-4-4-4-12` hex) and its version and time.
#[must_use]
pub fn uuid(text: &str) -> Option<UuidInfo> {
    let t = text.trim();
    let groups: Vec<&str> = t.split('-').collect();
    let sizes = groups.iter().map(|g| g.len()).collect::<Vec<_>>();
    if sizes != [8, 4, 4, 4, 12]
        || !groups
            .iter()
            .all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    let hex: String = groups.concat();
    let n = u128::from_str_radix(&hex, 16).ok()?;
    let version = u8::try_from((n >> 76) & 0xf).ok()?;
    let unix_ms = match version {
        7 => i64::try_from(n >> 80).ok(),
        1 => {
            let low = (n >> 96) & 0xffff_ffff;
            let mid = (n >> 80) & 0xffff;
            let high = (n >> 64) & 0x0fff;
            let ticks = i64::try_from((high << 48) | (mid << 32) | low).ok()?;
            Some((ticks - GREGORIAN_OFFSET) / 10_000)
        }
        6 => {
            let high = n >> 68;
            let low = (n >> 64) & 0x0fff;
            let ticks = i64::try_from((high << 12) | low).ok()?;
            Some((ticks - GREGORIAN_OFFSET) / 10_000)
        }
        _ => None,
    };
    Some(UuidInfo { version, unix_ms })
}

/// A Unix timestamp (10 digits in seconds or 13 in milliseconds) in a
/// plausible range, as seconds.
#[must_use]
pub fn timestamp(text: &str) -> Option<i64> {
    let t = text.trim();
    if !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = t.parse().ok()?;
    let secs = match t.len() {
        10 => n,
        13 => n / 1_000,
        _ => return None,
    };
    TIMESTAMP_RANGE.contains(&secs).then_some(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_so_quando_vira_texto() {
        assert_eq!(base64("aGVsbG8gd29ybGQ=").as_deref(), Some("hello world"));
        assert_eq!(base64("eyJhIjoxfQ").as_deref(), Some("{\"a\":1}"));
        assert_eq!(base64("dGVzdA=="), None, "curto demais");
        assert_eq!(base64("Configuration"), None);
        assert_eq!(base64("deadbeefcafe0000"), None, "vira binário");
        assert_eq!(base64("aGVsbG8=d29y"), None);
    }

    #[test]
    fn url_e_query() {
        assert_eq!(url_decoded("a%20b%3Fc+d").as_deref(), Some("a b?c+d"));
        assert_eq!(url_decoded("sem escape"), None);
        assert_eq!(url_decoded("%zz"), None);
        let (base, q) = query("https://x.io/p?q=a+b%26c&x&y=%C3%A9#top").unwrap();
        assert_eq!(base, "https://x.io/p");
        let want = [("q", "a b&c"), ("x", ""), ("y", "é")];
        let want: Vec<_> = want
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        assert_eq!(q, want);
        assert_eq!(query("https://x.io/p?flag"), None);
    }

    #[test]
    fn uuid_versao_e_data() {
        let v4 = uuid("f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
        assert_eq!(
            v4,
            UuidInfo {
                version: 4,
                unix_ms: None
            }
        );
        let v7 = uuid("0192b4d5-0a44-7cc3-8d55-4b52f2a6f8a1").unwrap();
        assert_eq!((v7.version, v7.unix_ms), (7, Some(1_729_610_713_668)));
        let v1 = uuid("C232AB00-9414-11EC-B3C8-9F6BDECED846").unwrap();
        assert_eq!(v1.version, 1);
        assert_eq!(v1.unix_ms, Some(1_645_557_742_000));
        assert_eq!(uuid("f47ac10b58cc4372a5670e02b2c3d479"), None);
    }

    #[test]
    fn timestamp_em_faixa_plausivel() {
        assert_eq!(timestamp("1797676452"), Some(1_797_676_452));
        assert_eq!(timestamp("1797676452123"), Some(1_797_676_452));
        assert_eq!(timestamp("0123456789"), None);
        assert_eq!(timestamp("123456"), None);
    }
}
