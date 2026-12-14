//! Botões da janela à esquerda, como no Mac (dono, 2026-12-14: "até as
//! cores e animações", para ver como fica e matar a barra de título):
//! três bolinhas, fechar, minimizar e maximizar, nas cores do macOS. Com
//! o mouse em cima do trio os símbolos aparecem; pressionado, escurece;
//! janela sem foco, cinza. Só com decoração própria (com a do servidor,
//! quem desenha os botões é o sistema).

use crate::press::Press;
use gpui::{
    Div, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowButton, div, px,
};

use super::theme;

/// Diâmetro de cada bolinha.
const DOT: f32 = 12.0;
/// Espaço entre elas.
const GAP: f32 = 8.0;
/// Grupo do trio (hover mostra os símbolos nas três).
const GROUP: &str = "traffic";

/// Cor de cada botão (`0xRRGGBB`, as do macOS) e a do símbolo.
fn colors(b: WindowButton) -> (u32, u32) {
    match b {
        WindowButton::Close => (0xff_5f57, 0x4d_0000),
        WindowButton::Minimize => (0xfe_bc2e, 0x99_5700),
        WindowButton::Maximize => (0x28_c840, 0x00_6500),
    }
}

/// As três bolinhas (fechar, minimizar, maximizar), ou nada com a
/// decoração do servidor.
pub(crate) fn traffic_lights(window: &Window) -> Option<gpui::Stateful<Div>> {
    if matches!(window.window_decorations(), gpui::Decorations::Server) {
        return None;
    }
    let active = window.is_window_active();
    let maximized = window.is_maximized();
    let order = [
        WindowButton::Close,
        WindowButton::Minimize,
        WindowButton::Maximize,
    ];
    Some(
        div()
            .id(GROUP)
            .group(GROUP)
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .px(px(6.0))
            .children(order.map(|b| light(b, active, maximized))),
    )
}

/// Só a bolinha vermelha, para fechar um painel por cima do app (as
/// Configurações), no mesmo lugar e jeito das da janela.
pub(crate) fn close_dot(
    group: &'static str,
    on_close: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    let (fill, ink) = colors(WindowButton::Close);
    div().id(group).group(group).flex_none().px(px(6.0)).child(
        dot(
            SharedString::from(format!("{group}-dot")),
            fill,
            true,
            group,
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_press(move |e, window, cx| {
            cx.stop_propagation();
            on_close(e, window, cx);
        })
        .child(glyph_in(WindowButton::Close, ink, false, group)),
    )
}

/// A bolinha sem símbolo nem ação: cor, apagada sem foco, acende no
/// hover do `group`, escurece pressionada.
fn dot(id: SharedString, fill: u32, active: bool, group: &'static str) -> gpui::Stateful<Div> {
    let rest = if active {
        theme::with_alpha(fill, 1.0)
    } else {
        theme::with_alpha(0xff_ffff, 0.18)
    };
    let lit = theme::with_alpha(fill, 1.0);
    let pressed = theme::with_alpha(darker(fill), 1.0);
    div()
        .id(id)
        .size(px(DOT))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rest)
        .border_1()
        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.12))
        .group_hover(group, move |s| s.bg(lit))
        .active(move |s| s.bg(pressed))
}

fn light(b: WindowButton, active: bool, maximized: bool) -> impl IntoElement {
    let (fill, ink) = colors(b);
    dot(
        SharedString::from(format!("traffic-{}", b.id())),
        fill,
        active,
        GROUP,
    )
    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    .on_press(move |_, window, cx| {
        cx.stop_propagation();
        act(b, window, cx);
    })
    .child(glyph(b, ink, maximized))
}

/// O símbolo: invisível até o mouse chegar no trio.
fn glyph(b: WindowButton, ink: u32, maximized: bool) -> impl IntoElement {
    glyph_in(b, ink, maximized, GROUP)
}

fn glyph_in(b: WindowButton, ink: u32, maximized: bool, group: &'static str) -> impl IntoElement {
    let ink = theme::with_alpha(ink, 1.0);
    let text = match b {
        WindowButton::Close => "×",                 // no-i18n: símbolo
        WindowButton::Minimize => "−",              // no-i18n: símbolo
        WindowButton::Maximize if maximized => "↙", // no-i18n: símbolo
        WindowButton::Maximize => "+",              // no-i18n: símbolo
    };
    div()
        .text_size(px(10.0))
        .line_height(px(DOT))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(gpui::transparent_black())
        .group_hover(group, move |s| s.text_color(ink))
        .child(text)
}

fn act(b: WindowButton, window: &mut Window, cx: &mut gpui::App) {
    match b {
        WindowButton::Minimize => window.minimize_window(),
        WindowButton::Maximize => window.zoom_window(),
        // Na janela principal, o Root pergunta se há ● (`quit`).
        WindowButton::Close => match window.root::<super::Root>().flatten() {
            Some(root) => root.update(cx, |r, cx| r.request_close_window(window, cx)),
            None => window.remove_window(),
        },
    }
}

/// O tom pressionado: 15% mais escuro.
fn darker(rgb: u32) -> u32 {
    theme::over(0, 0.15, rgb)
}
