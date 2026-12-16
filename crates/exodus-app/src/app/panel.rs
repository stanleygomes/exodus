//! A casca do painel direito (`crate::panel`): abrir/fechar
//! (Ctrl+Shift+E), o cartão ao lado do terminal, a borda de arrastar
//! (largura salva em `[panel] width`) e a aba salva em `[panel] tab`,
//! gravadas pela `LiveConfig` (M7). Também passa ao Git a aba focada
//! (pasta, processo, host local ou remoto) e se ele está na tela.
//! Nada é criado antes do primeiro uso.

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Styled, Subscription, Window, div, px,
};

use super::TabKey;
use super::theme::{self, BORDER, CARD_BG, CARD_MARGIN, CARD_RADIUS};
use super::{Root, SIDEBAR_W};
use crate::files::Place as FilesPlace;
use crate::git_panel::GitTarget;
use crate::git_panel::target::Place;
use crate::panel::{PanelEvent, PanelView, width};
use exodus_core::config::PanelTab;
use exodus_proto::BlockId;

/// Estado do painel na casca.
#[derive(Default)]
pub(super) struct PanelSlot {
    /// A vista, criada no primeiro uso.
    pub(super) view: Option<Entity<PanelView>>,
    /// Aberto agora.
    pub(super) open: bool,
    /// Largura pedida (a da tela é limitada pela janela).
    width: f32,
    /// Arrasto da borda: (x inicial, largura inicial).
    drag: Option<(f32, f32)>,
    /// O arrasto mexeu de fato (um clique na borda não grava nada).
    moved: bool,
    /// O Git foi avisado de que está na tela.
    git_visible: bool,
    /// As notas foram avisadas de que estão na tela.
    notes_visible: bool,
    /// A aba Arquivos está na tela.
    files_visible: bool,
    /// A pasta que a aba Arquivos mostra.
    files_place: FilesPlace,
    /// A nota aberta no cartão, como a lista sabe.
    active_note: Option<std::path::PathBuf>,
    /// O painel (aba e bloco) cujo repositório o Git mostra: o chip dele
    /// fica azul.
    pub(super) git_source: Option<(TabKey, Option<BlockId>)>,
    /// Branch de cada pasta, para o chip do cabeçalho dos painéis.
    pub(super) chips: super::git_chip::Chips,
    /// O painel do diff ao lado do terminal (criado no primeiro diff).
    pub(super) diff_pane: Option<Entity<crate::git_panel::DiffPane>>,
    /// O arquivo aberto pela aba Arquivos, no mesmo lugar do diff.
    pub(super) file_card: Option<super::file_card::FileCard>,
    /// Qual dos dois o cartão mostra (o último aberto).
    pub(super) side: super::diff_card::Side,
    /// Onde o cartão cairia (arrastando pelo cabeçalho).
    pub(super) card_drop: Option<exodus_core::config::CardSide>,
    /// O diff que o Git mostrava (um novo passa à frente do arquivo).
    pub(super) diff_seen: Option<String>,
    _sub: Option<Subscription>,
}

impl PanelSlot {
    /// Painel fechado com a largura salva.
    pub(super) fn new(width: u16) -> Self {
        Self {
            width: f32::from(width),
            ..Self::default()
        }
    }

    /// Arrastando a borda agora?
    pub(super) const fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

impl Root {
    /// Abre ou fecha o painel (Ctrl+Shift+E).
    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.open {
            self.panel.open = false;
            self.panel.drag = None;
            self.focus_terminal(window, cx);
        } else {
            let view = self.ensure_panel(window, cx);
            self.panel.open = true;
            view.update(cx, |p, cx| p.focus_content(window, cx));
        }
        tracing::debug!(open = self.panel.open, "painel");
        cx.notify();
    }

