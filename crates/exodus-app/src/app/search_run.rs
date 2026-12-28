//! O que cada linha da busca global faz ao ser escolhida.

use exodus_proto::SessionId;
use gpui::{Context, Window};

use super::Root;
use super::search::rows;
use super::search_list::{Flag, Pick};
use crate::settings::edit::{Edit, apply};
use crate::settings::window::{Page, SettingsWindow};
use crate::workspace::TabKey;
use crate::workspace::dock::App;
use crate::workspace::find::Target;

impl Root {
    /// Faz o que a linha `i` (entre as que se escolhem) pede.
    pub(super) fn run_row(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.search_now(cx);
        let Some(pick) = rows(&lines).nth(i).map(|r| r.pick.clone()) else {
            return;
        };
        match pick {
            Pick::Open(sub) => return self.enter_sub(sub, cx),
            Pick::Toggle(flag) => {
                let edit = flag_edit(flag, !self.flag_on(flag));
                self.live
                    .update(cx, |live, cx| live.edit(|c| apply(&edit, c), cx));
                return cx.notify();
            }
            _ => {}
        }
        self.close_search(window, cx);
        match pick {
            Pick::Hit(id) => self.open_target(&id, window, cx),
            Pick::Note(id) => self.open_note(&id, window, cx),
            Pick::Action(action) => self.perform(action, window, cx),
            Pick::AddHost => self.open_add_host(window, cx),
            Pick::App(app) => self.show_app(app, window, cx),
            Pick::Page(page) => self.open_settings_at(page, window, cx),
            Pick::Edit(edit) => self
                .live
                .update(cx, |live, cx| live.edit(|c| apply(&edit, c), cx)),
            Pick::Port(host, session, port) => self.open_port(&host, &session, port, cx),
            Pick::File(path) => self.open_file_card(path, None, window, cx),
            Pick::Session(host, session) => {
                if let Some(key) = self.session_entry(&host, &session) {
                    self.activate(&key, window, cx);
                }
            }
            Pick::Open(_) | Pick::Toggle(_) => {}
        }
    }

    /// Abre a aba ou a sessão de um resultado.
    fn open_target(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = match Target::decode(id) {
            Some(Target::Tab(key)) => Some(key),
            Some(Target::Session { host, session }) => self.session_entry(&host, &session),
            None => None,
        };
        if let Some(key) = key {
            self.activate(&key, window, cx);
        }
    }

    /// A aba que abre uma sessão: a ativa dela, ou a primeira.
    fn session_entry(&self, host: &str, session: &SessionId) -> Option<TabKey> {
        let s = self.ws.session(host, session)?;
        let tabs = self.session_tabs(host, session);
        s.active_window
            .as_ref()
            .and_then(|w| tabs.iter().find(|k| k.window == *w))
            .or_else(|| tabs.first())
            .cloned()
    }

    /// Mostra o app da aba (sem esconder se já estiver aberto).
    pub(super) fn show_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown_apps().contains(&app) {
            self.toggle_app(app, window, cx);
        }
    }

    /// As Configurações já na página.
    pub(super) fn open_settings_at(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(window, cx);
        if let Some((view, _)) = &self.settings {
            view.update(cx, |v: &mut SettingsWindow, cx| v.show(page, cx));
        }
    }
}

/// A mudança que deixa a chave em `on`.
fn flag_edit(flag: Flag, on: bool) -> Edit {
    match flag {
        Flag::Blink => Edit::Blink(on),
        Flag::Lid => Edit::Lid(on),
        Flag::Notify => Edit::Notify(on),
        Flag::Sound => Edit::Sound(on),
        Flag::OnlyUnfocused => Edit::OnlyUnfocused(on),
        Flag::Updates => Edit::Updates(on),
    }
}
