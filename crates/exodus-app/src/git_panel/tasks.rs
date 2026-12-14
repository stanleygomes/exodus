//! O trabalho com o git, sempre fora da thread da UI: releitura com
//! debounce, as operações do painel (com indicador e erro humano) e as
//! leituras sob demanda (página do histórico, commit, conflito).

use std::time::Duration;

use exodus_core::git::{GitError, PatchAction, Repo, StashEntry};
use gpui::{AppContext, Context};

use super::diff_model::{DiffDoc, DiffSource};
use super::history::History;
use super::human::{self, Offer};
use super::ops::{self, Op};
use super::snapshot::{self, Snapshot, Want};
use super::view::{GitView, Screen, Tab};

impl GitView {
    /// Roda `job` com o repositório numa thread de fundo e entrega o
    /// resultado em `done` (se ainda for o mesmo repositório).
    pub(super) fn spawn_git<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&Repo) -> Result<T, GitError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, GitError>, &mut Context<Self>) + 'static,
    ) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let generation = self.generation;
        let work = cx.background_spawn(async move { job(&repo) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |v, cx| {
                if v.generation == generation {
                    done(v, result, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Relê o status (e o que a tela mostra) depois de `delay`; pedidos
    /// no meio substituem o anterior.
    pub(super) fn schedule_refresh(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if !self.visible {
            self.stale = true;
            return;
        }
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let want = self.want();
        let generation = self.generation;
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let snap = cx
                .background_executor()
                .spawn(async move { snapshot::load(&repo, &want) })
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.generation == generation {
                    v.apply_snapshot(snap, cx);
                }
            });
        }));
    }

    fn want(&self) -> Want {
        let diff = self
            .diff
            .as_ref()
            .filter(|d| {
                matches!(
                    d.source,
                    DiffSource::Unstaged | DiffSource::Staged | DiffSource::Untracked
                )
            })
            .map(|d| (d.file.path().to_owned(), d.source.clone()));
        Want {
            diff,
            stashes: self.tab == Tab::Stash,
            branches: self.screen == Screen::Branches,
        }
    }

    fn apply_snapshot(&mut self, snap: Result<Snapshot, GitError>, cx: &mut Context<Self>) {
        let snap = match snap {
            Ok(s) => s,
            Err(e) => return self.report(&e),
        };
        tracing::debug!(files = super::groups::total(&snap.status), "git: status");
        self.set_status(snap.status);
        self.in_progress = snap.in_progress;
        if let Some(stashes) = snap.stashes {
            self.set_stashes(stashes);
        }
        if let Some(branches) = snap.branches {
            self.branches = branches;
        }
        match snap.diff {
            Some(Some(file)) => self.replace_diff(file),
            Some(None) if self.screen == Screen::Diff => self.close_diff(),
            _ => {}
        }
        if self.tab == Tab::History && self.history.commits.is_empty() {
            self.more_history(0, cx);
        }
        cx.notify();
    }

    /// Diff relido: mantém a origem, o modo e a rolagem; a seleção sai
    /// (as linhas mudaram).
    fn replace_diff(&mut self, file: exodus_core::git::FileDiff) {
        if let Some(doc) = &mut self.diff {
            if doc.file == file {
                return;
            }
            *doc = DiffDoc::new(file, doc.source.clone(), self.layout);
        }
    }

    /// Fecha o diff e volta à tela de antes.
    pub(super) fn close_diff(&mut self) {
        self.diff = None;
        self.screen = self.back.clone();
    }

    /// Mostra o erro na faixa do topo.
    pub(super) fn report(&mut self, err: &GitError) {
        tracing::debug!(error = %err, "git");
        self.problem = Some(human::explain(err));
        self.problem_op = None;
        self.notice = None;
    }

    /// Executa uma mudança (uma por vez) e relê tudo no fim.
    pub(super) fn run_op(&mut self, op: Op, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.repo.is_none() {
            return;
        }
        self.busy = Some(op.label());
        self.problem = None;
        self.notice = None;
        self.confirm = None;
        let job_op = op.clone();
        self.spawn_git(
            cx,
            move |repo| ops::run(repo, &job_op),
            move |v, result, cx| v.op_done(&op, result, cx),
        );
        cx.notify();
    }

    fn op_done(&mut self, op: &Op, result: Result<(), GitError>, cx: &mut Context<Self>) {
        self.busy = None;
        match result {
            Ok(()) => self.op_succeeded(op, cx),
            Err(e) => {
                self.report(&e);
                if let Some(p) = &self.problem {
                    self.problem_op = follow_up(op, p.offer);
                }
            }
        }
        if changes_history(op) {
            self.history = History::new();
        }
        self.schedule_refresh(Duration::ZERO, cx);
    }

    fn op_succeeded(&mut self, op: &Op, cx: &mut Context<Self>) {
        match op {
            Op::Commit { .. } => {
                self.message.update(cx, |m, cx| m.reset("", cx));
                self.amend = false;
                self.notice = Some(t!("git.done.commit").into());
            }
            Op::StashPush { .. } => self.stash_field.update(cx, |f, cx| f.reset("", cx)),
            Op::Push => self.notice = Some(t!("git.done.push").into()),
            Op::Sync => self.notice = Some(t!("git.done.sync").into()),
            Op::Fetch => self.notice = Some(t!("git.done.fetch").into()),
            Op::Pull(_) => self.notice = Some(t!("git.done.pull").into()),
            Op::Switch { .. } | Op::CreateBranch(_) | Op::RenameBranch { .. } => {
                self.screen = Screen::Main;
            }
            Op::MarkResolved(_) => {
                self.conflict = None;
                self.screen = Screen::Main;
            }
            Op::ResolveRegion { path, .. } | Op::ResolveAll { path, .. } => {
                self.open_conflict(path.clone(), cx);
            }
            Op::Apply { .. } => {
                if let Some(d) = &mut self.diff {
                    d.clear_selection();
                }
            }
            _ => {}
        }
    }

    /// Lê a próxima página do histórico se a rolagem chegou perto do fim.
    pub(super) fn more_history(&mut self, visible_end: usize, cx: &mut Context<Self>) {
        let Some(mut cursor) = self.history.take_cursor(visible_end) else {
            return;
        };
        let back = cursor.clone();
        let id = self.history.id();
        self.spawn_git(
            cx,
            move |repo| {
                let page = repo.log_page(&mut cursor, super::history::PAGE, true)?;
                Ok((cursor, page))
            },
            move |v, result, _| match result {
                _ if v.history.id() != id => {}
                Ok((cursor, page)) => v.history.push_page(cursor, page),
                Err(e) => {
                    v.history.page_failed(back);
                    v.report(&e);
                }
            },
        );
    }

    /// Abre o arquivo em conflito com as regiões.
    pub(super) fn open_conflict(&mut self, path: String, cx: &mut Context<Self>) {
        let read = path.clone();
        self.spawn_git(
            cx,
            move |repo| repo.read_conflicts(&read),
            move |v, result, _| match result {
                Ok(file) => {
                    v.conflict = Some((path, file));
                    v.screen = Screen::Conflict;
                }
                Err(e) => v.report(&e),
            },
        );
    }

    /// Abre o diff de `path` vindo de `source`.
    pub(super) fn open_diff(&mut self, path: String, source: DiffSource, cx: &mut Context<Self>) {
        let src = source.clone();
        self.spawn_git(
            cx,
            move |repo| snapshot::file_diff(repo, &path, &src),
            move |v, result, _| match result {
                Ok(Some(file)) => v.show_diff(DiffDoc::new(file, source, v.layout)),
                Ok(None) => v.notice = Some(t!("git.no_diff").into()),
                Err(e) => v.report(&e),
            },
        );
    }

    /// Põe o diff na tela (lembrando de onde veio).
    pub(super) fn show_diff(&mut self, doc: DiffDoc) {
        if self.screen != Screen::Diff {
            self.back = self.screen.clone();
        }
        self.diff = Some(doc);
        self.screen = Screen::Diff;
        self.diff_scroll = gpui::UniformListScrollHandle::new();
    }

    /// Stage/unstage/descarte das linhas escolhidas (ou do trecho).
    pub(super) fn apply_picks(
        &mut self,
        action: PatchAction,
        hunk: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = &self.diff else {
            return;
        };
        let picks = match hunk {
            Some(h) => vec![(h, None)],
            None => doc.picks(),
        };
        if picks.is_empty() {
            return;
        }
        let op = Op::Apply {
            file: doc.file.clone(),
            picks,
            action,
        };
        if action == PatchAction::Discard {
            return self.ask(t!("git.ask_discard_lines"), t!("dialog.discard"), op, cx);
        }
        self.run_op(op, cx);
    }

    /// Troca a lista de stashes; se mudou, fecha uma confirmação de
    /// stash aberta (ela citava a posição da lista antiga).
    pub(super) fn set_stashes(&mut self, stashes: Vec<StashEntry>) {
        let stale = self
            .confirm
            .as_ref()
            .is_some_and(|c| closes_confirm(&self.stashes, &stashes, &c.op));
        if stale {
            self.confirm = None;
        }
        self.stashes = stashes;
    }

    /// Pede confirmação antes de `op`.
    pub(super) fn ask(&mut self, text: &str, yes: &'static str, op: Op, cx: &mut Context<Self>) {
        self.confirm = Some(super::view::Confirm {
            text: text.to_owned(),
            yes,
            op,
        });
        cx.notify();
    }
}

