//! Rascunhos que o Exodus cria para abrir no cartão (dono, 2026-12-19): o
//! JSON ou XML selecionado no terminal, formatado, e o JWT decodificado. Ficam na pasta de cache
//! (`~/.cache/exodus/scratch`), com nome pela hora: dá para salvar,
//! editar e comparar como qualquer arquivo.

use std::path::PathBuf;

use exodus_core::format::{self, Lang, jwt};
use gpui::{Context, Window};

use super::Root;

impl Root {
    /// Formata a seleção e abre num rascunho no cartão ao lado dos
    /// terminais.
    pub(super) fn open_formatted(
        &mut self,
        lang: Lang,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(pretty) = format::pretty(lang, text.trim()) else {
            return;
        };
        let ext = if lang == Lang::Xml { "xml" } else { "json" }; // no-i18n: extensão
        match write_scratch("selection", ext, &pretty) {
            Ok(path) => self.open_file_card(path, None, window, cx),
            Err(e) => tracing::warn!(error = %e, "rascunho formatado não gravou"),
        }
    }
}

impl Root {
    /// Decodifica o JWT e abre header e claims num rascunho no cartão.
    pub(super) fn open_jwt(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(token) = jwt::decode(text) else {
            return;
        };
        let now = crate::git_panel::history::now();
        match write_scratch("jwt", "jsonc", &jwt_text(&token, now)) {
            Ok(path) => self.open_file_card(path, None, window, cx),
            Err(e) => tracing::warn!(error = %e, "rascunho do JWT não gravou"),
        }
    }
}

/// O JWT legível: status de expiração no topo e a data ao lado de cada
/// claim de tempo.
fn jwt_text(token: &jwt::Jwt, now: i64) -> String {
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
    let date = jiff::Timestamp::from_second(*secs)
        .ok()?
        .to_zoned(jiff::tz::TimeZone::system())
        .strftime("%Y-%m-%d %H:%M") // no-i18n: formato de data
        .to_string();
    Some(format!(
        "{date} · {}",
        crate::git_panel::history::from_now(*secs, now)
    ))
}

/// Grava `text` num rascunho novo `{name}-{hora}.{ext}`.
fn write_scratch(name: &str, ext: &str, text: &str) -> std::io::Result<PathBuf> {
    let paths = exodus_core::config::Paths::from_env().map_err(std::io::Error::other)?;
    let dir = paths.cache_dir().join("scratch");
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = dir.join(format!("{name}-{stamp}.{ext}")); // no-i18n: nome de arquivo
    std::fs::write(&path, text)?;
    Ok(path)
}
