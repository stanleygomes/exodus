//! A saída para gente de `tabs`, `agents` e `events` (com `--json` sai o
//! JSON do app como veio).

use serde_json::Value;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// O estado do agente em palavras ("trabalhando").
fn phase(state: &str) -> String {
    match state {
        "working" => t!("agent.phase.working"),
        "blocked" => t!("agent.phase.blocked"),
        "done" => t!("agent.phase.done"),
        "error" => t!("agent.phase.error"),
        _ => t!("agent.phase.idle"),
    }
    .to_owned()
}

/// `tabs`: host, sessões e abas com os IDs que o `rex` aceita; `›` marca
/// a aba na tela.
pub(super) fn tabs(v: &Value) -> String {
    let mut out = String::new();
    for h in v["hosts"].as_array().into_iter().flatten() {
        out.push_str(&format!("{} ({})\n", s(h, "label"), s(h, "status"))); // no-i18n: formato
        for sess in h["sessions"].as_array().into_iter().flatten() {
            out.push_str(&format!("  {}  {}\n", s(sess, "label"), s(sess, "id"))); // no-i18n: formato
            for t in sess["tabs"].as_array().into_iter().flatten() {
                let mark = if t["active"].as_bool() == Some(true) {
                    '›'
                } else {
                    ' '
                };
                let agent = t["agent"].as_str().map(phase).unwrap_or_default();
                let line = format!("    {mark} {}  {}  {agent}", s(t, "name"), s(t, "id")); // no-i18n: formato
                out.push_str(line.trim_end());
                out.push('\n');
            }
        }
    }
    out
}

/// `agents`: um por linha.
pub(super) fn agents(v: &Value) -> String {
    let list = v.as_array().map(Vec::as_slice).unwrap_or_default();
    if list.is_empty() {
        return t!("cli.no_agents").to_owned();
    }
    let lines: Vec<String> = list
        .iter()
        .map(|a| {
            let place = format!("{} · {}", s(a, "name"), s(a, "session_label")); // no-i18n: formato
            format!("{:<12} {place}  {}", phase(s(a, "agent")), s(a, "tab")) // no-i18n: formato
        })
        .collect();
    lines.join("\n")
}

/// Um evento em uma linha.
pub(super) fn event(v: &Value) -> String {
    match s(v, "event") {
        "agent" => {
            let after = v["state"].as_str().map_or_else(|| phase(""), phase);
            match v["previous"].as_str() {
                Some(before) => format!("{}: {} → {after}", s(v, "name"), phase(before)), // no-i18n: formato
                None => format!("{}: {after}", s(v, "name")), // no-i18n: formato
            }
        }
        "focus" => format!("→ {}", s(v, "name")), // no-i18n: formato
        _ => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn arvore_das_abas_marca_a_ativa() {
        let v = json!({"hosts": [{"label": "pc", "status": "online", "sessions": [
            {"label": "dev", "id": "session:1", "tabs": [
                {"name": "vim", "id": "window:1", "active": true, "agent": null},
                {"name": "claude", "id": "window:2", "active": false, "agent": "working"},
            ]},
        ]}]});
        let text = tabs(&v);
        assert!(text.contains("pc (online)"));
        assert!(text.contains("› vim  window:1\n"));
        assert!(text.contains("  claude  window:2  "));
    }

    #[test]
    fn evento_de_agente_em_uma_linha() {
        let v =
            json!({"event": "agent", "name": "claude", "previous": "working", "state": "blocked"});
        assert!(event(&v).starts_with("claude: "));
        assert!(event(&v).contains(" → "));
        let first =
            json!({"event": "agent", "name": "claude", "previous": null, "state": "working"});
        assert!(!event(&first).contains('→'));
        assert_eq!(event(&json!({"event": "focus", "name": "vim"})), "→ vim");
    }
}
