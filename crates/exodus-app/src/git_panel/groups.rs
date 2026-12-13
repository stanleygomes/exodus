//! `Status` → os grupos da lista de mudanças (Conflitos / Staged /
//! Alterações / Não rastreados), com contagem, letra e ações por grupo.
//! Sem GPUI.

use exodus_core::git::{ChangeKind, ConflictKind, FileChange, Status};

/// Um grupo da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupKind {
    /// Arquivos em conflito (merge, rebase, stash pop).
    Conflicts,
    /// No índice, entram no próximo commit.
    Staged,
    /// Alterados e fora do índice.
    Changes,
    /// Novos, fora do git.
    Untracked,
}

impl GroupKind {
    /// Título na tela.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Conflicts => "Conflitos",
            Self::Staged => "Staged",
            Self::Changes => "Alterações",
            Self::Untracked => "Não rastreados",
        }
    }
}

/// Um arquivo dentro de um grupo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Caminho relativo à raiz.
    pub path: String,
    /// Caminho antigo (renomeado).
    pub orig_path: Option<String>,
    /// Letra do estado (M, A, D, R, C, T, U, ?).
    pub letter: char,
    /// A mudança, para descartar (`None` nos conflitos).
    pub change: Option<FileChange>,
}

impl Entry {
    /// Nome do arquivo (sem a pasta).
    #[must_use]
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// A pasta (vazia na raiz).
    #[must_use]
    pub fn folder(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(d, _)| d)
    }
}

/// Um grupo com os arquivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Qual grupo.
    pub kind: GroupKind,
    /// Arquivos, na ordem do git.
    pub entries: Vec<Entry>,
}

/// Letra de uma mudança comum.
#[must_use]
pub const fn letter(kind: ChangeKind) -> char {
    match kind {
        ChangeKind::Added => 'A',
        ChangeKind::Modified => 'M',
        ChangeKind::Deleted => 'D',
        ChangeKind::Renamed => 'R',
        ChangeKind::Copied => 'C',
        ChangeKind::TypeChanged => 'T',
        ChangeKind::Untracked => '?',
    }
}

/// Texto curto do tipo de conflito.
#[must_use]
pub const fn conflict_hint(kind: ConflictKind) -> &'static str {
    match kind {
        ConflictKind::BothModified => "os dois mudaram",
        ConflictKind::BothAdded => "os dois criaram",
        ConflictKind::BothDeleted => "os dois apagaram",
        ConflictKind::AddedByUs => "criado por nós",
        ConflictKind::AddedByThem => "criado por eles",
        ConflictKind::DeletedByUs => "apagado por nós",
        ConflictKind::DeletedByThem => "apagado por eles",
    }
}

fn entries(list: &[FileChange]) -> Vec<Entry> {
    list.iter()
        .map(|c| Entry {
            path: c.path.clone(),
            orig_path: c.orig_path.clone(),
            letter: letter(c.kind),
            change: Some(c.clone()),
        })
        .collect()
}

/// Os grupos não vazios, na ordem da tela.
#[must_use]
pub fn groups(status: &Status) -> Vec<Group> {
    let conflicts = status
        .conflicts
        .iter()
        .map(|c| Entry {
            path: c.path.clone(),
            orig_path: None,
            letter: 'U',
            change: None,
        })
        .collect();
    [
        (GroupKind::Conflicts, conflicts),
        (GroupKind::Staged, entries(&status.staged)),
        (GroupKind::Changes, entries(&status.changes)),
        (GroupKind::Untracked, entries(&status.untracked)),
    ]
    .into_iter()
    .filter(|(_, e): &(GroupKind, Vec<Entry>)| !e.is_empty())
    .map(|(kind, entries)| Group { kind, entries })
    .collect()
}

/// Total de arquivos com mudança (o número na aba Git).
#[must_use]
pub fn total(status: &Status) -> usize {
    status.conflicts.len() + status.staged.len() + status.changes.len() + status.untracked.len()
}
