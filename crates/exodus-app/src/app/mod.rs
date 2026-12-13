//! A janela (DESIGN.md "Janela principal"): barra de título própria,
//! lateral host → sessões → abas e o terminal da aba ativa num cartão
//! inset. O estado mora no modelo sem GPUI (`crate::workspace`); aqui só
//! a conexão (`hub`), as abas vivas (`tabs`), as ações (`actions`) e o
//! desenho (`chrome`, `sidebar`, `rows`, `card`, `search`, `menu`).

mod actions;
mod agents;
mod attention;
mod card;
mod chrome;
mod confirm;
mod drag;
mod hidden;
mod history_tip;
mod hub;
pub mod keys;
mod menu;
mod pane;
mod rows;
mod search;
mod sidebar;
pub mod tabs;
pub mod theme;
mod tour;

use exodus_core::config::{Config, Paths};
use exodus_core::keymap::Keymap;
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, TaskExt, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div,
    prelude::FluentBuilder, px, rgb, size,
};

use crate::connection::Pick;
use crate::terminal_view::font::TermFont;
use crate::workspace::order::SortPrefs;
use crate::workspace::{TabKey, Workspace};
use theme::{UI_FONT, WINDOW_BG};

/// ID do host local no modelo.
pub const LOCAL_HOST: &str = "local";
/// Altura da barra de título.
const TITLEBAR_H: f32 = 38.0;
/// Largura da lateral.
const SIDEBAR_W: f32 = 248.0;

/// O que a janela mostra e o estado da casca.
pub struct Root {
    ws: Workspace,
    prefs: SortPrefs,
    config: Config,
    paths: Option<Paths>,
    keymap: Keymap,
    hosts: Vec<hub::HostConn>,
    views: tabs::Lru<tabs::TabView>,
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
}

impl Root {
    fn new(
        endpoint: exodus_proto::Endpoint,
        pick: &Pick,
        font: TermFont,
        boot: Boot,
        cx: &mut Context<Self>,
    ) -> Self {
        let Boot {
            config,
            paths,
            bench,
        } = boot;
        let mut ws = Workspace::new();
        ws.add_host(LOCAL_HOST, &local_label());
        let mut root = Self {
            ws,
            prefs: SortPrefs::from_config(&config.sessions),
            keymap: Keymap::from_overrides(&config.keybindings),
            glass: theme::glass_available(&config),
            config,
            paths,
            hosts: vec![hub::HostConn::new(LOCAL_HOST, endpoint)],
            views: tabs::Lru::new(tabs::MAX_LIVE_TERMINALS),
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
            font,
            focus: cx.focus_handle(),
            window_title: SharedString::default(),
            view_error: None,
            bench,
            toured: std::env::var("EXODUS_TOUR").map_or(true, |v| v != "1"),
            agent: agents::AgentShell::default(),
            hidden_watch: false,
            corner: 0.0,
        };
        root.connect_host(LOCAL_HOST, None, cx);
        let weak = cx.entity().downgrade();
        let pane = cx.new(|_| pane::SidebarPane::new(weak));
        root._self_sub = Some(cx.observe_self(|r: &mut Self, cx| {
            if let Some(pane) = &r.side_pane {
                pane.update(cx, |_, cx| cx.notify());
            }
        }));
        root.side_pane = Some(pane);
        root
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
                "Exodus".to_owned()
            } else {
                format!("{title} — Exodus")
            };
            window.set_window_title(&text);
            self.window_title = title;
        }
    }
}

/// Nome do host local (o da máquina).
fn local_label() -> String {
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
        self.sync_window_title(window);
        self.focus_confirm(window, cx);
        self.agents_frame(window, cx);
        self.maybe_tour(window, cx);
        let (outer, inner, corner) = chrome::window_frame(window);
        self.corner = corner;
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(WINDOW_BG))
            .rounded_r(px(corner))
            .when(!self.sidebar, |d| d.rounded_l(px(corner)))
            .child(self.main_titlebar(window, cx))
            .child(self.card(cx));
        let content = inner
            .id("root")
            .flex()
            .flex_row()
            .font_family(UI_FONT)
            .text_color(theme::color(theme::TEXT))
            .track_focus(&self.focus)
            .key_context("Exodus")
            .capture_key_down(cx.listener(Self::on_capture_key))
            .when_some(self.side_pane.as_ref().filter(|_| self.sidebar), |d, p| {
                d.child(pane::cached(p))
            })
            .child(main)
            .when(self.menu, |d| d.child(self.sort_menu(cx)))
            .when(self.search.is_some(), |d| d.child(self.search_panel(cx)))
            .when(self.confirm.is_some(), |d| d.child(self.confirm_panel(cx)));
        outer.child(content).children(chrome::resize_edges(window))
    }
}

/// Abre a janela. Erro ao abrir fica no log.
pub fn open_window(endpoint: exodus_proto::Endpoint, pick: Pick, font: TermFont, cx: &mut App) {
    let boot = Boot::load();
    let bounds = Bounds::centered(None, window_size(boot.bench.as_ref()), cx);
    let glass = theme::glass_available(&boot.config);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Exodus".into()),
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
        let root = cx.new(|cx| Root::new(endpoint, &pick, font, boot, cx));
        root.update(cx, |r, cx| r.watch_activation(window, cx));
        let focus = root.read(cx).focus.clone();
        window.focus(&focus, cx);
        root
    });
    opened.detach_and_log_err(cx);
}

/// O que se lê uma vez só na abertura: `config.toml`, caminhos e o modo
/// benchmark.
struct Boot {
    config: Config,
    paths: Option<Paths>,
    bench: Option<crate::bench::Config>,
}

impl Boot {
    fn load() -> Self {
        let paths = Paths::from_env().ok();
        let config = match paths.as_ref().map(Config::load) {
            Some(Ok(loaded)) => loaded.config,
            Some(Err(e)) => {
                tracing::warn!(error = %e, "config.toml ilegível: usando o padrão");
                Config::default()
            }
            None => Config::default(),
        };
        Self {
            config,
            paths,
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
