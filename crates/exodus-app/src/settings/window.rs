//! A janela de Configurações (DESIGN.md "Configurações", layout do Mac):
//! janela própria, categorias à esquerda, conteúdo em cartões à direita.
//! Cada controle vira um [`Edit`] aplicado na [`LiveConfig`], que grava
//! pelo vigia; a casca recebe o evento e aplica na hora.

use crate::press::Press;
use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, div, prelude::FluentBuilder, px, size,
};

use super::edit::{Edit, apply};
use super::host_form::HostForm;
use super::hosts::HostDirectory;
use super::live::LiveConfig;
use super::widgets::OnClick;
use crate::app::chrome::{self, Side};
use crate::app::theme::{self, HOVER, SELECTED, TEXT, TEXT_DIM, UI_FONT, WINDOW_BG};

mod appearance;
mod general;
mod hosts_page;
mod import_page;
mod info;
mod keys_page;
mod pages;
mod terminal;

/// Categorias (PLAN §7.1), na ordem da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Hosts.
    Hosts,
    /// Aparência.
    Appearance,
    /// Idioma.
    Language,
    /// Terminal.
    Terminal,
    /// Abas.
    Tabs,
    /// Energia.
    Power,
    /// Notificações.
    Notifications,
    /// Atalhos.
    Shortcuts,
    /// Sobre.
    About,
}

impl Page {
    /// Todas, na ordem.
    pub const ALL: [Self; 9] = [
        Self::Hosts,
        Self::Appearance,
        Self::Language,
        Self::Terminal,
        Self::Tabs,
        Self::Power,
        Self::Notifications,
        Self::Shortcuts,
        Self::About,
    ];

    /// Nome na lista (no idioma da interface).
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Hosts => t!("settings.page.hosts"),
            Self::Appearance => t!("settings.page.appearance"),
            Self::Language => t!("settings.page.language"),
            Self::Terminal => t!("settings.page.terminal"),
            Self::Tabs => t!("settings.page.tabs"),
            Self::Power => t!("settings.page.power"),
            Self::Notifications => t!("settings.page.notifications"),
            Self::Shortcuts => t!("settings.page.shortcuts"),
            Self::About => t!("settings.page.about"),
        }
    }

    /// Ícone da categoria (SVG nosso, mesmo traço dos ícones da casca).
    const fn icon(self) -> &'static [u8] {
        macro_rules! ui {
            ($name:literal) => {
                include_bytes!(concat!("../../assets/ui/settings-", $name, ".svg"))
            };
        }
        match self {
            Self::Hosts => ui!("hosts"),
            Self::Appearance => ui!("appearance"),
            Self::Language => ui!("language"),
            Self::Terminal => ui!("terminal"),
            Self::Tabs => ui!("tabs"),
            Self::Power => ui!("power"),
            Self::Notifications => ui!("notifications"),
            Self::Shortcuts => ui!("shortcuts"),
            Self::About => ui!("about"),
        }
    }
}

/// A janela.
pub struct SettingsWindow {
    live: Entity<LiveConfig>,
    page: Page,
    /// Busca da tela Atalhos.
    query: String,
    /// "Importar do VS Code" aberto (a prévia).
    import: Option<super::import::ImportState>,
    /// Resultado da última importação.
    import_done: Option<String>,
    hosts: Entity<HostDirectory>,
    /// Formulário da tela Hosts (adicionar/renomear) aberto.
    form: Option<HostForm>,
    /// Host com o "Remover" pedindo confirmação.
    confirm_remove: Option<String>,
    /// Edições concluídas já vistas (fecha o formulário quando muda).
    seen_done: u64,
    /// Famílias mono instaladas (lidas ao abrir).
    fonts: Vec<String>,
    focus: FocusHandle,
    _subs: [Subscription; 2],
}

const SIDE_W: f32 = 200.0;
const TOP_H: f32 = 44.0;

