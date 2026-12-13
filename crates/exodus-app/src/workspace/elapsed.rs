//! Textos de tempo da linha da aba: "45 s", "12 min", "1 h 05", "há 4 min".

/// Duração curta: "45 s", "12 min", "1 h 05".
#[must_use]
pub fn short(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h {:02}", s / 3600, (s % 3600) / 60),
    }
}

/// Há quanto tempo: "agora", "há 4 min", "há 1 h 05".
#[must_use]
pub fn ago(ms: i64) -> String {
    if ms < 60_000 {
        "agora".to_owned()
    } else {
        format!("há {}", short(ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos() {
        assert_eq!(short(-5), "0 s");
        assert_eq!(short(45_900), "45 s");
        assert_eq!(short(12 * 60_000 + 59_000), "12 min");
        assert_eq!(short(65 * 60_000), "1 h 05");
        assert_eq!(ago(30_000), "agora");
        assert_eq!(ago(4 * 60_000), "há 4 min");
    }
}
