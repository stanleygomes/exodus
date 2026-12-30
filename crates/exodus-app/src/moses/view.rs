//! O app Moses (DESIGN.md § Moses): o perfil, os arquivos dele (`SOUL.md`,
//! `MEMORY.md`, que abrem no editor) e as rotinas, só para ver. A pasta é
//! vigiada; a lista também se relê de minuto em minuto (a próxima vez e a
//! última execução mudam sem ninguém mexer nos arquivos).

use std::path::PathBuf;
use std::time::Duration;

use exodus_core::moses::{Home, MosesCommand};
use gpui::{
    AnyElement, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use super::face;
use super::lines::{heading, hint, line, routine_detail};
use super::place::HostChoice;
use super::snapshot::Snapshot;
use crate::app::chrome::icon;
use crate::app::theme::{self, BORDER, HOVER, ROW_RADIUS, TEXT_DIM};
use crate::git_panel::history::now;
use crate::press::Press as _;

/// De quanto em quanto tempo relê sem aviso da pasta.
const REFRESH: Duration = Duration::from_secs(60);
/// Espera os avisos da pasta pararem antes de reler.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// O que o app pede à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MosesEvent {
    /// Abrir um arquivo no editor.
    Open(PathBuf),
    /// Abrir Configurações › Agente.
    Configure,
    /// A pasta é de outro host: a casca relê de lá.
    Refresh,
    /// Trocar o host onde o agente roda (`local` = este computador).
    SetHost(String),
}

/// O app.
pub struct MosesView {
    home: Option<Home>,
    /// O `[moses]`: comando (o subtítulo), nome e foto do perfil.
    config: exodus_core::config::Moses,
    snapshot: Snapshot,
    /// A pasta num host remoto (`None` = a local, em `home`).
    remote: Option<PathBuf>,
    /// Os hosts para trocar.
    pub(super) hosts: Vec<HostChoice>,
    /// A lista de hosts aberta.
    pub(super) picking: bool,
    focus: FocusHandle,
    _watcher: Option<notify::RecommendedWatcher>,
    _watch: Option<Task<()>>,
    _tick: Task<()>,
}

impl EventEmitter<MosesEvent> for MosesView {}

