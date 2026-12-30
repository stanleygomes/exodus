//! A pasta do Moses (`~/.config/exodus/moses/`): a casa dele e o cwd fixo
//! do agente. `SOUL.md` e `MEMORY.md` são dele (só nascem aqui); o
//! `AGENTS.md` (e os `CLAUDE.md`/`GEMINI.md` que apontam para ele) o Exodus
//! reescreve a cada abertura, com os comandos das rotinas.

use std::path::{Path, PathBuf};

use super::MosesError;
use crate::config::Paths;

const AGENTS: &str = include_str!("agents.md");
const SOUL: &str = include_str!("soul.md");
const MEMORY: &str = include_str!("memory.md");
/// Os arquivos que só apontam para o `AGENTS.md` (cada agente lê o seu).
const POINTERS: [&str; 2] = ["CLAUDE.md", "GEMINI.md"];

/// A pasta do Moses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    dir: PathBuf,
}

impl Home {
    /// A pasta padrão: `~/.config/exodus/moses/`.
    #[must_use]
    pub fn new(paths: &Paths) -> Self {
        Self::at(paths.config_dir().join("moses"))
    }

    /// Numa pasta dada (testes).
    #[must_use]
    pub const fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// A pasta.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Quem ele é.
    #[must_use]
    pub fn soul(&self) -> PathBuf {
        self.dir.join("SOUL.md")
    }

    /// A memória.
    #[must_use]
    pub fn memory(&self) -> PathBuf {
        self.dir.join("MEMORY.md")
    }

    /// Os assuntos em aberto: as linhas `- ` da seção `## Open` do
    /// `MEMORY.md` (o follow-up que o agente cuida).
    #[must_use]
    pub fn open_items(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.memory()).unwrap_or_default();
        open_items(&text)
    }

    /// As rotinas (um `.toml` por rotina).
    #[must_use]
    pub fn routines_dir(&self) -> PathBuf {
        self.dir.join("routines")
    }

    /// As execuções (uma pasta por rotina).
    #[must_use]
    pub fn runs_dir(&self) -> PathBuf {
        self.dir.join("runs")
    }

    /// Cria o que falta e reescreve as regras. `exodus` é como o agente
    /// chama a CLI (o caminho do binário que abriu); `name` é como ele se
    /// chama (as regras dizem a cada abertura; a alma, só ao nascer).
    ///
    /// # Errors
    /// Quando a pasta ou um arquivo não grava.
    pub fn prepare(&self, exodus: &str, name: &str) -> Result<(), MosesError> {
        for dir in [self.dir.clone(), self.routines_dir(), self.runs_dir()] {
            std::fs::create_dir_all(&dir).map_err(|e| MosesError::io(&dir, e))?;
        }
        for (path, seed) in [(self.soul(), SOUL), (self.memory(), MEMORY)] {
            if !path.exists() {
                write(&path, &seed.replace("{name}", name))?;
            }
        }
        let exodus = super::command::shell_line(&[exodus.to_owned()]);
        let rules = AGENTS.replace("{exodus}", &exodus).replace("{name}", name);
        write(&self.dir.join("AGENTS.md"), &rules)?;
        for name in POINTERS {
            write(&self.dir.join(name), "@AGENTS.md\n")?;
        }
        Ok(())
    }
}

/// Grava só se mudou (o vigia da pasta não acorda à toa).
fn write(path: &Path, text: &str) -> Result<(), MosesError> {
    if std::fs::read_to_string(path).is_ok_and(|now| now == text) {
        return Ok(());
    }
    crate::config::write_atomic(path, text)
        .map_err(|e| MosesError::io(path, std::io::Error::other(e)))
}

/// As linhas `- ` da seção `## Open` (até o próximo título).
fn open_items(text: &str) -> Vec<String> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            inside = title.trim().eq_ignore_ascii_case("open");
        } else if line.starts_with("# ") {
            inside = false;
        } else if inside && let Some(item) = line.trim().strip_prefix("- ") {
            out.push(item.trim().to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_os_assuntos_em_aberto() {
        let text = "# Memory\n\n- 2026-12-01 fato\n\n## Open\n\n- 2026-12-28 terminar o backup\n- 2026-12-28 responder o João\n\n## Outra\n- não conta\n";
        assert_eq!(
            open_items(text),
            [
                "2026-12-28 terminar o backup",
                "2026-12-28 responder o João"
            ]
        );
        assert!(open_items("# Memory\n- x\n").is_empty());
    }

    #[test]
    fn prepara_sem_apagar_o_que_e_dele() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        home.prepare("/opt/exodus bin/exodus", "Moses").unwrap();
        let agents = std::fs::read_to_string(home.dir().join("AGENTS.md")).unwrap();
        assert!(agents.contains("'/opt/exodus bin/exodus' moses routine add"));
        assert_eq!(
            std::fs::read_to_string(home.dir().join("CLAUDE.md")).unwrap(),
            "@AGENTS.md\n"
        );
        assert!(home.routines_dir().is_dir() && home.runs_dir().is_dir());
        std::fs::write(home.soul(), "eu").unwrap();
        home.prepare("exodus", "Moses").unwrap();
        assert_eq!(std::fs::read_to_string(home.soul()).unwrap(), "eu");
        let agents = std::fs::read_to_string(home.dir().join("AGENTS.md")).unwrap();
        assert!(agents.contains("    exodus moses routine list"));
    }

    #[test]
    fn o_nome_escolhido_vai_nas_regras_e_na_alma_nova() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        home.prepare("exodus", "Aarão").unwrap();
        let agents = std::fs::read_to_string(home.dir().join("AGENTS.md")).unwrap();
        assert!(agents.starts_with("# Aarão\n\nYou are Aarão,"));
        let soul = std::fs::read_to_string(home.soul()).unwrap();
        assert!(soul.contains("I am Aarão,") && !soul.contains("{name}"));
    }
}
