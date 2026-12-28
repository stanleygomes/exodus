//! O que o git diz da pasta da aba, sem GPUI: os caminhos ignorados
//! (linha apagada, como o oculto). Lido numa thread de fundo quando a
//! pasta muda ou a aba volta à tela.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use exodus_core::git::{LocalRunner, Repo};

/// As marcas do git de uma pasta. Vazio fora de um repositório.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Marks {
    /// Raiz do repositório.
    root: PathBuf,
    /// Ignorados (caminho completo; pasta ignorada vale para o que tem
    /// dentro).
    ignored: HashSet<PathBuf>,
}

impl Marks {
    /// Lê as marcas do repositório que contém `dir` (chama o git).
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let Ok(repo) = Repo::open(Arc::new(LocalRunner::new()), dir) else {
            return Self::default();
        };
        let root = repo.root().to_path_buf();
        let ignored = match repo.ignored() {
            Ok(list) => list,
            Err(e) => {
                tracing::debug!(error = %e, "ignorados do git não lidos");
                Vec::new()
            }
        };
        Self::from_ignored(root, &ignored)
    }

    fn from_ignored(root: PathBuf, rel: &[String]) -> Self {
        let ignored = rel
            .iter()
            .map(|r| root.join(r.trim_end_matches('/')))
            .collect();
        Self { root, ignored }
    }

    /// `path` (ou uma pasta acima dele, dentro do repositório) é ignorado?
    #[must_use]
    pub fn is_ignored(&self, path: &Path) -> bool {
        if self.ignored.is_empty() {
            return false;
        }
        path.ancestors()
            .take_while(|p| p.starts_with(&self.root) && *p != self.root)
            .any(|p| self.ignored.contains(p))
    }
}

/// Oculto pelo nome (começa com ponto), como no Finder.
#[must_use]
pub fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_ignorada_vale_para_o_que_tem_dentro() {
        let root = PathBuf::from("/r");
        let m = Marks::from_ignored(root.clone(), &["target/".into(), "a.log".into()]);
        assert!(m.is_ignored(&root.join("target")));
        assert!(m.is_ignored(&root.join("target/debug/x.o")));
        assert!(m.is_ignored(&root.join("a.log")));
        assert!(!m.is_ignored(&root.join("src/main.rs")));
        assert!(!m.is_ignored(&root));
        assert!(is_hidden(".claude") && !is_hidden("src"));
    }
}
