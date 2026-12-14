//! Tudo o que o painel muda no repositório, como dado ([`Op`]), e quem
//! executa ([`run`]). A vista manda cada `Op` para uma thread de fundo e
//! relê o status no fim; os testes chamam [`run`] direto contra
//! repositórios temporários. Sem GPUI.

use exodus_core::git::{
    FileChange, FileDiff, GitError, InProgress, PatchAction, PullMode, Repo, Resolution,
};

/// Trechos de um arquivo escolhidos no diff: `(trecho, linhas)`, com
/// `None` = o trecho inteiro.
pub type Picks = Vec<(usize, Option<Vec<usize>>)>;

/// Um stash como a lista mostrou: a posição muda se alguém guardar ou
/// apagar outro stash (num terminal), o hash não. O core confere o hash
/// antes de agir e recusa se o stash sumiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashRef {
    /// Posição vista (`stash@{i}`).
    pub index: usize,
    /// Commit do stash.
    pub hash: String,
}

/// Uma mudança pedida pelo painel.
#[derive(Debug, Clone)]
pub enum Op {
    /// `git add` dos caminhos.
    Stage(Vec<String>),
    /// Tira os caminhos do índice.
    Unstage(Vec<String>),
    /// Joga fora a mudança do arquivo (apaga, se não rastreado).
    Discard(FileChange),
    /// Stage/unstage/descartar por trecho e linha.
    Apply {
        /// O diff de onde saíram as linhas (unstaged ou staged).
        file: FileDiff,
        /// Trechos e linhas.
        picks: Picks,
        /// O que fazer.
        action: PatchAction,
    },
    /// Commit (ou amend) com a mensagem.
    Commit {
        /// Mensagem inteira.
        message: String,
        /// Reescreve o último commit.
        amend: bool,
    },
    /// `fetch --all --prune`.
    Fetch,
    /// `pull` (só avanço rápido, ou rebase).
    Pull(PullMode),
    /// `push` (publica a branch se não tem upstream).
    Push,
    /// O botão único de enviar (dono, 2026-12-14): `pull --rebase
    /// --autostash` e `push`. Conflito para no meio ([`InProgress`]).
    Sync,
    /// Continua o rebase/merge depois de resolver os conflitos.
    Continue(InProgress),
    /// Desiste do rebase/merge e volta como estava.
    Abort(InProgress),
    /// Troca de branch (local, ou remota criando a local).
    Switch {
        /// Nome (`origin/x` se remota).
        name: String,
        /// É branch remota.
        remote: bool,
    },
    /// Cria a branch a partir do HEAD e troca para ela.
    CreateBranch(String),
    /// Renomeia.
    RenameBranch {
        /// Nome atual.
        old: String,
        /// Nome novo.
        new: String,
    },
    /// Apaga (com `force`, mesmo sem merge).
    DeleteBranch {
        /// Nome.
        name: String,
        /// `-D` em vez de `-d`.
        force: bool,
    },
    /// Guarda as mudanças num stash.
    StashPush {
        /// Mensagem (vazia = a do git).
        message: String,
        /// Inclui os não rastreados.
        untracked: bool,
    },
    /// Aplica o stash e o mantém.
    StashApply(StashRef),
    /// Aplica e remove.
    StashPop(StashRef),
    /// Remove sem aplicar.
    StashDrop(StashRef),
    /// Resolve uma região de conflito.
    ResolveRegion {
        /// Arquivo.
        path: String,
        /// Região (contando só as abertas).
        index: usize,
        /// Nosso, deles ou ambos.
        how: Resolution,
    },
    /// Todas as regiões abertas do arquivo de um jeito só.
    ResolveAll {
        /// Arquivo.
        path: String,
        /// Nosso, deles ou ambos.
        how: Resolution,
    },
    /// Marca o arquivo como resolvido (`git add`).
    MarkResolved(String),
}

impl Op {
    /// Texto do indicador enquanto roda.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fetch => t!("git.op.fetch"),
            Self::Pull(_) => t!("git.op.pull"),
            Self::Push => t!("git.op.push"),
            Self::Sync => t!("git.op.sync"),
            Self::Continue(_) => t!("git.op.continue"),
            Self::Abort(_) => t!("git.op.abort"),
            Self::Commit { .. } => t!("git.op.commit"),
            Self::Switch { .. } | Self::CreateBranch(_) => t!("git.op.switch"),
            Self::StashPush { .. } => t!("git.op.stash_push"),
            Self::StashApply(_) | Self::StashPop(_) => t!("git.op.stash_apply"),
            _ => t!("git.op.refresh"),
        }
    }

    /// Conversa com o remoto (pode demorar e pedir senha).
    #[must_use]
    pub const fn is_network(&self) -> bool {
        matches!(self, Self::Fetch | Self::Pull(_) | Self::Push | Self::Sync)
    }
}

/// Executa `op` (bloqueia: chame fora da thread da UI).
pub fn run(repo: &Repo, op: &Op) -> Result<(), GitError> {
    match op {
        Op::Stage(paths) => repo.stage_paths(&refs(paths)),
        Op::Unstage(paths) => repo.unstage_paths(&refs(paths)),
        Op::Discard(change) => repo.discard_file(change),
        Op::Apply {
            file,
            picks,
            action,
        } => apply(repo, file, picks, *action),
        Op::Commit { message, amend } => repo.commit(message, *amend),
        Op::Fetch => repo.fetch(),
        Op::Pull(mode) => repo.pull(*mode),
        Op::Push => repo.push(None),
        Op::Sync => repo.sync(),
        Op::Continue(op) => repo.continue_in_progress(*op),
        Op::Abort(op) => repo.abort_in_progress(*op),
        Op::Switch { name, remote } if *remote => repo.switch_remote_branch(name),
        Op::Switch { name, .. } => repo.switch_branch(name),
        Op::CreateBranch(name) => repo.create_branch(name, None, true),
        Op::RenameBranch { old, new } => repo.rename_branch(old, new),
        Op::DeleteBranch { name, force } => repo.delete_branch(name, *force),
        Op::StashPush { message, untracked } => {
            let msg = Some(message.trim()).filter(|m| !m.is_empty());
            repo.stash_push(msg, *untracked)
        }
        Op::StashApply(s) => repo.stash_apply(s.index, &s.hash),
        Op::StashPop(s) => repo.stash_pop(s.index, &s.hash),
        Op::StashDrop(s) => repo.stash_drop(s.index, &s.hash),
        Op::ResolveRegion { path, index, how } => repo.resolve_region(path, *index, *how),
        Op::ResolveAll { path, how } => resolve_all(repo, path, *how),
        Op::MarkResolved(path) => repo.mark_resolved(path),
    }
}

fn refs(paths: &[String]) -> Vec<&str> {
    paths.iter().map(String::as_str).collect()
}

/// Aplica de baixo para cima: o trecho de cima não desloca os números
/// das linhas dos de baixo.
fn apply(repo: &Repo, file: &FileDiff, picks: &Picks, action: PatchAction) -> Result<(), GitError> {
    let mut ordered: Vec<&(usize, Option<Vec<usize>>)> = picks.iter().collect();
    ordered.sort_by_key(|(h, _)| std::cmp::Reverse(*h));
    for (hunk, lines) in ordered {
        repo.apply_selection(file, *hunk, lines.as_deref(), action)?;
    }
    Ok(())
}

fn resolve_all(repo: &Repo, path: &str, how: Resolution) -> Result<(), GitError> {
    let mut file = repo.read_conflicts(path)?;
    file.resolve_all(how);
    std::fs::write(repo.root().join(path), file.render())?;
    Ok(())
}