impl SettingsWindow {
    fn new(live: Entity<LiveConfig>, hosts: Entity<HostDirectory>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&live, |_, _, cx| cx.notify());
        let host_sub = cx.observe(&hosts, Self::hosts_changed);
        let fonts = cx.background_spawn(async { pages::mono_families() });
        cx.spawn(async move |this, cx| {
            let fonts = fonts.await;
            let _ = this.update(cx, |w, cx| {
                w.fonts = fonts;
                cx.notify();
            });
        })
        .detach();
        Self {
            live,
            page: Page::Appearance,
            query: String::new(),
            import: None,
            import_done: None,
            seen_done: hosts.read(cx).done(),
            hosts,
            form: None,
            confirm_remove: None,
            fonts: Vec::new(),
            focus: cx.focus_handle(),
            _subs: [sub, host_sub],
        }
    }

    /// Um clique que aplica `edit`.
    pub(crate) fn on(&self, edit: Edit, cx: &mut Context<Self>) -> OnClick {
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            let edit = edit.clone();
            this.live
                .update(cx, |l, cx| l.edit(|c| apply(&edit, c), cx));
        }))
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::Appearance {
            self.live.update(cx, LiveConfig::reload_themes);
        }
        self.page = page;
        cx.notify();
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let plain = !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform);
        if self.page == Page::Hosts && self.form.is_some() {
            return self.form_key(e, cx);
        }
        match k.key.as_str() {
            "escape" if self.query.is_empty() => window.remove_window(),
            "escape" => self.query.clear(),
            "w" if k.modifiers.control => window.remove_window(),
            _ if self.page != Page::Shortcuts => return,
            "backspace" => {
                self.query.pop();
            }
            _ if plain => {
                if let Some(text) = &k.key_char {
                    self.query.push_str(text);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut list = div().flex().flex_col().gap(px(2.0)).px(px(8.0));
        for page in Page::ALL {
            let on = page == self.page;
            list = list.child(
                div()
                    .id(ElementId::NamedInteger("settings-page".into(), page as u64))
                    .h(px(30.0))
                    .px(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(theme::PILL_RADIUS))
                    .when(on, |d| d.bg(theme::color(SELECTED)))
                    .when(!on, |d| d.hover(|s| s.bg(theme::color(HOVER))))
                    .on_press(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                    .child(
                        gpui::svg()
                            .data(page.icon())
                            .flex_none()
                            .size(px(16.0))
                            .text_color(theme::color(if on { TEXT } else { TEXT_DIM })),
                    )
                    .child(div().flex_1().child(page.title())),
            );
        }
        list
    }

    /// Rodapé da lista: t!("settings.open_config") numa aba do editor.
    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("open-config")
            .m(px(8.0))
            .h(px(28.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .rounded(px(theme::PILL_RADIUS))
            .text_size(px(12.0))
            .text_color(theme::color(TEXT_DIM))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_press(cx.listener(|this, _, _, cx| {
                this.live.update(cx, LiveConfig::open_config_file);
            }))
            .child(t!("settings.open_config"))
    }

    fn top_bar(&self, side: Side, window: &Window, cx: &App) -> gpui::Div {
        let buttons = chrome::window_buttons(side, window, cx);
        chrome::draggable(
            div()
                .h(px(TOP_H))
                .flex_none()
                .flex()
                .flex_row()
                .items_center(),
        )
        .when(side == Side::Right, |d| d.child(div().flex_1()))
        .children(buttons)
    }
}

/// Laranja dos avisos (o mesmo do `blocked`).
pub(crate) const WARN: u32 = 0xf5_9e0bff;

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (outer, inner, corner) = chrome::window_frame(window);
        let side = div()
            .w(px(SIDE_W))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .child(self.top_bar(Side::Left, window, cx))
            .child(self.nav(cx))
            .child(div().flex_1())
            .child(self.footer(cx));
        let body: AnyElement = self.page_body(cx);
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::solid(theme::CARD_BG))
            .rounded_r(px(corner))
            .child(
                self.top_bar(Side::Right, window, cx).child(
                    div()
                        .absolute()
                        .left(px(24.0))
                        .text_size(px(15.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(self.page.title()),
                ),
            )
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .pb(px(24.0))
                    .child(body),
            );
        let content = inner
            .id("settings")
            .flex()
            .flex_row()
            .bg(theme::solid(WINDOW_BG))
            .font_family(UI_FONT)
            .text_size(px(13.0))
            .text_color(theme::color(theme::TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .child(side)
            .child(main);
        outer.child(content).children(chrome::resize_edges(window))
    }
}

/// Traz a janela aberta para a frente; `false` se ela já fechou.
pub fn raise(handle: WindowHandle<SettingsWindow>, cx: &mut App) -> bool {
    handle
        .update(cx, |_, window, _| window.activate_window())
        .is_ok()
}

/// Abre a janela; a tarefa devolve o handle (para não abrir duas).
pub fn open(
    live: Entity<LiveConfig>,
    hosts: Entity<HostDirectory>,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<SettingsWindow>>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(780.0), px(560.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(t!("settings.window_title").into()),
            ..Default::default()
        }),
        app_id: Some("dev.exodus.Exodus".into()),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(600.0), px(400.0))),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| SettingsWindow::new(live, hosts, cx));
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        view
    })
}