/// Uma confirmação de `op` deixa de valer com a lista `old` → `new`.
pub(super) fn closes_confirm(old: &[StashEntry], new: &[StashEntry], op: &Op) -> bool {
    old != new && matches!(op, Op::StashDrop(_) | Op::StashPop(_))
}

/// O botão que acompanha o erro, se houver.
fn follow_up(op: &Op, offer: Offer) -> Option<Op> {
    match (offer, op) {
        (Offer::Rebase, _) => Some(Op::Pull(exodus_core::git::PullMode::Rebase)),
        (Offer::ForceDelete, Op::DeleteBranch { name, .. }) => Some(Op::DeleteBranch {
            name: name.clone(),
            force: true,
        }),
        _ => None,
    }
}

/// A operação mexe no histórico (relê o log do zero).
const fn changes_history(op: &Op) -> bool {
    matches!(
        op,
        Op::Commit { .. }
            | Op::Fetch
            | Op::Pull(_)
            | Op::Push
            | Op::Sync
            | Op::Continue(_)
            | Op::Abort(_)
            | Op::Switch { .. }
            | Op::CreateBranch(_)
            | Op::RenameBranch { .. }
            | Op::DeleteBranch { .. }
            | Op::StashPush { .. }
            | Op::StashPop(_)
            | Op::StashDrop(_)
            | Op::MarkResolved(_)
    )
}
