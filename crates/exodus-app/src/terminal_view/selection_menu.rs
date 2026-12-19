//! O menu do texto selecionado no terminal (dono, 2026-12-19: as dev
//! tools do Solomon como "ler o que a saída mostra"). Só aparece o que o
//! texto é de fato: JSON/XML para formatar, JWT, Base64, URL com escapes
//! ou parâmetros, UUID e timestamp. O que é curto vem no próprio rótulo
//! (clicar copia); o que é grande ou JSON abre no cartão.

use exodus_core::format::{Lang, json, jwt, peek, pretty};
use gpui::SharedString;

use super::path_hover::{Act, Entry, PathEvent};
use crate::git_panel::history::{from_now, local_time, now};

/// Tamanho máximo da prévia no rótulo.
const PREVIEW: usize = 32;

/// As linhas do menu da seleção: o que a entende e, por último, copiar.
pub(super) fn entries(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(e) = format_entry(text) {
        out.push(e);
    }
    if jwt::decode(text).is_ok() {
        let label = t!("terminal.selection.decode_jwt").into();
        out.push((
            "sel-jwt",
            label,
            emit(PathEvent::DecodeJwt(text.to_owned())),
        ));
    }
    out.extend(time_entries(text));
    out.extend(decode_entries(text));
    let copy = t!("terminal.selection.copy").into();
    out.push(("sel-copy", copy, Act::Copy(text.to_owned())));
    out
}

fn emit(ev: PathEvent) -> Act {
    Act::Emit(ev)
}

/// JSON ou XML que formata sem erro (YAML não: quase todo texto é YAML
/// válido).
fn format_entry(text: &str) -> Option<Entry> {
    let t = text.trim();
    let (lang, label) = if json::looks_like(t) {
        (Lang::Json, t!("terminal.selection.format_json"))
    } else if t.starts_with('<') && t.ends_with('>') {
        (Lang::Xml, t!("terminal.selection.format_xml"))
    } else {
        return None;
    };
    pretty(lang, t).ok()?;
    let ev = PathEvent::Format(lang, text.to_owned());
    Some(("sel-format", label.into(), emit(ev)))
}

/// UUID (versão e, se tiver, quando foi criado) e timestamp Unix.
fn time_entries(text: &str) -> Option<Entry> {
    if let Some(info) = peek::uuid(text) {
        let version = info.version;
        let Some((date, when)) = info.unix_ms.and_then(|ms| dated(ms / 1_000)) else {
            let label = t!("terminal.selection.uuid", version = version);
            return Some((
                "sel-uuid",
                label.into(),
                Act::Copy(text.trim().to_lowercase()),
            ));
        };
        let label = t!(
            "terminal.selection.uuid_time",
            version = version,
            date = date,
            when = when
        );
        return Some(("sel-uuid", label.into(), Act::Copy(date)));
    }
    let (date, when) = dated(peek::timestamp(text)?)?;
    let label = t!("terminal.selection.timestamp", date = date, when = when);
    Some(("sel-time", label.into(), Act::Copy(date)))
}

/// `("2026-12-19 07:34", "há 2 h")`.
fn dated(secs: i64) -> Option<(String, String)> {
    Some((local_time(secs)?, from_now(secs, now())))
}

/// Base64, URL com escapes e parâmetros da URL.
fn decode_entries(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(decoded) = peek::base64(text) {
        let label = t!("terminal.selection.base64", text = preview(&decoded));
        out.push(("sel-b64", label.into(), open_or_copy(decoded)));
        return out;
    }
    out.extend(url_entries(text));
    out
}

/// URL com escapes (decodificada) e com parâmetros (lista no cartão);
/// vale também para o menu do link.
pub(super) fn url_entries(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(decoded) = peek::url_decoded(text) {
        let label = t!("terminal.selection.url", text = preview(&decoded));
        out.push(("sel-url", label.into(), Act::Copy(decoded)));
    }
    if let Some((base, pairs)) = peek::query(text) {
        let label = tp!("terminal.selection.query", pairs.len());
        let ev = PathEvent::Format(Lang::Json, query_json(&base, &pairs));
        out.push(("sel-query", label.into(), emit(ev)));
    }
    out
}

/// JSON decodificado abre formatado no cartão; o resto vai para a área de
/// transferência.
fn open_or_copy(decoded: String) -> Act {
    let t = decoded.trim();
    if json::looks_like(t) && pretty(Lang::Json, t).is_ok() {
        emit(PathEvent::Format(Lang::Json, decoded))
    } else {
        Act::Copy(decoded)
    }
}

/// `{"url": …, "params": {…}}` (chave repetida fica repetida, na ordem).
fn query_json(base: &str, pairs: &[(String, String)]) -> String {
    let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let params: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{}:{}", quote(k), quote(v)))
        .collect();
    format!(
        "{{\"url\":{},\"params\":{{{}}}}}", // no-i18n: JSON
        quote(base),
        params.join(",")
    )
}

/// A primeira linha, cortada em [`PREVIEW`] caracteres.
fn preview(text: &str) -> SharedString {
    let line = text.trim().lines().next().unwrap_or_default();
    if line.chars().count() > PREVIEW {
        let cut: String = line.chars().take(PREVIEW).collect();
        format!("{cut}…").into()
    } else {
        line.to_owned().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> Vec<&'static str> {
        entries(text).into_iter().map(|(id, ..)| id).collect()
    }

    #[test]
    fn cada_formato_ganha_sua_linha() {
        assert_eq!(ids("palavra"), ["sel-copy"]);
        assert_eq!(ids("aGVsbG8gd29ybGQ="), ["sel-b64", "sel-copy"]);
        assert_eq!(ids("a%20b%20c"), ["sel-url", "sel-copy"]);
        assert_eq!(
            ids("https://x.io/?a=1&b=%20"),
            ["sel-url", "sel-query", "sel-copy"]
        );
        assert_eq!(ids("1797676452"), ["sel-time", "sel-copy"]);
        assert_eq!(
            ids("f47ac10b-58cc-4372-a567-0e02b2c3d479"),
            ["sel-uuid", "sel-copy"]
        );
        assert_eq!(ids("{\"a\":1}"), ["sel-format", "sel-copy"]);
    }

    #[test]
    fn base64_de_json_abre_no_cartao_e_query_vira_json() {
        let Some((_, _, Act::Emit(PathEvent::Format(Lang::Json, _)))) =
            decode_entries("eyJhIjoxfQ==").into_iter().next()
        else {
            panic!("base64 de JSON devia abrir formatado");
        };
        let j = query_json("https://x", &[("a".into(), "\"".into())]);
        assert_eq!(j, r#"{"url":"https://x","params":{"a":"\""}}"#);
        assert_eq!(preview(&"x".repeat(40)).chars().count(), PREVIEW + 1);
    }
}