impl Focusable for MosesView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MosesView {
    /// Sobre a pasta `home` (`None` = sem `HOME`).
    pub fn new(
        home: Option<Home>,
        config: exodus_core::config::Moses,
        cx: &mut Context<Self>,
    ) -> Self {
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if this.update(cx, |v, cx| v.reload(cx)).is_err() {
                    break;
                }
            }
        });
        let mut view = Self {
            home,
            config,
            snapshot: Snapshot::default(),
            remote: None,
            hosts: Vec::new(),
            picking: false,
            focus: cx.focus_handle(),
            _watcher: None,
            _watch: None,
            _tick: tick,
        };
        view.start_watch(cx);
        view.reload(cx);
        view
    }

    /// O `[moses]` mudou nas Configurações.
    pub fn set_config(&mut self, config: exodus_core::config::Moses, cx: &mut Context<Self>) {
        if self.config != config {
            self.config = config;
            cx.notify();
        }
    }

    /// Os hosts para trocar mudaram (nome, conexão ou o escolhido).
    pub fn set_hosts(&mut self, hosts: Vec<HostChoice>, cx: &mut Context<Self>) {
        if self.hosts != hosts {
            self.hosts = hosts;
            cx.notify();
        }
    }

    /// A pasta de outro host (onde fica lá e o que tem), ou `None` para
    /// voltar à local.
    pub fn show_remote(&mut self, remote: Option<(PathBuf, Snapshot)>, cx: &mut Context<Self>) {
        match remote {
            Some((dir, snap)) => {
                self.remote = Some(dir);
                self.snapshot = snap;
                cx.notify();
            }
            None if self.remote.is_some() => {
                self.remote = None;
                self.snapshot = Snapshot::default();
                self.reload(cx);
            }
            None => {}
        }
    }

    /// Relê a lista: a local no fundo; a de outro host, a casca busca.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.remote.is_some() {
            return cx.emit(MosesEvent::Refresh);
        }
        let Some(home) = self.home.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let snap = cx
                .background_spawn(async move { Snapshot::load(&home) })
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.snapshot != snap {
                    v.snapshot = snap;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_watch(&mut self, cx: &mut Context<Self>) {
        let Some(home) = &self.home else { return };
        let _ = std::fs::create_dir_all(home.routines_dir());
        let dirs = [home.dir().to_owned(), home.routines_dir()];
        let Ok((watcher, rx)) = crate::dir_watch::watch_all(dirs.iter().map(PathBuf::as_path))
        else {
            return tracing::warn!("moses: sem vigia da pasta");
        };
        self._watcher = Some(watcher);
        self._watch = Some(cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor().timer(DEBOUNCE).await;
                while rx.try_recv().is_ok() {}
                // A pasta local mudou: só interessa mostrando a local.
                let local = |v: &mut Self, cx: &mut Context<Self>| {
                    if v.remote.is_none() {
                        v.reload(cx);
                    }
                };
                if this.update(cx, local).is_err() {
                    break;
                }
            }
        }));
    }

    fn profile(&self, cx: &mut Context<Self>) -> AnyElement {
        let subtitle = match MosesCommand::parse(&self.config.command) {
            Ok(cmd) => t!("moses.with", agent = cmd.launcher()),
            Err(_) => t!("moses.not_configured").to_owned(),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pt(px(22.0))
            .pb(px(16.0))
            .px(px(14.0))
            .child(face::avatar(face::MEDIUM, self.config.avatar().as_deref()))
            .child(
                div()
                    .pt(px(4.0))
                    .text_size(px(17.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.config.name().to_owned()),
            )
            .child(
                div()
                    .id("moses-command")
                    .max_w_full()
                    .text_size(px(12.0))
                    .text_color(theme::color(TEXT_DIM))
                    .cursor_pointer()
                    .truncate()
                    .on_press(cx.listener(|_, _, _, cx| cx.emit(MosesEvent::Configure)))
                    .child(subtitle),
            )
            .child(self.place(cx))
            .child(self.settings_button(cx))
            .into_any_element()
    }

    /// "Configurações": leva a Configurações › Agente.
    fn settings_button(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("moses-settings")
            .mt(px(8.0))
            .h(px(26.0))
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded(px(ROW_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .text_size(px(12.0))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_press(cx.listener(|_, _, _, cx| cx.emit(MosesEvent::Configure)))
            .child(
                gpui::svg()
                    .data(icon::GEAR)
                    .size(px(13.0))
                    .text_color(theme::color(TEXT_DIM)),
            )
            .child(t!("moses.settings"))
            .into_any_element()
    }

    fn files(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let dir = match (&self.remote, &self.home) {
            (Some(remote), _) => remote.clone(),
            (None, Some(home)) => home.dir().to_owned(),
            (None, None) => return Vec::new(),
        };
        let memory = match self.snapshot.open {
            0 => t!("moses.memory_hint").to_owned(),
            n => tp!("moses.memory_open", n),
        };
        let items = [
            (
                "moses-soul",
                dir.join("SOUL.md"),
                t!("moses.soul_hint").to_owned(),
            ),
            ("moses-memory", dir.join("MEMORY.md"), memory),
        ];
        items
            .into_iter()
            .map(|(id, path, hint)| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let open = path.clone();
                line(id, icon::NOTE, name, hint)
                    .on_press(cx.listener(move |_, _, _, cx| {
                        cx.emit(MosesEvent::Open(open.clone()));
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn routines(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now();
        let mut out: Vec<AnyElement> = self
            .snapshot
            .routines
            .iter()
            .map(|r| {
                let row = line(
                    SharedString::from(format!("moses-routine-{}", r.id)),
                    icon::CLOCK,
                    r.name.clone(),
                    routine_detail(r, now),
                )
                .when(!r.enabled, |d| d.opacity(0.55));
                match r.log.clone() {
                    Some(log) => row
                        .on_press(cx.listener(move |_, _, _, cx| {
                            cx.emit(MosesEvent::Open(log.clone()));
                        }))
                        .into_any_element(),
                    None => row.into_any_element(),
                }
            })
            .collect();
        if out.is_empty() {
            out.push(hint(t!("moses.no_routines")));
        }
        if self.snapshot.broken > 0 {
            out.push(hint(tp!("moses.broken", self.snapshot.broken)));
        }
        out.push(hint(t!("moses.routines_hint")));
        out
    }
}

impl Render for MosesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("moses-view")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .pb(px(12.0))
            .flex()
            .flex_col()
            .child(self.profile(cx))
            .child(div().mx(px(14.0)).h(px(1.0)).bg(theme::color(BORDER)))
            .child(heading(t!("moses.files")))
            .children(self.files(cx))
            .child(heading(t!("moses.routines")))
            .children(self.routines(cx))
    }
}
