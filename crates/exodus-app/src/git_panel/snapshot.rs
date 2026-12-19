//! Uma releitura do repositório numa ida só à thread de fundo: o status
//! e, se a tela precisa, o diff aberto, os stashes e as branches. Sem
//! GPUI (testado contra repositórios temporários).

use exodus_core::git::{Branch, FileDiff, GitError, InProgress, Repo, StashEntry, Status};

use super::diff_model::DiffSource;

/// O que reler além do status.
#[derive(Debug, Clone, Default)]
pub struct Want {
    /// O diff aberto: caminho e origem.
    pub diff: Option<(String, DiffSource)>,
    /// A lista de stashes (aba Stash).
    pub stashes: bool,
    /// A lista de branches (troca de branch aberta).
    pub branches: bool,
}

/// O resultado.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// O status.
    pub status: Status,
    /// Rebase ou merge parado num conflito.
    pub in_progress: Option<InProgress>,
    /// O diff pedido (`Some(None)` = o arquivo não tem mais mudança ali).
    pub diff: Option<Option<FileDiff>>,
    /// Stashes, se pedidos.
    pub stashes: Option<Vec<StashEntry>>,
    /// Branches, se pedidas.
    pub branches: Option<Vec<Branch>>,
}

/// O diff de um arquivo numa origem.
pub fn file_diff(
    repo: &Repo,
    path: &str,
    source: &DiffSource,
) -> Result<Option<FileDiff>, GitError> {
    let first = |v: Vec<FileDiff>| v.into_iter().next();
    match source {
        DiffSource::Unstaged => repo.diff_unstaged(Some(path)).map(first),
        DiffSource::Staged => repo.diff_staged(Some(path)).map(first),
        DiffSource::Untracked => repo.diff_untracked(path),
        DiffSource::Commit(hash) => Ok(repo
            .show_commit(hash)?
            .into_iter()
            .find(|f| f.path() == path)),
        DiffSource::Stash(i) => Ok(repo.stash_diff(*i)?.into_iter().find(|f| f.path() == path)),
        DiffSource::Compare(_) => Ok(None),
    }
}

/// Lê tudo o que `want` pede.
pub fn load(repo: &Repo, want: &Want) -> Result<Snapshot, GitError> {
    let status = repo.status()?;
    let diff = match &want.diff {
        Some((path, source)) => Some(file_diff(repo, path, source)?),
        None => None,
    };
    Ok(Snapshot {
        status,
        in_progress: repo.in_progress()?,
        diff,
        stashes: want.stashes.then(|| repo.stashes()).transpose()?,
        branches: want.branches.then(|| repo.branches()).transpose()?,
    })
}
