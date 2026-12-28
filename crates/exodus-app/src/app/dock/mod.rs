//! Os apps de cada aba na casca (DESIGN.md § Apps como painéis): abrir,
//! fechar, maximizar e focar um app; o Ctrl+Shift+E (esconde os apps da
//! aba e devolve no próximo); e o arquivo `docks.json` na pasta de
//! estado, que guarda onde cada aba deixou os apps.

pub(super) mod drag;
mod menu;
pub(super) mod render;

use std::path::PathBuf;

use exodus_core::config::PanelTab;
use exodus_proto::BlockId;
use gpui::{AppContext as _, Context, Window};

use super::{Root, TabKey};
use crate::workspace::dock::{Anchor, App, Dock, Side, docks_to_json};

/// Separador da chave da aba no arquivo (não aparece em IDs).
const SEP: char = '\u{1f}';

/// Onde o menu dos apps abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuAt {
    /// Acima do rodapé da lateral.
    Footer,
    /// Abaixo da barra de título (lateral recolhida).
    Titlebar,
}

/// A chave da aba no arquivo de estado.
pub(super) fn dock_key(key: &TabKey) -> String {
    format!("{}{SEP}{}{SEP}{}", key.host, key.session, key.window)
}

/// O app que o `panel.toggle` lembra (o Moses não entra: é da aba dele).
const fn to_config(app: App) -> Option<PanelTab> {
    match app {
        App::Git => Some(PanelTab::Git),
        App::Files => Some(PanelTab::Files),
        App::Notes => Some(PanelTab::Notes),
        App::Moses => None,
    }
}

const fn from_config(tab: PanelTab) -> App {
    match tab {
        PanelTab::Git => App::Git,
        PanelTab::Files => App::Files,
        PanelTab::Notes => App::Notes,
    }
}

impl Root {
    /// Os apps da aba `key`.
    pub(super) fn dock(&self, key: &TabKey) -> Option<&Dock> {
        self.panel.docks.get(&dock_key(key))
    }

    /// Os apps na tela agora (só o maximizado, se há um).
    pub(super) fn shown_apps(&self) -> Vec<App> {
        let Some(dock) = self.active.as_ref().and_then(|k| self.dock(k)) else {
            return Vec::new();
        };
        match dock.zoomed {
            Some(app) => vec![app],
            None => dock.apps(),
        }
    }

    /// Muda os apps da aba `key`, grava e redesenha.
    pub(super) fn edit_dock(
        &mut self,
        key: &TabKey,
        edit: impl FnOnce(&mut Dock),
        cx: &mut Context<Self>,
    ) {
        let entry = self.panel.docks.entry(dock_key(key)).or_default();
        edit(entry);
        if entry.is_empty() {
            self.panel.docks.remove(&dock_key(key));
        }
        self.save_docks(cx);
        cx.notify();
    }

    /// Abre `app` na aba ativa ao lado de `anchor` e põe o foco nele.
    pub(super) fn open_app(
        &mut self,
        app: App,
        anchor: Anchor,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.active.clone() else {
            return;
        };
        if !self.dock(&key).is_some_and(|d| d.has(app)) {
            self.panel.born.replace(Some(app));
        }
        self.panel.stash.remove(&dock_key(&key));
        self.edit_dock(&key, |d| d.place(app, anchor, side), cx);
        if let Some(tab) = to_config(app)
            && self.config.panel.tab != tab
        {
            self.live
                .update(cx, |l, cx| l.edit(|c| c.panel.tab = tab, cx));
        }
        self.focus_app(app, window, cx);
    }

