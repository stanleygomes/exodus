//! A janela (DESIGN.md "Janela principal"): barra de título própria,
//! lateral host → sessões → abas e o terminal da aba ativa num cartão
//! inset. O estado mora no modelo sem GPUI (`crate::workspace`); aqui só
//! a conexão (`hub`), as abas vivas (`tabs`), as ações (`actions`) e o
//! desenho (`chrome`, `sidebar`, `rows`, `card`, `search`, `menu`).

mod actions;
mod agent_titles;
mod agents;
mod attention;
mod badge;
mod card;
pub(crate) mod chrome;
mod confirm;
mod diff_card;
mod drag;
mod editors;
mod fleet;
mod git_chip;
mod hidden;
pub(crate) mod history_tip;
mod host_status;
mod hub;
pub mod keys;
pub mod live;
mod menu;
mod notes;
mod pane;
mod pane_card;
mod pane_drag;
mod pane_narrow;
mod panel;
mod panes;
mod path_open;
mod quit;
mod rows;
mod search;
mod settings_link;
mod side_search;
mod sidebar;
mod strip_tip;
pub mod tabs;
mod tabstrip;
pub mod theme;
mod tour;
mod tour_shots;
pub(crate) mod traffic;

use exodus_core::config::{Config, GlassMode, Paths};
use exodus_core::keymap::Keymap;
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, TaskExt, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div,
    prelude::FluentBuilder, px, size,
};

use crate::connection::Pick;
use crate::settings::live::LiveConfig;
use crate::settings::window::SettingsWindow;
use crate::terminal_view::font::TermFont;
use crate::workspace::order::SortPrefs;
use crate::workspace::{TabKey, Workspace};
use theme::{UI_FONT, WINDOW_BG};

/// ID do host local no modelo.
pub const LOCAL_HOST: &str = "local";
/// Altura da barra de título.
const TITLEBAR_H: f32 = 38.0;
/// Largura da lateral.
const SIDEBAR_W: f32 = 264.0;

/// O que a janela mostra e o estado da casca.
pub struct Root {
    ws: Workspace,
    prefs: SortPrefs,
    config: Config,
    keymap: Keymap,
    hosts: Vec<hub::HostConn>,
    /// Lista de hosts do Rex principal e a tela Hosts (M8).
    fleet: fleet::Fleet,
    views: live::Lru<live::PaneKey, live::TabView>,
    /// Aba na tela.
    active: Option<TabKey>,
    /// Aba a mostrar no próximo desenho (de tarefas sem `Window`).
    want: Option<TabKey>,
    /// Aba criada/reaberta por nós: foca quando chegar no modelo.
    pending: Option<TabKey>,
    /// Para onde ir se a aba ativa sumir.
    fallback: Option<TabKey>,
    /// `--session` pedido na linha de comando.
    initial: Option<String>,
    /// Já criou a sessão padrão (server vazio).
    created_default: bool,
    /// Fechamentos que dá para desfazer nesta execução.
    closed: usize,
    /// A lateral em cache (só se refaz quando a raiz muda).
    side_pane: Option<gpui::Entity<pane::SidebarPane>>,
    _self_sub: Option<Subscription>,
    /// A janela tem o foco do sistema (só então a aba ativa conta como
    /// vista).
    window_active: bool,
    activation_sub: Option<Subscription>,
    sidebar: bool,
    search: Option<search::Search>,
    /// Confirmação de fechar a sessão aberta.
    confirm: Option<confirm::Confirm>,
    menu: bool,
    /// Títulos de conversa do Antigravity (vigia e último conjunto).
    agent_titles: agent_titles::AgentTitles,
    /// O multiplexador (painéis lado a lado).
    panes: panes::Panes,
    font: TermFont,
    glass: bool,
    focus: FocusHandle,
    window_title: SharedString,
    view_error: Option<SharedString>,
    bench: Option<crate::bench::Config>,
    /// Já começou (ou não vai ter) o passeio do `EXODUS_TOUR`, lido uma
    /// vez na abertura.
    toured: bool,
    /// Notificações, dock, histórico e relógio dos agentes.
    agent: agents::AgentShell,
    /// A checagem de abas escondidas inundando está ligada (`hidden`).
    hidden_watch: bool,
    /// Raio dos cantos externos neste quadro (0 = maximizada ou colada).
    corner: f32,
    /// O config ao vivo (`settings_link`).
    live: gpui::Entity<LiveConfig>,
    settings_subs: Vec<Subscription>,
    /// As Configurações abertas por cima (e a escuta do fechar).
    settings: Option<(gpui::Entity<SettingsWindow>, gpui::Subscription)>,
    /// Trava de suspensão.
    power: crate::power::Power,
    /// Família detectada para a fonte "monospace" do config.
    auto_family: SharedString,
    /// Zoom da fonte nesta execução (Ctrl+Shift+= / -).
    zoom: f32,
    /// Painel direito (Git · Notas), criado no primeiro uso.
    panel: panel::PanelSlot,
    /// Abas de editor (vistas e a lista salva).
    editors: editors::EditorSlot,
    /// A barra de abas (lateral recolhida).
    strip: tabstrip::Strip,
}

