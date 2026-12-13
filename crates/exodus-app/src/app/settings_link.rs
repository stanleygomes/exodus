//! A casca ligada ao config ao vivo (M7): cada evento da `LiveConfig`
//! vira mudança na hora, por seção (fonte e tema nos terminais abertos,
//! atalhos no mapa ativo, vidro no fundo da janela, energia na trava),
//! a janela de Configurações (Ctrl+, e ⚙) e a trava de suspensão
//! seguindo os agentes em `working`.

use std::sync::Arc;

use exodus_core::config::Section;
use gpui::{
    Context, Entity, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    WindowAppearance, WindowBackgroundAppearance, div, prelude::FluentBuilder, px,
};

use super::Root;
use crate::settings::live::{ActiveKeymap, ActiveLook, ConfigEvent, LiveConfig};
use crate::settings::look::{Look, font_for};
use crate::settings::window::{self as settings_window, HostLine, WARN};
use crate::terminal_view::font::TermFont;
use crate::workspace::order::SortPrefs;
use crate::workspace::{AgentState, HostStatus};

/// Passo do Ctrl+Shift+= / Ctrl+Shift+- (não gravado no config).
const ZOOM_STEP: f32 = 1.0;

/// O sistema está no modo escuro?
#[must_use]
pub fn appearance_is_dark(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

impl Root {
    /// Na abertura: assina o config, o modo do sistema e o fim do app, e
    /// aplica o estado inicial.
    pub(super) fn link_settings(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let live = self.live.clone();
        self.settings_subs = vec![
            cx.subscribe_in(&live, window, |r, _, event, window, cx| {
                r.on_config(event, window, cx);
            }),
            cx.observe_window_appearance(window, |r, window, cx| {
                let dark = appearance_is_dark(window.appearance());
                r.live.update(cx, |l, cx| l.set_system_dark(dark, cx));
            }),
            cx.on_app_quit(|r, _| {
                r.power.shutdown();
                async {}
            }),
        ];
        self.apply_keymap(cx);
        self.apply_look(cx);
        self.apply_glass(window, cx);
        self.sync_power(cx);
        if std::env::var("EXODUS_SETTINGS").is_ok_and(|v| v == "1") {
            self.open_settings(cx);
        }
    }

    fn on_config(
        &mut self,
        event: &ConfigEvent,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.config = self.live.read(cx).config().clone();
        match event {
            ConfigEvent::Sections(sections) => {
                for s in sections {
                    self.apply_section(*s, window, cx);
                }
            }
            ConfigEvent::Scheme => self.apply_look(cx),
            ConfigEvent::Glass => self.apply_glass(window, cx),
            ConfigEvent::Warnings => {}
        }
        cx.notify();
    }

    fn apply_section(&mut self, s: Section, window: &mut gpui::Window, cx: &mut Context<Self>) {
        match s {
            Section::Appearance => {
                self.apply_look(cx);
                self.apply_glass(window, cx);
            }
            Section::Terminal => self.apply_look(cx),
            Section::Keybindings => self.apply_keymap(cx),
            Section::Sessions => self.prefs = SortPrefs::from_config(&self.config.sessions),
            Section::Power => self.sync_power(cx),
            Section::Panel => self.panel_config_changed(),
            Section::Tabs | Section::Notifications | Section::Hosts => {}
        }
    }

    fn apply_keymap(&mut self, cx: &mut Context<Self>) {
        let keymap = self.live.read(cx).store().keymap().clone();
        cx.set_global(ActiveKeymap(Arc::new(keymap.clone())));
        self.keymap = keymap;
    }

    /// Fonte e tema em todos os terminais abertos (e nos que abrirem).
    pub(super) fn apply_look(&mut self, cx: &mut Context<Self>) {
        let look = self.live.read(cx).look();
        let font = self.term_font(&look);
        self.font = font.clone();
        cx.set_global(ActiveLook(look.clone()));
        let views: Vec<_> = self
            .views
            .iter()
            .filter_map(|(_, v)| v.terminal().cloned())
            .collect();
        for view in views {
            view.update(cx, |v, cx| v.set_look(&look, font.clone(), cx));
        }
    }

    fn term_font(&self, look: &Look) -> TermFont {
        if self.bench.is_some() {
            return self.font.clone();
        }
        let (family, size) = font_for(look, &self.auto_family, self.zoom);
        TermFont {
            family: family.into(),
            size,
        }
    }

    /// Ctrl+Shift+= / - / 0: zoom só nesta execução.
    pub(super) fn zoom_font(&mut self, step: Option<f32>, cx: &mut Context<Self>) {
        self.zoom = step.map_or(0.0, |s| self.zoom + s * ZOOM_STEP);
        self.apply_look(cx);
    }

    fn apply_glass(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let translucent = self.live.read(cx).translucent();
        if translucent != self.glass {
            self.glass = translucent;
            window.set_background_appearance(if translucent {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            });
            tracing::info!(translucent, "vidro");
        }
    }

    /// Algum agente em `working` em qualquer aba de qualquer host?
    fn agent_working(&self) -> bool {
        self.ws
            .hosts
            .iter()
            .flat_map(|h| &h.sessions)
            .flat_map(|s| &s.tabs)
            .any(|t| t.agent == Some(AgentState::Working))
    }

    /// Pede ou solta a trava de suspensão conforme a opção e os agentes.
    pub(super) fn sync_power(&mut self, cx: &Context<Self>) {
        let working = self.agent_working();
        self.power
            .update(&self.live.read(cx).config().power, working);
    }

    /// Ctrl+, e o ⚙: abre a janela (ou traz a aberta para a frente).
    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.settings_win
            && settings_window::raise(handle, cx)
        {
            return;
        }
        let task = settings_window::open(self.live.clone(), self.host_lines(), cx);
        cx.spawn(async move |this, cx| match task.await {
            Ok(handle) => {
                let _ = this.update(cx, |r, _| r.settings_win = Some(handle));
            }
            Err(e) => tracing::warn!(error = %e, "janela de Configurações não abriu"),
        })
        .detach();
    }

    fn host_lines(&self) -> Vec<HostLine> {
        self.ws
            .hosts
            .iter()
            .map(|h| HostLine {
                label: h.label.clone(),
                address: self
                    .hosts
                    .iter()
                    .find(|c| c.id == h.id)
                    .map(|c| address(&c.endpoint))
                    .unwrap_or_default(),
                status: match &h.status {
                    HostStatus::Connecting => "conectando…".to_owned(),
                    HostStatus::Online => "conectado".to_owned(),
                    HostStatus::Offline(e) => format!("fora do ar: {e}"),
                },
            })
            .collect()
    }

    /// O ⚙ do rodapé: abre as Configurações; com aviso no `config.toml`
    /// (campo inválido, TOML quebrado, atalho em conflito), um ponto
    /// laranja discreto.
    pub(super) fn settings_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let problems = self.live.read(cx).store().problem_count();
        super::chrome::icon_button("settings", "⚙")
            .relative()
            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)))
            .when(problems > 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(3.0))
                        .right(px(3.0))
                        .size(px(6.0))
                        .rounded_full()
                        .bg(super::theme::color(WARN)),
                )
            })
    }

    /// A entidade do config (testes de integração da casca).
    #[must_use]
    pub fn live(&self) -> &Entity<LiveConfig> {
        &self.live
    }
}

fn address(e: &exodus_proto::Endpoint) -> String {
    match e {
        exodus_proto::Endpoint::Unix(p) => format!("unix://{}", p.display()),
        exodus_proto::Endpoint::Https(u) | exodus_proto::Endpoint::HttpsWithCa { url: u, .. } => {
            u.clone()
        }
    }
}