    /// Fecha `app` na aba ativa (o foco volta ao terminal).
    pub(super) fn close_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.active.clone() else {
            return;
        };
        self.edit_dock(&key, |d| d.close(app), cx);
        if self.panel.focused == Some(app) {
            self.focus_terminal(window, cx);
        }
    }

    /// O menu dos apps: abre na borda da área ou fecha.
    pub(super) fn toggle_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        let open = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(app));
        if open {
            self.close_app(app, window, cx);
        } else {
            self.open_app(app, Anchor::Root, Side::Right, window, cx);
        }
    }

    /// Os botões do cabeçalho de um terminal (pasta, chip do Git): o app
    /// abre à direita dele; `showing` = já mostra esse terminal, fecha.
    pub(super) fn toggle_app_at(
        &mut self,
        app: App,
        block: &BlockId,
        showing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(app));
        if open && showing {
            return self.close_app(app, window, cx);
        }
        if open {
            return self.focus_app(app, window, cx);
        }
        self.open_app(app, Anchor::Block(block.clone()), Side::Right, window, cx);
    }

    /// Ctrl+Shift+E: com apps na aba, esconde todos; sem, devolve os
    /// escondidos ou abre o último app usado na borda da direita.
    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.active.clone() else {
            return;
        };
        let k = dock_key(&key);
        if let Some(dock) = self.panel.docks.remove(&k) {
            self.panel.stash.insert(k, dock);
            self.save_docks(cx);
            self.focus_terminal(window, cx);
            cx.notify();
            return;
        }
        match self.panel.stash.remove(&k) {
            Some(dock) => {
                let first = dock.items.first().map(|p| p.app);
                self.panel.docks.insert(k, dock);
                self.save_docks(cx);
                if let Some(app) = first {
                    self.focus_app(app, window, cx);
                }
                cx.notify();
            }
            None => {
                let app = from_config(self.config.panel.tab);
                self.open_app(app, Anchor::Root, Side::Right, window, cx);
            }
        }
    }

    /// Maximiza `app` na aba ativa (ou volta).
    pub(super) fn zoom_app(&mut self, app: App, cx: &mut Context<Self>) {
        let Some(key) = self.active.clone() else {
            return;
        };
        self.edit_dock(
            &key,
            |d| {
                d.zoomed = if d.zoomed == Some(app) {
                    None
                } else {
                    Some(app)
                }
            },
            cx,
        );
    }

    /// Põe o foco em `app` (a vista nasce se preciso).
    pub(super) fn focus_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.ensure_panel(window, cx);
        if let Some(handle) = view.update(cx, |p, cx| p.focus_of(app, window, cx)) {
            window.focus(&handle, cx);
        }
        self.panel.focused = Some(app);
        cx.notify();
    }

    fn docks_file(&self, cx: &Context<Self>) -> Option<PathBuf> {
        let paths = self.live.read(cx).store().paths()?;
        Some(paths.state_dir().join("docks.json"))
    }

    /// Lê os apps de cada aba (uma vez, no primeiro quadro).
    pub(super) fn load_docks(&mut self, cx: &Context<Self>) {
        if std::mem::replace(&mut self.panel.loaded, true) {
            return;
        }
        let Some(text) = self
            .docks_file(cx)
            .and_then(|f| std::fs::read_to_string(f).ok())
        else {
            return;
        };
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&text) else {
            tracing::warn!("docks.json ilegível; os apps começam vazios");
            return;
        };
        for (k, v) in map {
            let dock = Dock::from_json(&v);
            if !dock.is_empty() {
                self.panel.docks.insert(k, dock);
            }
        }
    }

    /// Grava os apps de cada aba (abas fechadas de hosts conectados saem).
    fn save_docks(&mut self, cx: &Context<Self>) {
        let alive: std::collections::HashSet<String> =
            self.ws.all_tabs().iter().map(dock_key).collect();
        // Host ainda conectando não tem as abas: o dele fica.
        let hosts: Vec<String> = self
            .ws
            .hosts
            .iter()
            .filter(|h| matches!(h.status, crate::workspace::HostStatus::Online))
            .map(|h| h.id.clone())
            .collect();
        self.panel.docks.retain(|k, _| {
            let host = k.split(SEP).next().unwrap_or_default();
            alive.contains(k) || !hosts.iter().any(|h| h == host)
        });
        let Some(file) = self.docks_file(cx) else {
            return;
        };
        let text = docks_to_json(self.panel.docks.iter().map(|(k, d)| (k.clone(), d))).to_string();
        cx.background_spawn(async move {
            if let Err(e) = std::fs::write(&file, text) {
                tracing::warn!(error = %e, "gravar docks.json falhou");
            }
        })
        .detach();
    }
}
