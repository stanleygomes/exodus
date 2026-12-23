//! As Configurações (DESIGN.md "Configurações", layout do Mac): painel
//! por cima da janela principal, com véu escuro atrás (dono, 2026-12-14:
//! a janela própria se misturava com o app atrás, sem contraste);
//! categorias à esquerda, conteúdo em cartões à direita.
//! Cada controle vira um [`Edit`] aplicado na [`LiveConfig`], que grava
//! pelo vigia; a casca recebe o evento e aplica na hora.

use crate::motion::MotionExt as _;
use crate::press::Press;
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
    relative,
};

use super::edit::{Edit, apply};
use super::host_form::HostForm;
use super::hosts::HostDirectory;
use super::live::LiveConfig;
use super::widgets::OnClick;
use crate::app::theme::{self, HOVER, TEXT, TEXT_DIM, UI_FONT, WINDOW_BG};

mod agents_page;
mod appearance;
mod files;
mod general;
mod hosts_page;
mod import_page;
pub(crate) mod info;
mod keys_page;
mod mode;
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
    /// Agentes de IA (a skill do Exodus).
    Agents,
    /// Arquivos.
    Files,
    /// Sobre.
    About,
}

impl Page {
    /// Todas, na ordem.
    pub const ALL: [Self; 11] = [
        Self::Hosts,
        Self::Appearance,
        Self::Language,
        Self::Terminal,
        Self::Tabs,
        Self::Power,
        Self::Notifications,
        Self::Shortcuts,
        Self::Agents,
        Self::Files,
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
            Self::Agents => t!("settings.page.agents"),
            Self::Files => t!("settings.page.files"),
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
            Self::Agents => ui!("agents"),
            Self::Files => ui!("files"),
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
    /// O "Verificar atualizações" do Sobre.
    update: info::UpdateState,
    /// Recado da tela Agentes (copiado, erro ao gravar).
    skill_note: Option<gpui::SharedString>,
    _subs: [Subscription; 2],
}

const SIDE_W: f32 = 200.0;
const TOP_H: f32 = 44.0;
/// Tamanho do painel (encolhe com a janela, até 92%/90%).
const PANEL_W: f32 = 780.0;
const PANEL_H: f32 = 560.0;
/// Raio do painel.
const RADIUS: f32 = 14.0;

/// Pede para fechar as Configurações (Esc, Ctrl+W, o ×, clique fora).
pub struct CloseSettings;

impl EventEmitter<CloseSettings> for SettingsWindow {}

/// O "Atualizar" do Sobre: instalar esta versão (o app fecha as
/// Configurações e roda o instalador).
pub struct InstallUpdate(pub exodus_core::update::Release);

impl EventEmitter<InstallUpdate> for SettingsWindow {}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsWindow {
    /// O painel, para a janela principal mostrar por cima.
    pub fn new(
        live: Entity<LiveConfig>,
        hosts: Entity<HostDirectory>,
        cx: &mut Context<Self>,
    ) -> Self {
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
            update: info::UpdateState::Idle,
            skill_note: None,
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

    /// Vai para Hosts com o formulário de adicionar aberto (o `+` do
    /// topo da lateral; dono, 2026-12-14).
    pub fn start_add_host(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Hosts;
        self.confirm_remove = None;
        self.form = Some(HostForm::add());
        cx.notify();
    }

    /// Escolher o passo `i` de um slider aplica `edit(i)`.
    pub(crate) fn pick(&self, edit: impl Fn(usize) -> Edit + 'static) -> super::slider::Pick {
        let live = self.live.clone();
        std::rc::Rc::new(move |i, _, cx| {
            let edit = edit(i);
            live.update(cx, |l, cx| l.edit(|c| apply(&edit, c), cx));
        })
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::Appearance {
            self.live.update(cx, LiveConfig::reload_themes);
        }
        if page == Page::About {
            self.check_update(cx);
        }
        self.page = page;
        cx.notify();
    }

    fn on_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let plain = !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform);
        if self.page == Page::Hosts && self.form.is_some() {
            return self.form_key(e, cx);
        }
        match k.key.as_str() {
            "escape" if self.query.is_empty() => cx.emit(CloseSettings),
            "escape" => self.query.clear(),
            "w" if k.modifiers.control => cx.emit(CloseSettings),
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
                    .when(on, |d| {
                        d.bg(theme::color(theme::ROW_SELECTED))
                            .text_color(theme::on_selected(TEXT))
                    })
                    .when(!on, |d| d.hover(|s| s.bg(theme::color(HOVER))))
                    .on_press(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                    .child(
                        gpui::svg()
                            .data(page.icon())
                            .flex_none()
                            .size(px(16.0))
                            .text_color(if on {
                                theme::on_selected(TEXT)
                            } else {
                                theme::color(TEXT_DIM)
                            }),
                    )
                    .child(div().flex_1().child(page.title())),
            );
        }
        list
    }

    /// Coluna da esquerda: fechar, categorias e o config.toml.
    fn side(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let on_close = cx.listener(|_, _, _, cx| cx.emit(CloseSettings));
        let close = crate::app::traffic::close_dot("settings-close", window, cx, on_close);
        div()
            .w(px(SIDE_W))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            // Fechar como a janela: a bolinha vermelha no canto de cima à
            // esquerda (dono, 2026-12-14).
            .child(
                div()
                    .h(px(TOP_H))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .child(close),
            )
            .child(self.nav(cx))
    }

    /// Faixa do topo do conteúdo, vazia: sem título (dono, 2026-12-14:
    /// a página já está marcada na lista à esquerda).
    fn top_bar(&self) -> gpui::Div {
        div().h(px(TOP_H)).flex_none()
    }
}

/// Laranja dos avisos (o mesmo do `blocked`).
pub(crate) const WARN: u32 = 0xf5_9e0bff;

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.side(window, cx);
        let body: AnyElement = self.page_body(cx);
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::solid(theme::CARD_BG))
            .child(self.top_bar())
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .pb(px(24.0))
                    // Página nova entra com fade (o `id` muda com ela).
                    .child(div().child(body).reveal(ElementId::NamedInteger(
                        "settings-body-page".into(),
                        self.page as u64,
                    ))),
            );
        div()
            .id("settings")
            .w(px(PANEL_W))
            .max_w(relative(0.92))
            .h(px(PANEL_H))
            .max_h(relative(0.9))
            .flex()
            .flex_row()
            .rounded(px(RADIUS))
            .overflow_hidden()
            .border_1()
            .border_color(theme::color(theme::FLOAT_BORDER))
            .shadow(vec![gpui::BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.45),
                offset: gpui::point(px(0.0), px(12.0)),
                blur_radius: px(40.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .bg(theme::solid(WINDOW_BG))
            .font_family(UI_FONT)
            .text_size(px(13.0))
            .text_color(theme::color(theme::TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .child(side)
            .child(main)
    }
}