impl Root {
    fn new(
        endpoint: exodus_proto::Endpoint,
        pick: &Pick,
        font: TermFont,
        boot: Boot,
        live: gpui::Entity<LiveConfig>,
        cx: &mut Context<Self>,
    ) -> Self {
        let Boot { bench, .. } = boot;
        let config = live.read(cx).config().clone();
        let mut ws = Workspace::new();
        ws.add_host(LOCAL_HOST, &local_label(&config));
        let fleet = fleet::Fleet::new(config.hosts.clone(), cx);
        let mut root = Self {
            ws,
            fleet,
            prefs: SortPrefs::from_config(&config.sessions),
            keymap: Keymap::from_overrides(&config.keybindings),
            panel: panel::PanelSlot::new(config.panel.width),
            glass: config.appearance.glass == GlassMode::On,
            config,
            hosts: vec![hub::HostConn::new(LOCAL_HOST, endpoint)],
            views: live::Lru::new(live::MAX_LIVE_TERMINALS),
            active: None,
            want: None,
            pending: None,
            fallback: None,
            initial: pick.session.clone(),
            created_default: false,
            closed: 0,
            side_pane: None,
            _self_sub: None,
            window_active: true,
            activation_sub: None,
            sidebar: true,
            search: None,
            confirm: None,
            menu: false,
            panes: panes::Panes::default(),
            agent_titles: agent_titles::AgentTitles::default(),
            focus: cx.focus_handle(),
            window_title: SharedString::default(),
            view_error: None,
            bench,
            toured: std::env::var("EXODUS_TOUR")
                .map_or(true, |v| !matches!(v.as_str(), "1" | "panel" | "shots")),
            agent: agents::AgentShell::default(),
            hidden_watch: false,
            corner: 0.0,
            auto_family: font.family.clone(),
            font,
            live,
            settings_subs: Vec::new(),
            settings: None,
            power: crate::power::Power::default(),
            zoom: 0.0,
            editors: editors::EditorSlot::load(),
            strip: tabstrip::Strip::default(),
        };
        root.connect_host(LOCAL_HOST, None, cx);
        root.fleet_init(cx);
        root.attach_side_pane(cx);
        root
    }

    /// A lateral em cache, refeita quando a raiz muda.
    fn attach_side_pane(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let pane = cx.new(|_| pane::SidebarPane::new(weak));
        self._self_sub = Some(cx.observe_self(|r: &mut Self, cx| {
            if let Some(pane) = &r.side_pane {
                pane.update(cx, |_, cx| cx.notify());
            }
        }));
        self.side_pane = Some(pane);
    }

    /// Acompanha o foco da janela: "não visto" só some com ela ativa.
    fn watch_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_active = window.is_window_active();
        self.activation_sub = Some(cx.observe_window_activation(window, |r, window, cx| {
            r.window_active = window.is_window_active();
            if r.window_active
                && let Some(active) = r.active.clone()
            {
                r.ws.mark_seen(&active);
                cx.notify();
            }
        }));
    }

    fn sync_window_title(&mut self, window: &mut Window) {
        let title: SharedString = match self.active.as_ref().and_then(|k| self.ws.tab(k)) {
            Some(tab) if !tab.title.is_empty() => tab.title.clone().into(),
            Some(tab) => crate::workspace::order::display_name(tab).to_owned().into(),
            None => SharedString::default(),
        };
        if title != self.window_title {
            let text = if title.is_empty() {
                "Exodus".to_owned() // no-i18n: nome do app
            } else {
                format!("{title} — Exodus")
            };
            window.set_window_title(&text);
            self.window_title = title;
        }
    }
}

