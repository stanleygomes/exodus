//! A vista do Git no painel: o estado da tela e o ciclo de vida (alvo,
//! repositório, vigia, foco da janela). O trabalho com o git mora em
//! `tasks.rs` (sempre numa thread de fundo) e o desenho nos `*_view.rs`.

use std::sync::Arc;
use std::time::Duration;

use exodus_core::git::{
    Branch, ConflictFile, FileDiff, GitRunner, LocalRunner, Repo, StashEntry, Status,
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Task,
    UniformListScrollHandle, Window,
};
use notify::RecommendedWatcher;

use super::diff_model::{DiffDoc, DiffSource, Layout};
use super::groups::{self, Group};
use super::history::History;
use super::human::Problem;
use super::message::LimitMarks;
use super::ops::Op;
use super::target::{GitTarget, Place, TargetChange, git_dir};
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorStyle, TextEditor};

/// Junta rajadas (vários eventos do disco, troca rápida de abas).
pub(super) const DEBOUNCE: Duration = Duration::from_millis(150);

/// A aba de baixo do cabeçalho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Mudanças e commit.
    Changes,
    /// Histórico com grafo.
    History,
    /// Stashes.
    Stash,
}

/// O que ocupa o corpo do painel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// A aba escolhida.
    Main,
    /// Um arquivo em conflito.
    Conflict,
    /// Arquivos de um commit ou stash.
    Detail,
    /// Trocar/criar/renomear branch.
    Branches,
}

/// O campo da tela de branches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchMode {
    /// Buscar para trocar.
    Search,
    /// Nome da branch nova.
    Create,
    /// Nome novo para esta.
    Rename(String),
}

/// Arquivos de um commit ou de um stash.
#[derive(Debug, Clone)]
pub struct Detail {
    /// Título (assunto do commit ou mensagem do stash).
    pub title: String,
    /// Linha de baixo (hash, autor, data).
    pub meta: String,
    /// Hash completo (copiar).
    pub hash: String,
    /// Origem dos diffs.
    pub source: DiffSource,
    /// Os arquivos.
    pub files: Vec<FileDiff>,
}

/// Uma ação esperando "sim".
#[derive(Debug, Clone)]
pub struct Confirm {
    /// A pergunta.
    pub text: String,
    /// O botão.
    pub yes: &'static str,
    /// O que roda no sim.
    pub op: Op,
}

/// O painel Git.
pub struct GitView {
    pub(super) runner: Arc<dyn GitRunner>,
    pub(super) target: GitTarget,
    pub(super) place: Place,
    pub(super) repo: Option<Repo>,
    /// Muda a cada repositório aberto: resposta velha é ignorada.
    pub(super) generation: u64,
    pub(super) status: Option<Status>,
    /// Rebase ou merge parado num conflito (faixa com continuar/abortar).
    pub(super) in_progress: Option<exodus_core::git::InProgress>,
    pub(super) groups: Vec<Group>,
    /// Cursor, foco e rolagem da lista de mudanças.
    pub(super) list: super::list::ChangesList,
    pub(super) tab: Tab,
    pub(super) screen: Screen,
    pub(super) layout: Layout,
    pub(super) diff: Option<DiffDoc>,
    pub(super) diff_scroll: UniformListScrollHandle,
    /// Trecho onde a navegação ↑/↓ está.
    pub(super) hunk_cursor: usize,
    /// Arrastando a seleção de linhas do diff.
    pub(super) dragging: bool,
    pub(super) detail: Option<Detail>,
    pub(super) conflict: Option<(String, ConflictFile)>,
    pub(super) history: History,
    pub(super) log_scroll: UniformListScrollHandle,
    pub(super) branches: Vec<Branch>,
    pub(super) branch_mode: BranchMode,
    pub(super) branch_field: Entity<TextEditor>,
    pub(super) stashes: Vec<StashEntry>,
    pub(super) stash_field: Entity<TextEditor>,
    pub(super) stash_untracked: bool,
    pub(super) message: Entity<TextEditor>,
    pub(super) amend: bool,
    pub(super) busy: Option<&'static str>,
    pub(super) problem: Option<Problem>,
    /// O que o botão do erro faz (rebase, apagar mesmo assim).
    pub(super) problem_op: Option<Op>,
    pub(super) notice: Option<SharedString>,
    pub(super) confirm: Option<Confirm>,
    /// A aba Git está na tela (painel aberto nela).
    pub(super) visible: bool,
    /// Algo mudou com o painel escondido: reler ao aparecer.
    pub(super) stale: bool,
    pub(super) mono: SharedString,
    pub(super) focus: FocusHandle,
    pub(super) refresh_task: Option<Task<()>>,
    watch_task: Option<Task<()>>,
    watcher: Option<RecommendedWatcher>,
    _subs: Vec<Subscription>,
}

/// Campo de uma linha na fonte da interface.
pub(super) fn field_style(hint: &'static str) -> EditorStyle {
    crate::notes::style::field(hint)
}

impl GitView {
    /// Painel apontado para `target`, com o git do `PATH`.
    pub fn new(
        target: GitTarget,
        mono: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_runner(Arc::new(LocalRunner::new()), target, mono, window, cx)
    }

