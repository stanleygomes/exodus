//! O comando do Moses (`[moses] command`, ex.: `claude --model opus`) e
//! como cada agente conhecido abre: com a primeira mensagem na conversa
//! (terminal) ou sem tela, para as rotinas.

use std::path::Path;

use super::MosesError;

/// Como um agente conhecido recebe cada coisa.
pub(super) struct Tool {
    /// O programa.
    pub(super) program: &'static str,
    /// A opção que pula as permissões.
    skip: &'static str,
    /// Antes da primeira mensagem, na conversa (`None` = é o argumento).
    hello: Option<&'static str>,
    /// Sem tela: antes dos argumentos (subcomando) e antes do pedido.
    batch: (&'static [&'static str], &'static [&'static str]),
}

// no-i18n: opções de outros programas
pub(super) const TOOLS: [Tool; 3] = [
    Tool {
        program: "claude",
        skip: "--dangerously-skip-permissions",
        hello: None,
        batch: (&[], &["-p"]),
    },
    Tool {
        program: "codex",
        skip: "--dangerously-bypass-approvals-and-sandbox",
        hello: None,
        batch: (&["exec"], &[]),
    },
    Tool {
        program: "gemini",
        skip: "--yolo",
        hello: Some("-i"),
        batch: (&[], &["-p"]),
    },
];

/// Os agentes que o Moses sabe abrir, na ordem da tela.
pub fn known() -> impl Iterator<Item = &'static str> {
    TOOLS.iter().map(|t| t.program)
}

/// Onde está o agente nas palavras do comando: a primeira cujo nome é de
/// um agente conhecido. O que vem antes é um wrapper
/// (`mia launch claude …`).
pub(super) fn agent_at(words: &[String]) -> Option<usize> {
    words
        .iter()
        .position(|w| TOOLS.iter().any(|t| t.program == base_name(Path::new(w))))
}

/// O comando da pessoa, já separado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MosesCommand {
    /// O que vem antes do agente (`mia launch`), ou nada.
    pub wrapper: Vec<String>,
    /// O agente (`claude`, ou um caminho).
    pub program: String,
    /// O resto, como foi escrito.
    pub args: Vec<String>,
}

impl MosesCommand {
    /// Lê o texto do config.
    ///
    /// # Errors
    /// Vazio ([`MosesError::NotConfigured`]), aspas sem fechar ou agente que
    /// o Moses não sabe abrir.
    pub fn parse(text: &str) -> Result<Self, MosesError> {
        let words = words(text)?;
        let first = words.first().ok_or(MosesError::NotConfigured)?;
        let Some(at) = agent_at(&words) else {
            return Err(MosesError::UnknownAgent(base_name(Path::new(first))));
        };
        Ok(Self {
            wrapper: words[..at].to_vec(),
            program: words[at].clone(),
            args: words[at + 1..].to_vec(),
        })
    }

    /// O nome do programa, sem a pasta.
    #[must_use]
    pub fn name(&self) -> String {
        base_name(Path::new(&self.program))
    }

    /// Quem abre o Moses, para mostrar: o wrapper, se tem (`mia`), senão o
    /// agente (`claude`).
    #[must_use]
    pub fn launcher(&self) -> String {
        self.wrapper
            .first()
            .map_or_else(|| self.name(), |w| base_name(Path::new(w)))
    }

    pub(super) fn tool(&self) -> Option<&'static Tool> {
        let name = self.name();
        TOOLS.iter().find(|t| t.program == name)
    }

    fn base(&self, skip: bool) -> Vec<String> {
        let mut out = self.args.clone();
        if let Some(tool) = self.tool().filter(|_| skip)
            && !out.iter().any(|a| a == tool.skip)
        {
            out.push(tool.skip.to_owned());
        }
        out
    }

    /// O wrapper e o agente: o começo de toda linha que roda.
    fn head(&self) -> Vec<String> {
        let mut words = self.wrapper.clone();
        words.push(self.program.clone());
        words
    }

    /// Pergunta a versão ao agente (pelo wrapper, se tem): o "Testar".
    #[must_use]
    pub fn version(&self) -> Vec<String> {
        let mut words = self.head();
        words.push("--version".to_owned()); // no-i18n: opção
        words
    }

    /// A conversa no terminal, já com a primeira mensagem: a linha para
    /// digitar no shell.
    #[must_use]
    pub fn interactive(&self, skip: bool, hello: &str) -> String {
        let mut words = self.head();
        words.extend(self.base(skip));
        if let Some(flag) = self.tool().and_then(|t| t.hello) {
            words.push(flag.to_owned());
        }
        words.push(hello.to_owned());
        shell_line(&words)
    }

    /// Sem tela (rotina): o programa e os argumentos.
    #[must_use]
    pub fn batch(&self, skip: bool, prompt: &str) -> Vec<String> {
        let (before, flag) = self.tool().map_or((&[][..], &[][..]), |t| t.batch);
        let mut words = self.head();
        words.extend(before.iter().map(|w| (*w).to_owned()));
        words.extend(self.base(skip));
        words.extend(flag.iter().map(|w| (*w).to_owned()));
        words.push(prompt.to_owned());
        words
    }
}

