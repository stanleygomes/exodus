//! O que o git diz da pasta da aba, sem GPUI: os caminhos ignorados
//! (linha apagada, como o oculto) e a letra de estado de cada arquivo
//! mudado (a mesma do painel Git), com a pasta que tem mudança dentro
//! marcada pela mais forte. Lido numa thread de fundo quando a
//! pasta muda ou a aba volta à tela.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use exodus_core::git::{LocalRunner, Repo, Status};

use crate::git_panel::groups::letter;

/// As marcas do git de uma pasta. Vazio fora de um repositório.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Marks {
    /// Raiz do repositório.
    root: PathBuf,
    /// Ignorados (caminho completo; pasta ignorada vale para o que tem
    /// dentro).
    ignored: HashSet<PathBuf>,
    /// Letra de estado por caminho completo (arquivo, ou pasta não
    /// rastreada inteira).
    files: HashMap<PathBuf, char>,
    /// A letra mais forte de cada pasta com mudança dentro.
    dirs: HashMap<PathBuf, char>,
}

/// Ordem de força das letras na pasta: conflito, mudança, nova, não
/// rastreada, apagada, o resto.
const STRENGTH: &[char] = &['U', 'M', 'A', '?', 'D', 'R', 'C', 'T'];

fn stronger(a: char, b: char) -> char {
    let rank = |c| {
        STRENGTH
            .iter()
            .position(|s| *s == c)
            .unwrap_or(STRENGTH.len())
    };
    if rank(b) < rank(a) { b } else { a }
}

impl Marks {
    /// Lê as marcas do repositório que contém `dir` (chama o git).
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let Ok(repo) = Repo::open(Arc::new(LocalRunner::new()), dir) else {
            return Self::default();
        };
        let root = repo.root().to_path_buf();
        let ignored = repo.ignored().unwrap_or_else(|e| {
            tracing::debug!(error = %e, "ignorados do git não lidos");
            Vec::new()
        });
        let status = repo.status().unwrap_or_else(|e| {
            tracing::debug!(error = %e, "status do git não lido");
            Status::default()
        });
        let mut marks = Self::from_ignored(root, &ignored);
        marks.add_status(&status);
        marks
    }

    fn from_ignored(root: PathBuf, rel: &[String]) -> Self {
        let ignored = rel
            .iter()
            .map(|r| root.join(r.trim_end_matches('/')))
            .collect();
        Self {
            root,
            ignored,
            ..Self::default()
        }
    }

    /// As letras do status: conflito, depois o que mudou na pasta de
    /// trabalho, depois o que está no índice.
    fn add_status(&mut self, st: &Status) {
        let conflicts = st.conflicts.iter().map(|c| (c.path.as_str(), 'U'));
        let changes = st
            .untracked
            .iter()
            .chain(&st.changes)
            .chain(&st.staged)
            .map(|c| (c.path.as_str(), letter(c.kind)));
        for (rel, l) in conflicts.chain(changes) {
            self.mark(&self.root.join(rel.trim_end_matches('/')), l);
        }
    }

    fn mark(&mut self, path: &Path, l: char) {
        self.files.entry(path.to_path_buf()).or_insert(l);
        let root = self.root.clone();
        for dir in path.ancestors().skip(1) {
            if !dir.starts_with(&root) {
                break;
            }
            let e = self.dirs.entry(dir.to_path_buf()).or_insert(l);
            *e = stronger(*e, l);
        }
    }

    /// A letra de estado de `path`: a do arquivo, a mais forte de dentro
    /// da pasta, ou a da pasta não rastreada que o contém.
    #[must_use]
    pub fn letter(&self, path: &Path, dir: bool) -> Option<char> {
        if let Some(l) = self.files.get(path) {
            return Some(*l);
        }
        if dir && let Some(l) = self.dirs.get(path) {
            return Some(*l);
        }
        path.ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(&self.root))
            .find_map(|p| self.files.get(p).copied())
    }

    /// A pasta `.git` do repositório (o índice e o HEAD mudam ali), se
    /// for uma pasta comum.
    #[must_use]
    pub fn git_dir(&self) -> Option<PathBuf> {
        let dir = self.root.join(".git");
        (!self.root.as_os_str().is_empty() && dir.is_dir()).then_some(dir)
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

    #[test]
    fn letra_do_arquivo_e_a_mais_forte_na_pasta() {
        use exodus_core::git::{ChangeKind, ConflictEntry, ConflictKind, FileChange};
        let change = |path: &str, kind| FileChange {
            path: path.into(),
            orig_path: None,
            kind,
        };
        let st = Status {
            conflicts: vec![ConflictEntry {
                path: "src/a.rs".into(),
                kind: ConflictKind::BothModified,
            }],
            changes: vec![change("src/b.rs", ChangeKind::Modified)],
            staged: vec![change("src/b.rs", ChangeKind::Added)],
            untracked: vec![change("novo/", ChangeKind::Untracked)],
            ..Status::default()
        };
        let root = PathBuf::from("/r");
        let mut m = Marks::from_ignored(root.clone(), &[]);
        m.add_status(&st);
        assert_eq!(m.letter(&root.join("src/b.rs"), false), Some('M'));
        assert_eq!(m.letter(&root.join("src"), true), Some('U'));
        assert_eq!(m.letter(&root.join("novo/x.txt"), false), Some('?'));
        assert_eq!(m.letter(&root.join("novo"), true), Some('?'));
        assert_eq!(m.letter(&root.join("src/c.rs"), false), None);
        assert_eq!(m.letter(&root, true), Some('U'));
    }
}