    /// Com outro executor do git (testes).
    pub fn with_runner(
        runner: Arc<dyn GitRunner>,
        target: GitTarget,
        mono: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (message, branch_field, stash_field) = Self::fields(cx);
        let subs = vec![
            cx.observe_window_activation(window, |v: &mut Self, window, cx| {
                if window.is_window_active() {
                    v.schedule_refresh(DEBOUNCE, cx);
                }
            }),
            cx.subscribe_in(&branch_field, window, Self::on_branch_field),
            cx.subscribe_in(&stash_field, window, Self::on_stash_field),
            cx.observe(&message, |_, _, cx| cx.notify()),
        ];
        let mut view = Self {
            runner,
            target: GitTarget::default(),
            place: Place::NoRepo(None),
            repo: None,
            generation: 0,
            status: None,
            in_progress: None,
            groups: Vec::new(),
            list: super::list::ChangesList::new(cx),
            tab: Tab::Changes,
            screen: Screen::Main,
            layout: Layout::Unified,
            diff: None,
            diff_scroll: UniformListScrollHandle::new(),
            hunk_cursor: 0,
            dragging: false,
            detail: None,
            conflict: None,
            history: History::new(),
            log_scroll: UniformListScrollHandle::new(),
            branches: Vec::new(),
            branch_mode: BranchMode::Search,
            branch_field,
            stashes: Vec::new(),
            stash_field,
            stash_untracked: true,
            message,
            amend: false,
            busy: None,
            problem: None,
            problem_op: None,
            notice: None,
            confirm: None,
            visible: true,
            stale: false,
            mono,
            focus: cx.focus_handle(),
            refresh_task: None,
            watch_task: None,
            watcher: None,
            _subs: subs,
        };
        view.set_target(target, window, cx);
        view
    }

    /// A caixa do commit e os campos de branch e de stash.
    fn fields(
        cx: &mut Context<Self>,
    ) -> (Entity<TextEditor>, Entity<TextEditor>, Entity<TextEditor>) {
        // A mensagem é texto de gente, não código: fonte da interface.
        let mut msg_style = crate::notes::style::editor(&crate::app::theme::UI_FONT.into());
        msg_style.placeholder = Some(t!("git.commit.placeholder").into());
        msg_style.padding = 8.0;
        let message = cx.new(|cx| TextEditor::new("", msg_style, Box::new(LimitMarks), cx));
        let field = |hint| {
            let style = field_style(hint);
            move |cx: &mut Context<TextEditor>| TextEditor::new("", style, Box::new(Plain), cx)
        };
        let branch = cx.new(field(t!("git.branch.search")));
        let stash = cx.new(field(t!("git.stash.placeholder")));
        (message, branch, stash)
    }

    /// A aba focada mudou (pasta, processo, host).
    pub fn set_target(&mut self, target: GitTarget, window: &mut Window, cx: &mut Context<Self>) {
        if (&target.origin, target.sticky) != (&self.target.origin, self.target.sticky) {
            cx.notify();
        }
        match target.change_from(&self.target, &self.place) {
            TargetChange::Same => {}
            TargetChange::Refresh => self.schedule_refresh(DEBOUNCE, cx),
            TargetChange::Reopen(place) => self.open_place(place, window, cx),
        }
        self.target = target;
    }

    /// O alvo atual.
    #[must_use]
    pub const fn target(&self) -> &GitTarget {
        &self.target
    }

    /// Painel aberto na aba Git (ou não).
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        let was = self.visible;
        self.visible = visible;
        if visible && !was && std::mem::take(&mut self.stale) {
            self.schedule_refresh(Duration::ZERO, cx);
        }
    }

    fn open_place(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.repo = None;
        self.status = None;
        self.in_progress = None;
        self.groups.clear();
        self.reset_screens();
        self.watcher = None;
        self.watch_task = None;
        self.refresh_task = None;
        self.busy = None;
        if let Place::Repo(root) = &place {
            self.open_repo(root.clone(), window, cx);
        }
        self.place = place;
        cx.notify();
    }

    /// `git rev-parse` numa thread de fundo; depois vigia e lê o status.
    fn open_repo(&mut self, root: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let runner = Arc::clone(&self.runner);
        let generation = self.generation;
        let dir = root.clone();
        let opening = cx.background_spawn(async move { Repo::open(runner, &dir) });
        self.refresh_task = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            let _ = this.update_in(cx, |v, window, cx| {
                if v.generation != generation {
                    return;
                }
                match opened {
                    Ok(repo) => {
                        tracing::debug!(root = %repo.root().display(), "git: repositório");
                        v.repo = Some(repo);
                        v.start_watch(&root, window, cx);
                        v.stale = true;
                        if v.visible {
                            v.stale = false;
                            v.schedule_refresh(Duration::ZERO, cx);
                        }
                    }
                    Err(e) => v.report(&e),
                }
                cx.notify();
            });
        }));
    }

    /// Tudo o que é do repositório anterior sai da tela.
    fn reset_screens(&mut self) {
        self.screen = Screen::Main;
        self.diff = None;
        self.detail = None;
        self.conflict = None;
        self.history = History::new();
        self.branches.clear();
        self.stashes.clear();
        self.problem = None;
        self.problem_op = None;
        self.notice = None;
        self.confirm = None;
        self.amend = false;
    }

    fn start_watch(&mut self, root: &std::path::Path, window: &Window, cx: &mut Context<Self>) {
        let Some(dir) = git_dir(root) else {
            return;
        };
        let (watcher, rx) = match super::watch::watch(&dir) {
            Ok(pair) => pair,
            Err(e) => {
                tracing::debug!(error = %e, "git: sem vigia do .git");
                return;
            }
        };
        self.watcher = Some(watcher);
        self.watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this
                    .update(cx, |v, cx| v.schedule_refresh(DEBOUNCE, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Recalcula os grupos a partir do status novo.
    pub(super) fn set_status(&mut self, status: Status) {
        self.groups = groups::groups(&status);
        self.status = Some(status);
    }
}

impl Focusable for GitView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}
