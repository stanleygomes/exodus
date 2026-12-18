//! A casca ligada ao config ao vivo (M7): cada evento da `LiveConfig`
//! vira mudança na hora, por seção (fonte e tema nos terminais abertos,
//! atalhos no mapa ativo, vidro no fundo da janela, energia na trava),
//! a janela de Configurações (Ctrl+, e ⚙) e a trava de suspensão
//! seguindo os agentes em `working`. "Editar atalhos" e "Abrir
//! config.toml" chegam como `ConfigEvent::OpenFile` e viram aba de editor.

use crate::press::Press;
use std::sync::Arc;

use exodus_core::config::Section;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, Window, WindowAppearance,
    WindowBackgroundAppearance, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::theme;
use crate::motion::MotionExt as _;
use crate::settings::live::{ActiveKeymap, ActiveLook, AutoMono, ConfigEvent, LiveConfig};
use crate::settings::look::Look;
use crate::settings::window::{CloseSettings, InstallUpdate, SettingsWindow, WARN};
use crate::terminal_view::font::TermFont;
use crate::workspace::AgentState;
use crate::workspace::order::SortPrefs;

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
            cx.on_app_quit(|r, cx| {
                r.power.shutdown();
                r.persist_editors(cx);
                async {}
            }),
        ];
        self.apply_keymap(cx);
        self.apply_look(cx);
        self.apply_glass(window, cx);
        self.sync_power(cx);
        if std::env::var("EXODUS_SETTINGS").is_ok_and(|v| v == "1") {
            self.open_settings(window, cx);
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
            ConfigEvent::OpenFile { path, line } => {
                window.activate_window();
                self.open_editor(path.clone(), Some((*line, 1)), None, window, cx);
            }
        }
        self.sync_config_notice(cx);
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
            // `[panel]` é lido na hora em que se usa (lado do cartão, app).
            Section::Panel => {}
            Section::Hosts => self.rename_local(cx),
            Section::Tabs | Section::Notifications => {}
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
        super::theme::follow_mode(&self.config, self.live.read(cx).system_dark(), cx);
        // Cores da casca do tema em uso (chaves `exodus-*`).
        if super::theme::chrome::set(&look.theme.chrome) {
            cx.refresh_windows();
        }
        let font = self.term_font(&look);
        self.font = font.clone();
        cx.set_global(ActiveLook(look.clone()));
        cx.set_global(AutoMono(self.auto_family.clone()));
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
        TermFont::for_look(look, &self.auto_family, self.zoom)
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

    /// Ctrl+, e o ⚙: abre as Configurações por cima do app (já
    /// abertas, só devolve o foco a elas).
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_none() {
            let (live, hosts) = (self.live.clone(), self.fleet.directory.clone());
            let view = cx.new(|cx| SettingsWindow::new(live, hosts, cx));
            let sub = cx.subscribe_in(&view, window, |this, _, _: &CloseSettings, window, cx| {
                this.close_settings(window, cx);
            });
            let install =
                cx.subscribe_in(&view, window, |this, _, e: &InstallUpdate, window, cx| {
                    this.close_settings(window, cx);
                    this.update_to(e.0.clone(), cx);
                });
            self.settings = Some((view, [sub, install]));
        }
        if let Some((view, _)) = &self.settings {
            window.focus(&view.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// O `+` do topo da lateral: Configurações › Hosts, já no adicionar.
    pub(super) fn open_add_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        if let Some((view, _)) = &self.settings {
            view.update(cx, SettingsWindow::start_add_host);
        }
    }

    /// Fecha as Configurações e devolve o foco ao app.
    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// O véu escuro e o painel no meio; clique no véu fecha.
    pub(super) fn settings_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (view, _) = self.settings.as_ref()?;
        Some(
            div()
                .id("settings-backdrop")
                // Sem isto o clique atravessava o véu e chegava aos
                // terminais de trás (dono, 2026-12-14).
                .occlude()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(self.corner))
                .bg(theme::color(super::confirm::scrim(theme::is_light())))
                // no-pointer: clicking outside the panel only closes it.
                .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx)))
                .child(
                    div()
                        .id("settings-panel")
                        // no-pointer: only keeps the click inside the panel.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(view.clone())
                        .sheet_in("settings-sheet"),
                )
                .fade_in("settings-veil", crate::motion::SHEET)
                .into_any_element(),
        )
    }

    /// O ⚙ do rodapé: abre as Configurações; com aviso no `config.toml`
    /// (campo inválido, TOML quebrado, atalho em conflito), um ponto
    /// laranja discreto.
    pub(super) fn settings_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let problems = self.live.read(cx).store().problem_count();
        super::chrome::footer_button("settings", super::chrome::icon::GEAR)
            .relative()
            .tooltip(super::history_tip::text(t!("action.settings")))
            .on_press(cx.listener(|this, _, window, cx| this.open_settings(window, cx)))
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