    pub(super) fn focus_terminal(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_view() {
            Some(view) => window.focus(&view.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
    }

    pub(super) fn ensure_panel(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Entity<PanelView> {
        if let Some(view) = &self.panel.view {
            return view.clone();
        }
        let tab = self.config.panel.tab;
        let paths = self.live.read(cx).store().paths();
        let dir = paths.map(exodus_core::config::Paths::notes_dir);
        let mono = self.font.family.clone();
        let view = cx.new(|cx| PanelView::new(tab, dir, mono, cx));
        self.panel._sub = Some(
            cx.subscribe_in(&view, window, |r: &mut Self, _, e, window, cx| match e {
                PanelEvent::TabChanged(tab) => {
                    let tab = *tab;
                    r.live.update(cx, |l, cx| l.edit(|c| c.panel.tab = tab, cx));
                }
                PanelEvent::Note(e) => r.on_note_event(e, window, cx),
                PanelEvent::Hide => r.toggle_panel(window, cx),
                PanelEvent::OpenFile(path) => r.open_file_card(path.clone(), window, cx),
            }),
        );
        self.panel.view = Some(view.clone());
        view
    }

    /// Largura do painel nesta janela.
    pub(super) fn panel_width(&self, window: &Window) -> f32 {
        let side = if self.sidebar { SIDEBAR_W } else { 0.0 };
        let main = f32::from(window.viewport_size().width) - side;
        width::clamp(self.panel.width, main)
    }

    /// A borda e o cartão do painel, se aberto.
    pub(super) fn panel_area(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.panel.view.as_ref().filter(|_| self.panel.open)?;
        let w = self.panel_width(window);
        let handle = div()
            .id("panel-resize")
            .w(px(CARD_MARGIN))
            .h_full()
            .flex_none()
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start_panel_drag));
        let card = div()
            .w(px(w))
            .h_full()
            .flex_none()
            .rounded(px(CARD_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .child(view.clone());
        Some(
            div()
                .h_full()
                .flex_none()
                .flex()
                .flex_row()
                .pb(px(CARD_MARGIN))
                .pr(px(CARD_MARGIN))
                .child(handle)
                .child(card)
                .into_any_element(),
        )
    }

    fn start_panel_drag(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        // Parte da largura na tela, mas só troca a pedida se mexer: com a
        // janela estreita, um clique não encolhe a preferência salva.
        self.panel.drag = Some((f32::from(e.position.x), self.panel_width(window)));
        self.panel.moved = false;
        // A raiz só passa a ouvir o mouse no próximo desenho.
        cx.notify();
    }

    /// Mouse andando com a borda presa.
    pub(super) fn on_panel_drag(
        &mut self,
        e: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((x0, w0)) = self.panel.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            return self.end_panel_drag(window, cx);
        }
        self.panel.width = width::dragged(w0, x0, f32::from(e.position.x));
        self.panel.width = self.panel_width(window);
        self.panel.moved = true;
        cx.notify();
    }

    /// Soltou a borda: salva a largura.
    pub(super) fn end_panel_drag(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.panel.drag.take().is_none() || !std::mem::take(&mut self.panel.moved) {
            return;
        }
        let w = width::to_config(self.panel.width);
        // Grava pela `LiveConfig` (vigia do M7, sem eco); o evento
        // `Section::Panel` volta para `panel_config_changed`.
        self.live
            .update(cx, |l, cx| l.edit(|c| c.panel.width = w, cx));
        cx.notify();
    }

    /// `[panel]` mudou (na mão ou por nós): segue a largura nova.
    pub(super) fn panel_config_changed(&mut self) {
        if !self.panel.dragging() {
            self.panel.width = f32::from(self.config.panel.width);
        }
    }

    /// O Git segue a aba focada: pasta (`pwd_changed` ou a do processo),
    /// processo em primeiro plano (voltar ao prompt relê o status) e se o
    /// host é remoto. Barato: só compara; o painel só é tocado se mudou.
    pub(super) fn sync_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.panel.view.clone() else {
            return;
        };
        if let Some(git) = view.read(cx).git().cloned() {
            self.sync_diff_pane(git, cx);
        }
        let target = self.follow_or_stick(view.read(cx).git_target());
        let tab = view.read(cx).tab();
        let visible = self.panel.open && tab == exodus_core::config::PanelTab::Git;
        let notes = self.panel.open && tab == exodus_core::config::PanelTab::Notes;
        if self.panel.notes_visible != notes {
            self.panel.notes_visible = notes;
            view.update(cx, |p, cx| p.set_notes_visible(notes, cx));
        }
        let note = self.active_note(cx);
        if self.panel.active_note != note {
            self.panel.active_note.clone_from(&note);
            view.update(cx, |p, cx| p.set_active_note(note, cx));
        }
        if view.read(cx).git_target() != &target {
            view.update(cx, |p, cx| p.set_git_target(target, window, cx));
        }
        if self.panel.git_visible != visible {
            self.panel.git_visible = visible;
            view.update(cx, |p, cx| p.set_git_visible(visible, cx));
        }
        self.sync_files(&view, tab, cx);
    }

    /// A aba Arquivos segue a pasta do último terminal focado (editor
    /// focado não muda nada); ao voltar à tela, relê o disco.
    fn sync_files(&mut self, view: &Entity<PanelView>, tab: PanelTab, cx: &mut Context<Self>) {
        if let Some(place) = self.terminal_place()
            && self.panel.files_place != place
        {
            self.panel.files_place = place.clone();
            view.update(cx, |p, cx| p.set_files_place(place, cx));
        }
        let shown = self.panel.open && tab == PanelTab::Files;
        if self.panel.files_visible != shown {
            self.panel.files_visible = shown;
            if let Some(files) = view.read(cx).files().cloned().filter(|_| shown) {
                files.update(cx, |f, cx| f.refresh(cx));
            }
        }
    }

    /// A pasta do terminal na tela; `None` = a aba ativa não é terminal.
    fn terminal_place(&self) -> Option<FilesPlace> {
        let key = self.active.as_ref().filter(|k| !k.is_local())?;
        if !self.host_is_local(&key.host) {
            return Some(FilesPlace::Remote);
        }
        let tab = self.ws.tab(key)?;
        let pane = tab.block.as_ref().and_then(|b| tab.pane(b)).unwrap_or(tab);
        let dir = pane
            .cwd
            .clone()
            .or_else(|| pane.process.as_ref()?.cwd.clone())?;
        Some(FilesPlace::Dir(dir.into()))
    }

    /// O alvo do painel focado; se ele é uma pasta local fora de
    /// repositório e o Git já mostrava um, fica nesse e avisa (dono,
    /// 2026-12-14: o Git não some ao focar um terminal sem git).
    fn follow_or_stick(&mut self, shown: &GitTarget) -> GitTarget {
        let fresh = self.git_target();
        let lost =
            !fresh.remote && fresh.dir.is_some() && matches!(fresh.place(), Place::NoRepo(_));
        if lost && matches!(shown.place(), Place::Repo(_)) {
            return GitTarget {
                sticky: true,
                ..shown.clone()
            };
        }
        self.panel.git_source = self
            .active
            .clone()
            .map(|k| (k.clone(), self.ws.tab(&k).and_then(|t| t.block.clone())));
        fresh
    }

    /// O clique no chip do cabeçalho do painel `block` da aba `key`:
    /// abre o Git com o repositório dele; se o Git já mostra esse painel,
    /// fecha (é um liga/desliga; dono, 2026-12-14).
    pub(super) fn open_git_for(
        &mut self,
        key: &TabKey,
        block: &BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let showing = self.panel.open
            && self.panel_shows_git(cx)
            && self
                .panel
                .git_source
                .as_ref()
                .is_some_and(|(k, b)| k == key && b.as_ref().is_none_or(|b| b == block));
        if showing {
            return self.toggle_panel(window, cx);
        }
        self.click_pane(key, block, cx);
        let view = self.ensure_panel(window, cx);
        self.panel.open = true;
        view.update(cx, |p, cx| {
            p.set_tab(exodus_core::config::PanelTab::Git, window, cx)
        });
        cx.notify();
    }

    /// O painel está na aba Git.
    pub(super) fn panel_shows_git(&self, cx: &gpui::App) -> bool {
        self.panel
            .view
            .as_ref()
            .is_some_and(|v| v.read(cx).tab() == exodus_core::config::PanelTab::Git)
    }

    /// A máquina `host` é esta (o git de hosts remotos ainda não é lido).
    pub(super) fn host_is_local(&self, host: &str) -> bool {
        self.hosts.iter().find(|h| h.id == host).is_some_and(|h| {
            matches!(
                h.dial,
                super::hub::Dial::Fixed(exodus_proto::Endpoint::Unix(_))
            )
        })
    }

    fn git_target(&self) -> GitTarget {
        let Some(key) = self.active.as_ref() else {
            return GitTarget::default();
        };
        let tab = self.ws.tab(key);
        // Aba de editor (arquivo desta máquina): o repositório do arquivo.
        if let Some(crate::workspace::TabKind::Editor { path, .. }) = tab.map(|t| &t.kind) {
            let dir = std::path::Path::new(path)
                .parent()
                .map(|d| d.to_string_lossy().into_owned());
            return GitTarget {
                dir,
                origin: tab.map(|t| crate::workspace::order::display_name(t).to_owned()),
                ..GitTarget::default()
            };
        }
        let process = tab.and_then(|t| t.process.as_ref());
        GitTarget {
            remote: !self.host_is_local(&key.host),
            origin: tab.map(|t| crate::workspace::order::display_name(t).to_owned()),
            sticky: false,
            dir: tab
                .and_then(|t| t.cwd.clone())
                .or_else(|| process.and_then(|p| p.cwd.clone())),
            process: process.map(|p| p.name.clone()),
        }
    }
}
