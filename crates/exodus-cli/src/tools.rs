//! As ferramentas que rodam no próprio comando, sem janela: as mesmas do
//! menu da seleção e do botão Formatar (`exodus_core::format`).

use std::time::{SystemTime, UNIX_EPOCH};

use exodus_core::format::{self, FormatError, Lang, json as json_fmt, jwt, peek};
use serde_json::{Map, Value, json};

/// Por que uma ferramenta não deu resultado.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToolError {
    /// Não deu para saber a linguagem (sem extensão nem `--lang`).
    #[error("unknown language")]
    NoLang,
    /// `--lang` com uma linguagem sem formatador.
    #[error("no formatter for {0}")]
    BadLang(String),
    /// `--minify` numa linguagem que não compacta.
    #[error("only JSON minifies")]
    NoMinify,
    /// O texto tem erro de sintaxe.
    #[error(transparent)]
    Format(#[from] FormatError),
    /// Não é um JWT legível.
    #[error(transparent)]
    Jwt(#[from] jwt::JwtError),
}

/// A linguagem: `--lang` (nome ou extensão), senão a extensão do arquivo,
/// senão JSON se o texto começa como JSON.
pub fn pick_lang(lang: Option<&str>, ext: Option<&str>, text: &str) -> Result<Lang, ToolError> {
    if let Some(name) = lang {
        return Lang::of_extension(name).ok_or_else(|| ToolError::BadLang(name.to_owned()));
    }
    if let Some(lang) = ext.and_then(Lang::of_extension) {
        return Ok(lang);
    }
    // Começa como JSON: é JSON, mesmo quebrado (o erro diz onde).
    if text.trim_start().starts_with(['{', '[']) {
        return Ok(Lang::Json);
    }
    Err(ToolError::NoLang)
}

/// Formata (ou compacta) o texto, com `\n` no fim.
pub fn format_text(lang: Lang, text: &str, minify: bool) -> Result<String, ToolError> {
    if minify && !lang.minifies() {
        return Err(ToolError::NoMinify);
    }
    let mut out = if minify {
        format::minify(lang, text)?
    } else {
        format::pretty(lang, text)?
    };
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Agora, em segundos Unix.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `{header, payload, times: {exp: …}, expired}`; `expired` é `null` sem
/// `exp`. A assinatura não é conferida.
pub fn jwt_json(token: &str) -> Result<Value, ToolError> {
    let t = jwt::decode(token)?;
    let mut parts: Value = serde_json::from_str(&t.pretty).map_err(|_| jwt::JwtError::Part)?;
    let times: Map<String, Value> = t
        .times
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect();
    let expired = t.expires().map(|exp| exp <= now());
    if let Value::Object(obj) = &mut parts {
        obj.insert("times".into(), Value::Object(times));
        obj.insert("expired".into(), json!(expired));
        obj.insert("verified".into(), json!(false));
    }
    Ok(parts)
}

/// Tudo o que o texto pode ser, do mais específico ao mais geral.
#[must_use]
pub fn peek_json(text: &str) -> Vec<Value> {
    let t = text.trim();
    let mut out = Vec::new();
    if let Ok(v) = jwt_json(t) {
        out.push(json!({ "kind": "jwt", "jwt": v }));
    }
    if json_fmt::looks_like(t) && json_fmt::minify(t).is_ok() {
        out.push(json!({ "kind": "json" }));
    }
    if let Some(info) = peek::uuid(t) {
        out.push(json!({ "kind": "uuid", "version": info.version, "unix_ms": info.unix_ms }));
    }
    if let Some(secs) = peek::timestamp(t) {
        let ms = t.len() == 13;
        out.push(json!({ "kind": "timestamp", "unix": secs, "milliseconds": ms }));
    }
    if let Some(text) = peek::base64(t) {
        out.push(json!({ "kind": "base64", "decoded": text }));
    }
    if let Some((base, pairs)) = peek::query(t) {
        let params: Map<String, Value> = pairs.into_iter().map(|(k, v)| (k, json!(v))).collect();
        out.push(json!({ "kind": "url_params", "base": base, "params": params }));
    }
    if let Some(text) = peek::url_decoded(t) {
        out.push(json!({ "kind": "url_encoded", "decoded": text }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linguagem_pelo_nome_extensao_ou_texto() {
        assert_eq!(pick_lang(Some("yml"), Some("json"), ""), Ok(Lang::Yaml));
        assert_eq!(pick_lang(None, Some("css"), ""), Ok(Lang::Css));
        assert_eq!(pick_lang(None, None, " {\"a\":1}"), Ok(Lang::Json));
        assert_eq!(pick_lang(None, Some("txt"), "oi"), Err(ToolError::NoLang));
        assert!(matches!(
            pick_lang(Some("cobol"), None, ""),
            Err(ToolError::BadLang(_))
        ));
    }

    #[test]
    fn formata_e_compacta() {
        let out = format_text(Lang::Json, r#"{"a":[1,2]}"#, false).unwrap();
        assert_eq!(out, "{\n  \"a\": [\n    1,\n    2\n  ]\n}\n");
        assert_eq!(
            format_text(Lang::Json, "{ \"a\" : 1 }", true).unwrap(),
            "{\"a\":1}\n"
        );
        assert_eq!(
            format_text(Lang::Css, "a{}", true),
            Err(ToolError::NoMinify)
        );
        assert!(matches!(
            format_text(Lang::Json, "{", false),
            Err(ToolError::Format(_))
        ));
    }

    #[test]
    fn jwt_com_tempos_e_peek() {
        // {"alg":"HS256"} . {"sub":"1","exp":1}
        let token = ["eyJhbGciOiJIUzI1NiJ9", "eyJzdWIiOiIxIiwiZXhwIjoxfQ", "sig"].join(".");
        let v = jwt_json(&token).unwrap();
        assert_eq!(v["payload"]["sub"], json!("1"));
        assert_eq!(v["times"]["exp"], json!(1));
        assert_eq!(v["expired"], json!(true));
        assert_eq!(peek_json(&token)[0]["kind"], json!("jwt"));
        let kinds =
            |t: &str| -> Vec<Value> { peek_json(t).iter().map(|v| v["kind"].clone()).collect() };
        assert_eq!(kinds("aGVsbG8gd29ybGQ="), vec![json!("base64")]);
        assert_eq!(kinds("1766139240"), vec![json!("timestamp")]);
        assert!(kinds("só texto").is_empty());
    }
}
