//! A casca dos apps que viram painéis (`crate::panel`): as vistas, o
//! que cada aba tem aberto (`workspace::dock`, `app/dock.rs`) e quem o
//! Git e os Arquivos seguem (pasta, processo, host local ou remoto do
//! terminal focado). Nada é criado antes do primeiro uso.

use std::collections::HashMap;

use gpui::{AppContext, Context, Entity, Subscription, Window};

use super::Root;
use super::TabKey;
use crate::files::Place as FilesPlace;
use crate::git_panel::GitTarget;
use crate::git_panel::target::Place;
use crate::panel::{PanelEvent, PanelView};
use crate::workspace::dock::{App, Dock};
use exodus_proto::BlockId;

/// Estado dos apps na casca.
#[derive(Default)]
pub(super) struct PanelSlot {
    /// As vistas, criadas no primeiro uso.
    pub(super) view: Option<Entity<PanelView>>,
    /// Os apps de cada aba (chave: [`super::dock::dock_key`]).
    pub(super) docks: HashMap<String, Dock>,
    /// O que o Ctrl+Shift+E escondeu em cada aba (volta no próximo).
    pub(super) stash: HashMap<String, Dock>,
    /// As docas já foram lidas do disco.
    pub(super) loaded: bool,
    /// O app com o foco (`None` = um terminal).
    pub(super) focused: Option<App>,
    /// O app que acabou de abrir (a divisão dele cresce do zero).
    pub(super) born: std::cell::RefCell<Option<App>>,
    /// Onde o app arrastado cairia.
    pub(super) app_drop: Option<super::dock::drag::DropAt>,
    /// O menu dos apps aberto (e onde).
    pub(super) menu: Option<super::dock::MenuAt>,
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

impl Root {
    pub(super) fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.focused = None;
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
        let paths = self.live.read(cx).store().paths();
        let dir = paths.map(exodus_core::config::Paths::notes_dir);
        let mono = self.font.family.clone();
        let view = cx.new(|_| PanelView::new(dir, mono));
        self.panel._sub = Some(
            cx.subscribe_in(&view, window, |r: &mut Self, _, e, window, cx| match e {
                PanelEvent::Note(e) => r.on_note_event(e, window, cx),
                PanelEvent::OpenFile(path) => r.open_file_card(path.clone(), None, window, cx),
                PanelEvent::Terminal(dir) => r.new_tab_in(dir, cx),
                PanelEvent::Reveal(path) => r.reveal_in_files(path.clone(), window, cx),
                PanelEvent::MosesSettings => {
                    r.open_settings_at(crate::settings::window::Page::Agent, window, cx);
                }
                PanelEvent::MosesFile(path) => r.open_moses_file(path.clone(), window, cx),
                PanelEvent::MosesRefresh => r.refresh_remote_moses(cx),
                PanelEvent::MosesHost(id) => r.set_moses_host(id, cx),
            }),
        );
        let moses = self.config.moses.clone();
        view.update(cx, |p, cx| p.set_moses(moses, cx));
        self.panel.view = Some(view.clone());
        view
    }

    /// O Git segue a aba focada: pasta (`pwd_changed` ou a do processo),
    /// processo em primeiro plano (voltar ao prompt relê o status) e se o
    /// host é remoto. Barato: só compara; o painel só é tocado se mudou.
    pub(super) fn sync_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_docks(cx);
        if !self.shown_apps().is_empty() {
            self.ensure_panel(window, cx);
        }
        let Some(view) = self.panel.view.clone() else {
            return;
        };
        if let Some(git) = view.read(cx).git().cloned() {
            self.sync_diff_pane(git, cx);
        }
        let target = self.follow_or_stick(view.read(cx).git_target());
        let shown = self.shown_apps();
        for app in &shown {
            view.update(cx, |p, cx| p.view(*app, window, cx));
        }
        let visible = shown.contains(&App::Git);
        let notes = shown.contains(&App::Notes);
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
        self.sync_files(&view, shown.contains(&App::Files), cx);
    }

    /// A aba Arquivos segue a pasta do último terminal focado (editor
    /// focado não muda nada); ao voltar à tela, relê o disco.
    fn sync_files(&mut self, view: &Entity<PanelView>, shown: bool, cx: &mut Context<Self>) {
        if let Some(place) = self.terminal_place()
            && self.panel.files_place != place
        {
            self.panel.files_place = place.clone();
            view.update(cx, |p, cx| p.set_files_place(place, cx));
        }
        if self.panel.files_visible != shown {
            self.panel.files_visible = shown;
            if let Some(files) = view.read(cx).files().cloned().filter(|_| shown) {
                files.update(cx, |f, cx| f.refresh(cx));
            }
        }
    }

    /// A pasta do terminal na tela; `None` = a aba ativa não é terminal.
    pub(super) fn terminal_place(&self) -> Option<FilesPlace> {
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
    /// abre o Git ao lado dele, com o repositório dele; se o Git já
    /// mostra esse painel, fecha (é um liga/desliga; dono, 2026-12-14).
    pub(super) fn open_git_for(
        &mut self,
        key: &TabKey,
        block: &BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let showing = self.panel_shows_git()
            && self
                .panel
                .git_source
                .as_ref()
                .is_some_and(|(k, b)| k == key && b.as_ref().is_none_or(|b| b == block));
        self.click_pane(key, block, cx);
        self.toggle_app_at(App::Git, block, showing, window, cx);
    }

    /// O Git está nos painéis da aba ativa.
    pub(super) fn panel_shows_git(&self) -> bool {
        self.shown_apps().contains(&App::Git)
    }

    /// A máquina `host` é esta (o git de hosts remotos ainda não é lido).
    /// Túnel SSH também é socket Unix, mas a máquina é outra (como no
    /// `TerminalView::is_local`).
    pub(super) fn host_is_local(&self, host: &str) -> bool {
        self.hosts.iter().find(|h| h.id == host).is_some_and(|h| {
            matches!(&h.dial, super::hub::Dial::Fixed(exodus_proto::Endpoint::Unix(sock))
                if !crate::fleet::ssh::is_tunnel(sock))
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
