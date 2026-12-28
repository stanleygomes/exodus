//! Modelo e effort, lidos e escritos no próprio comando da pessoa (como no
//! Sinai): o comando é o único lugar onde a escolha mora, então vale também
//! para as rotinas.

use super::command::{agent_at, base_name, words};

/// Como cada agente recebe o effort.
enum Effort {
    /// Opção própria.
    Flag(&'static str),
    /// Chave das configurações dele, com `-c chave=valor`.
    Key(&'static str),
    /// Não tem.
    None,
}

struct Tool {
    program: &'static str,
    model: &'static [&'static str],
    effort: Effort,
}

// no-i18n: opções de outros programas
const TOOLS: [Tool; 3] = [
    Tool {
        program: "claude",
        model: &["--model"],
        effort: Effort::Flag("--effort"),
    },
    Tool {
        program: "codex",
        model: &["--model", "-m"],
        effort: Effort::Key("model_reasoning_effort"),
    },
    Tool {
        program: "gemini",
        model: &["--model", "-m"],
        effort: Effort::None,
    },
];

/// Os efforts do Claude (iguais para todo modelo).
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// A escolha; nada é o padrão do agente.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tune {
    /// O modelo, como o agente chama.
    pub model: Option<String>,
    /// Quanto ele pensa antes de responder.
    pub effort: Option<String>,
}

impl Tune {
    /// A escolha no texto de um comando. `None` quando o agente não é
    /// conhecido.
    #[must_use]
    pub fn read(command: &str) -> Option<Self> {
        let words = words(command).ok()?;
        let at = agent_at(&words)?;
        Some(split(tool(&words[at])?, &words[at + 1..]).0)
    }

    /// O mesmo comando com esta escolha no lugar da que tinha.
    #[must_use]
    pub fn write(&self, command: &str) -> Option<String> {
        let words = words(command).ok()?;
        let at = agent_at(&words)?;
        let tool = tool(&words[at])?;
        let mut out = words[..=at].to_vec();
        out.extend(split(tool, &words[at + 1..]).1);
        if let Some(model) = &self.model {
            let flag = tool.model.first().copied().unwrap_or_default();
            out.extend([flag.to_owned(), model.clone()]);
        }
        match (&self.effort, &tool.effort) {
            (Some(e), Effort::Flag(flag)) => out.extend([(*flag).to_owned(), e.clone()]),
            (Some(e), Effort::Key(key)) => out.extend(["-c".to_owned(), format!("{key}={e}")]),
            _ => {}
        }
        let quoted: Vec<String> = out.iter().map(|w| quote(w)).collect();
        Some(quoted.join(" "))
    }

    /// O agente do comando aceita effort?
    #[must_use]
    pub fn has_effort(command: &str) -> bool {
        let words = words(command).unwrap_or_default();
        let tool = agent_at(&words).and_then(|at| tool(&words[at]));
        tool.is_some_and(|t| !matches!(t.effort, Effort::None))
    }
}

fn tool(name: &str) -> Option<&'static Tool> {
    let name = base_name(std::path::Path::new(name));
    TOOLS.iter().find(|t| t.program == name)
}

/// A escolha e os argumentos sem ela.
fn split(tool: &Tool, args: &[String]) -> (Tune, Vec<String>) {
    let (mut tune, mut rest) = (Tune::default(), Vec::new());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with('-') => (name, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        let mut value = || inline.clone().or_else(|| args.next().cloned());
        let flag = matches!(tool.effort, Effort::Flag(f) if f == name);
        if tool.model.contains(&name) {
            tune.model = value();
        } else if flag {
            tune.effort = value();
        } else if let (Effort::Key(key), "-c" | "--config") = (&tool.effort, name) {
            let value = value().unwrap_or_default();
            match value.split_once('=') {
                Some((k, v)) if k == *key => tune.effort = Some(plain(v)),
                Some(("model", v)) => tune.model = Some(plain(v)),
                _ => rest.extend([name.to_owned(), value]),
            }
        } else {
            rest.push(arg.clone());
        }
    }
    (tune, rest)
}

fn plain(value: &str) -> String {
    value.trim_matches(['"', '\'']).to_owned()
}

/// A palavra como [`words`] lê de volta.
fn quote(word: &str) -> String {
    let safe = |c: char| !c.is_whitespace() && !matches!(c, '"' | '\'' | '\\');
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else if word.contains('\'') {
        format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{word}'")
    }
}

/// Os modelos do Claude: os apelidos, sempre o mais novo de cada família.
pub const CLAUDE_MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// `opus` como "Opus", `claude-opus-5-6` como "Opus 5.6"; o resto fica
/// como está.
#[must_use]
pub fn pretty(id: &str) -> String {
    let short = id.strip_prefix("claude-");
    if short.is_none() && !CLAUDE_MODELS.contains(&id) {
        return id.to_owned();
    }
    let mut parts = short.unwrap_or(id).split('-');
    let family = parts.next().unwrap_or_default();
    let mut letters = family.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let name = first.unwrap_or_default() + letters.as_str();
    let version: Vec<&str> = parts.filter(|p| p.len() < 8).collect();
    if version.is_empty() {
        name
    } else {
        format!("{name} {}", version.join("."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_e_escreve_no_comando() {
        let t = Tune::read("claude --model opus --effort high --verbose").unwrap();
        assert_eq!(t.model.as_deref(), Some("opus"));
        assert_eq!(t.effort.as_deref(), Some("high"));
        let none = Tune::default().write("claude --model opus --verbose");
        assert_eq!(none.as_deref(), Some("claude --verbose"));
        let codex = Tune {
            model: Some("gpt-5".into()),
            effort: Some("low".into()),
        };
        assert_eq!(
            codex.write("codex").as_deref(),
            Some("codex --model gpt-5 -c model_reasoning_effort=low")
        );
        let back = Tune::read("codex -c model_reasoning_effort=low -m x").unwrap();
        assert_eq!(back.effort.as_deref(), Some("low"));
        assert_eq!(back.model.as_deref(), Some("x"));
        assert!(Tune::read("vim").is_none());
        assert!(!Tune::has_effort("gemini"));
        assert!(Tune::has_effort("claude"));
        let wrapped = Tune {
            model: Some("sonnet".into()),
            effort: None,
        };
        assert_eq!(
            wrapped.write("mia launch claude --model opus").as_deref(),
            Some("mia launch claude --model sonnet")
        );
        assert!(Tune::has_effort("mia launch claude"));
    }

    #[test]
    fn nome_bonito() {
        assert_eq!(pretty("opus"), "Opus");
        assert_eq!(pretty("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(pretty("gpt-5"), "gpt-5");
    }
}
