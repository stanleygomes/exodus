//! Dados decodificados em texto para gente ler: o JWT com a expiração e
//! o horário de cada claim, igual no cartão e no `exodus jwt`.

use exodus_core::format::jwt;

/// O JWT legível (cartão e `exodus jwt`): status de expiração no topo e a data ao lado de cada
/// claim de tempo.
pub fn jwt_text(token: &jwt::Jwt, now: i64) -> String {
    let status = match token.expires() {
        Some(exp) if exp > now => t!(
            "jwt.expires",
            when = crate::git_panel::history::from_now(exp, now)
        ),
        Some(exp) => t!(
            "jwt.expired",
            when = crate::git_panel::history::relative(exp, now)
        ),
        None => t!("jwt.no_exp").to_owned(),
    };
    let mut out = format!("// JWT · {status}\n// {}\n", t!("jwt.unverified")); // no-i18n: só o rótulo
    for line in token.pretty.lines() {
        out.push_str(line);
        if let Some(note) = time_note(line, &token.times, now) {
            out.push_str(" // ");
            out.push_str(&note);
        }
        out.push('\n');
    }
    out
}

/// A data e o "há/em" de uma linha `    "exp": 1797000000,` do payload.
fn time_note(line: &str, times: &[(&str, i64)], now: i64) -> Option<String> {
    let (_, secs) = times
        .iter()
        .find(|(k, _)| line.starts_with(&format!("    \"{k}\": ")))?; // no-i18n: chave JSON
    let date = crate::git_panel::history::local_time(*secs)?;
    Some(format!(
        "{date} · {}",
        crate::git_panel::history::from_now(*secs, now)
    ))
}
