//! Botões da janela à esquerda, como no Mac (dono, 2026-12-14: "até as
//! cores e animações", para ver como fica e matar a barra de título):
//! três bolinhas, fechar, minimizar e maximizar, nas cores do macOS. Com
//! o mouse em cima do trio os símbolos aparecem; pressionado, escurece;
//! janela sem foco, cinza. Só com decoração própria (com a do servidor,
//! quem desenha os botões é o sistema).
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
    let (fill, ink) = colors(b);
    // Sem foco: cinza, como no Mac; o mouse em cima acende de novo.
    let bg = if pressed {
        theme::with_alpha(theme::over(0, 0.2, fill), 1.0)
    } else if look.active || look.hovered {
        theme::with_alpha(fill, 1.0)
    } else {
        theme::with_alpha(0xff_ffff, 0.18)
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
        .border_1()
        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.12))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            set(&down, cx, |p| p.pressed = Some(b));
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            set(&up, cx, |p| p.pressed = None);
        })
        .child(glyph(b, ink, look))
}

/// O símbolo, só com o mouse em cima do grupo.
fn glyph(b: WindowButton, ink: u32, look: &Look) -> impl IntoElement {
    let text = match b {
        WindowButton::Close => "×",                      // no-i18n: símbolo
        WindowButton::Minimize => "−",                   // no-i18n: símbolo
        WindowButton::Maximize if look.maximized => "↙", // no-i18n: símbolo
        WindowButton::Maximize => "+",                   // no-i18n: símbolo
    };
    let color = if look.hovered {
        theme::with_alpha(ink, 1.0)
    } else {
        theme::with_alpha(ink, 0.0)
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
