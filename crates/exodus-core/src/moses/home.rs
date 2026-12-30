//! A pasta do Moses (`~/.config/exodus/moses/`): a casa dele e o cwd fixo
//! do agente. O que o Exodus grava nela está em [`super::seed`].

use std::path::{Path, PathBuf};

use crate::config::Paths;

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
}