/// Nome do host local: o dado em Configurações › Hosts
/// (`this_machine_label`) ou, vazio, o da máquina.
fn local_label(config: &Config) -> String {
    let named = config.hosts.this_machine_label.trim();
    if !named.is_empty() {
        return named.to_owned();
    }
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_owned())
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(key) = self.want.take() {
            self.activate(&key, window, cx);
        }
        self.open_waiting_editor(window, cx);
        self.sync_window_title(window);
        self.focus_confirm(window, cx);
        self.agents_frame(window, cx);
        self.sync_git(window, cx);
        self.maybe_tour(window, cx);
        self.fleet_frame(window, cx);
        self.follow_strip();
        self.ensure_pane_views(window, cx);
        let (outer, inner, corner) = chrome::window_frame(window);
        self.corner = corner;
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::solid(WINDOW_BG))
            .rounded_r(px(corner))
            .when(!self.sidebar, |d| d.rounded_l(px(corner)))
            // Lateral aberta: sem barra; os botões da janela ficam no topo
            // da lateral e só uma faixa da margem arrasta a janela.
            .map(|d| {
                if self.sidebar {
                    d.child(chrome::draggable(
                        div().flex_none().h(px(theme::CARD_MARGIN)),
                    ))
                } else {
                    d.child(self.main_titlebar(window, cx))
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.card(cx))
                    .children(self.panel_area(window, cx)),
            );
        let content = inner
            .id("root")
            .flex()
            .flex_row()
            .font_family(UI_FONT)
            .text_color(theme::color(theme::TEXT))
            .track_focus(&self.focus)
            .key_context("Exodus")
            .capture_key_down(cx.listener(Self::on_capture_key))
            .map(|d| self.drag_listeners(d, cx))
            .when_some(self.side_pane.as_ref().filter(|_| self.sidebar), |d, p| {
                d.child(pane::cached(p))
            })
            .child(main)
            .when(self.menu, |d| d.child(self.sort_menu(cx)))
            .when(self.search.is_some(), |d| d.child(self.search_panel(cx)))
            .when(self.confirm.is_some(), |d| d.child(self.confirm_panel(cx)))
            .children(self.settings_overlay(cx));
        outer.child(content).children(chrome::resize_edges(window))
    }
}

/// Abre a janela. Erro ao abrir fica no log.
pub fn open_window(endpoint: exodus_proto::Endpoint, pick: Pick, font: TermFont, cx: &mut App) {
    crate::fonts::load(cx);
    let mut boot = Boot::load();
    let bounds = Bounds::centered(None, window_size(boot.bench.as_ref()), cx);
    let paths = boot.paths.take();
    let dark = settings_link::appearance_is_dark(cx.window_appearance());
    let live = cx.new(|cx| LiveConfig::new(paths, dark, cx));
    // Vidro forçado já abre translúcido; o Automático espera a detecção.
    let glass = live.read(cx).config().appearance.glass == GlassMode::On;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Exodus".into()), // no-i18n: nome do app
            ..Default::default()
        }),
        app_id: Some("dev.exodus.Exodus".into()),
        window_decorations: Some(WindowDecorations::Client),
        window_background: if glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        },
        window_min_size: Some(size(px(480.0), px(320.0))),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let root = cx.new(|cx| Root::new(endpoint, &pick, font, boot, live, cx));
        root.update(cx, |r, cx| {
            r.watch_activation(window, cx);
            r.link_settings(window, cx);
            r.guard_close(window, cx);
        });
        let focus = root.read(cx).focus.clone();
        window.focus(&focus, cx);
        root
    });
    opened.detach_and_log_err(cx);
}

/// O que se lê uma vez só na abertura: caminhos e o modo benchmark (o
/// `config.toml` é da `LiveConfig`).
struct Boot {
    paths: Option<Paths>,
    bench: Option<crate::bench::Config>,
}

impl Boot {
    fn load() -> Self {
        Self {
            paths: Paths::from_env().ok(),
            bench: crate::bench::Config::from_env(),
        }
    }
}

/// Tamanho inicial; no modo benchmark, o da grade alvo (ultrawide).
fn window_size(bench: Option<&crate::bench::Config>) -> gpui::Size<gpui::Pixels> {
    match bench {
        Some(_) => crate::bench::window_size(),
        None => size(px(1100.0), px(680.0)),
    }
}