/// O nome do arquivo de um caminho.
pub(super) fn base_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Separa por espaço, respeitando `'…'`, `"…"` e `\`. Nada é expandido.
///
/// # Errors
/// Aspas que não fecham.
pub fn words(text: &str) -> Result<Vec<String>, MosesError> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => out.extend(word.take()),
            _ => {
                let c = if c == '\\' && quote != Some('\'') {
                    chars.next().unwrap_or(c)
                } else {
                    c
                };
                word.get_or_insert_default().push(c);
            }
        }
    }
    if quote.is_some() {
        return Err(MosesError::Quote);
    }
    out.extend(word);
    Ok(out)
}

/// As palavras como uma linha de shell POSIX (aspas simples onde precisa).
#[must_use]
pub fn shell_line(words: &[String]) -> String {
    let quote = |w: &String| {
        let safe = |c: char| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c);
        if !w.is_empty() && w.chars().all(safe) {
            w.clone()
        } else {
            format!("'{}'", w.replace('\'', r"'\''"))
        }
    };
    words.iter().map(quote).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_aceita_agente_conhecido() {
        assert!(matches!(
            MosesCommand::parse("  "),
            Err(MosesError::NotConfigured)
        ));
        assert!(matches!(
            MosesCommand::parse("vim"),
            Err(MosesError::UnknownAgent(_))
        ));
        assert!(matches!(
            MosesCommand::parse("claude 'x"),
            Err(MosesError::Quote)
        ));
        let c = MosesCommand::parse("/usr/bin/claude --model opus").unwrap();
        assert_eq!(c.name(), "claude");
    }

    #[test]
    fn agente_atras_de_wrapper() {
        let c = MosesCommand::parse("mia launch claude --model opus").unwrap();
        assert_eq!(c.name(), "claude");
        assert_eq!(c.wrapper, ["mia", "launch"]);
        assert_eq!(c.launcher(), "mia");
        let plain = MosesCommand::parse("/usr/bin/codex").unwrap();
        assert_eq!(plain.launcher(), "codex");
        assert_eq!(
            c.interactive(false, "oi"),
            "mia launch claude --model opus oi"
        );
        assert_eq!(
            c.batch(false, "faz"),
            ["mia", "launch", "claude", "--model", "opus", "-p", "faz"]
        );
        assert_eq!(c.version(), ["mia", "launch", "claude", "--version"]);
        assert!(matches!(
            MosesCommand::parse("mia launch vim"),
            Err(MosesError::UnknownAgent(a)) if a == "mia"
        ));
    }

    #[test]
    fn conversa_leva_a_primeira_mensagem_e_o_pular() {
        let c = MosesCommand::parse("claude --model opus").unwrap();
        assert_eq!(
            c.interactive(true, "Olá, é o Moses"),
            "claude --model opus --dangerously-skip-permissions 'Olá, é o Moses'"
        );
        let g = MosesCommand::parse("gemini").unwrap();
        assert_eq!(g.interactive(false, "it's me"), r"gemini -i 'it'\''s me'");
    }

    #[test]
    fn sem_tela_cada_um_do_seu_jeito() {
        let c = MosesCommand::parse("claude").unwrap();
        assert_eq!(c.batch(false, "faz"), ["claude", "-p", "faz"]);
        let x = MosesCommand::parse("codex -m gpt-5").unwrap();
        assert_eq!(
            x.batch(true, "faz"),
            [
                "codex",
                "exec",
                "-m",
                "gpt-5",
                "--dangerously-bypass-approvals-and-sandbox",
                "faz"
            ]
        );
    }
}
