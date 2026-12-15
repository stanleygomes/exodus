//! Botões da janela à esquerda: três bolinhas (fechar, minimizar,
//! maximizar). Nem Mac nem Linux (dono, 2026-12-15): o lugar e
//! o trio do Mac, mas neutras, no véu da casca (acompanham tema claro,
//! escuro e o vidro). Com o mouse em cima do trio os símbolos aparecem e
//! só o fechar ganha cor (vermelho); pressionado, mais forte; janela sem
//! foco, mais apagadas. Só com decoração própria (com a do servidor, quem
//! desenha os botões é o sistema). As Configurações usam a mesma bolinha
//! de fechar (`close_dot`).
//!
//! Hover e pressionado ficam num estado do elemento (`use_keyed_state`),
//! não em `group_hover`/`active`: esses só pedem `window.refresh()`, que
//! não redesenha uma view em cache (a lateral é uma), e os símbolos não
//! apareciam (dono, 2026-12-14). Mudar o estado redesenha a view dona.

use crate::press::Press;
use gpui::{
    App, Div, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowButton, div, px,
};

use super::theme;

/// Diâmetro de cada bolinha.
const DOT: f32 = 12.0;
/// Espaço entre elas.
const GAP: f32 = 8.0;

/// Mouse em cima do grupo e a bolinha apertada.
#[derive(Default)]
struct Pointer {
    hovered: bool,
    pressed: Option<WindowButton>,
}

/// Vermelho do fechar no hover (`0xRRGGBB`).
const CLOSE_RED: u32 = 0xe8_4a3f;

/// Véus da bolinha (`0xRRGGBBAA` em branco: no claro viram preto).
const VEIL_IDLE: u32 = 0xffff_ff33;
const VEIL_INACTIVE: u32 = 0xffff_ff1f;
const VEIL_HOVER: u32 = 0xffff_ff47;
const VEIL_PRESSED: u32 = 0xffff_ff66;

/// As três bolinhas (fechar, minimizar, maximizar), ou nada com a
/// decoração do servidor.
pub(crate) fn traffic_lights(window: &mut Window, cx: &mut App) -> Option<gpui::Stateful<Div>> {
    if matches!(window.window_decorations(), gpui::Decorations::Server) {
        return None;
    }
    let state = window.use_keyed_state("traffic", cx, |_, _| Pointer::default());
    let look = Look {
        active: window.is_window_active(),
        maximized: window.is_maximized(),
        hovered: state.read(cx).hovered,
    };
    let pressed = state.read(cx).pressed;
    let order = [
        WindowButton::Close,
        WindowButton::Minimize,
        WindowButton::Maximize,
    ];
    let dots = order.map(|b| {
        let s = state.clone();
        dot(b, &look, pressed == Some(b), &state).on_press(move |_, window, cx| {
            cx.stop_propagation();
            set(&s, cx, |p| p.pressed = None);
            act(b, window, cx);
        })
    });
    Some(group("traffic", &state).children(dots))
}

/// Só a bolinha vermelha, para fechar um painel por cima do app (as
/// Configurações), no mesmo lugar e jeito das da janela.
pub(crate) fn close_dot(
    key: &'static str,
    window: &mut Window,
    cx: &mut App,
    on_close: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let state = window.use_keyed_state(key, cx, |_, _| Pointer::default());
    let look = Look {
        active: true,
        maximized: false,
        hovered: state.read(cx).hovered,
    };
    let pressed = state.read(cx).pressed.is_some();
    let s = state.clone();
    let close = dot(WindowButton::Close, &look, pressed, &state).on_press(move |e, window, cx| {
        cx.stop_propagation();
        set(&s, cx, |p| p.pressed = None);
        on_close(e, window, cx);
    });
    group(key, &state).child(close)
}

/// O que muda o desenho das bolinhas.
struct Look {
    active: bool,
    maximized: bool,
    hovered: bool,
}

fn set(state: &Entity<Pointer>, cx: &mut App, f: impl FnOnce(&mut Pointer)) {
    state.update(cx, |p, cx| {
        f(p);
        cx.notify();
    });
}

/// O contêiner: mouse em cima mostra os símbolos; saindo, solta o
/// apertado.
fn group(id: &'static str, state: &Entity<Pointer>) -> gpui::Stateful<Div> {
    let s = state.clone();
    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .px(px(6.0))
        .on_hover(move |hovered, _, cx| {
            let hovered = *hovered;
            set(&s, cx, |p| {
                p.hovered = hovered;
                if !hovered {
                    p.pressed = None;
                }
            });
        })
}

fn dot(
    b: WindowButton,
    look: &Look,
    pressed: bool,
    state: &Entity<Pointer>,
) -> gpui::Stateful<Div> {
    let close = b == WindowButton::Close;
    let bg: gpui::Hsla = match (close && look.hovered, pressed) {
        (true, true) => theme::with_alpha(theme::over(0, 0.2, CLOSE_RED), 1.0).into(),
        (true, false) => theme::with_alpha(CLOSE_RED, 1.0).into(),
        (false, true) => theme::color(VEIL_PRESSED),
        (false, false) if look.hovered => theme::color(VEIL_HOVER),
        (false, false) if look.active => theme::color(VEIL_IDLE),
        (false, false) => theme::color(VEIL_INACTIVE),
    };
    let (down, up) = (state.clone(), state.clone());
    div()
        .id(SharedString::from(format!("traffic-{}", b.id())))
        .size(px(DOT))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            set(&down, cx, |p| p.pressed = Some(b));
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            set(&up, cx, |p| p.pressed = None);
        })
        .child(glyph(b, look))
}

/// O símbolo, só com o mouse em cima do grupo.
fn glyph(b: WindowButton, look: &Look) -> impl IntoElement {
    let text = match b {
        WindowButton::Close => "×",                      // no-i18n: símbolo
        WindowButton::Minimize => "−",                   // no-i18n: símbolo
        WindowButton::Maximize if look.maximized => "↙", // no-i18n: símbolo
        WindowButton::Maximize => "+",                   // no-i18n: símbolo
    };
    // No fechar vermelho, branco; nos outros, o texto da casca.
    let color: gpui::Hsla = match (look.hovered, b) {
        (false, _) => gpui::transparent_black(),
        (true, WindowButton::Close) => theme::with_alpha(0xff_ffff, 0.95).into(),
        (true, _) => theme::color(theme::TEXT),
    };
    div()
        .text_size(px(10.0))
        .line_height(px(DOT))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(color)
        .child(text)
}

fn act(b: WindowButton, window: &mut Window, cx: &mut App) {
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
