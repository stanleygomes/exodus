//! Botões da janela à esquerda, no jeito dos apps do GNOME (dono,
//! 2026-12-23): círculos neutros com o símbolo sempre à vista (`×`, `−`,
//! quadrado), sem precisar de hover para saber qual é qual. Ordem: fechar
//! no canto, maximizar, minimizar (dono, 2026-12-23). Só o fechar ganha cor
//! (vermelho) no hover. Quais aparecem vem do `button-layout` do GNOME
//! (`exodus_core::window_buttons`); o lado é sempre o esquerdo (o direito é
//! do cabeçalho do painel, com o próprio fechar). Pressionado, mais forte;
//! janela sem foco, mais apagados. Só com decoração própria (com a do
//! servidor, quem desenha é o sistema). As Configurações usam o mesmo
//! fechar (`close_dot`).
//!
//! Hover e pressionado ficam num estado do elemento (`use_keyed_state`),
//! não em `group_hover`/`active`: esses só pedem `window.refresh()`, que
//! não redesenha uma view em cache (a lateral é uma), e o hover não
//! aparecia (dono, 2026-12-14). Mudar o estado redesenha a view dona.

use std::sync::LazyLock;

use crate::press::Press;
use exodus_core::window_buttons::{self, WindowButtons};
use gpui::{
    App, Div, Entity, InteractiveElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowButton, div, px,
};

use super::chrome::icon;
use super::theme;

/// Diâmetro de cada botão.
const DOT: f32 = 22.0;
/// Tamanho do símbolo.
const GLYPH: f32 = 14.0;
/// Espaço entre eles.
const GAP: f32 = 6.0;

/// Os botões que o sistema pede, lidos uma vez.
static BUTTONS: LazyLock<WindowButtons> = LazyLock::new(window_buttons::read);

/// O botão com o mouse em cima e o apertado.
#[derive(Default)]
struct Pointer {
    hovered: Option<WindowButton>,
    pressed: Option<WindowButton>,
}

/// Vermelho do fechar no hover (`0xRRGGBB`).
const CLOSE_RED: u32 = 0xe8_4a3f;

/// Véus do botão (`0xRRGGBBAA` em branco: no claro viram preto).
const VEIL_IDLE: u32 = 0xffff_ff1f;
const VEIL_INACTIVE: u32 = 0xffff_ff14;
const VEIL_HOVER: u32 = 0xffff_ff38;
const VEIL_PRESSED: u32 = 0xffff_ff57;

/// Os botões da janela (fechar no canto, maximizar ao lado e minimizar
/// por último, os que o `button-layout` tiver), ou nada com a decoração do servidor.
pub(crate) fn traffic_lights(window: &mut Window, cx: &mut App) -> Option<gpui::Stateful<Div>> {
    if matches!(window.window_decorations(), gpui::Decorations::Server) {
        return None;
    }
    let state = window.use_keyed_state("traffic", cx, |_, _| Pointer::default());
    let look = Look {
        active: window.is_window_active(),
        maximized: window.is_maximized(),
    };
    let order = [
        (WindowButton::Close, true),
        (WindowButton::Maximize, BUTTONS.maximize),
        (WindowButton::Minimize, BUTTONS.minimize),
    ];
    let dots = order.into_iter().filter(|(_, on)| *on).map(|(b, _)| {
        let s = state.clone();
        dot(b, &look, &state, cx).on_press(move |_, window, cx| {
            cx.stop_propagation();
            set(&s, cx, |p| p.pressed = None);
            act(b, window, cx);
        })
    });
    Some(group("traffic").children(dots))
}

/// Só o fechar, para um painel por cima do app (as Configurações), no
/// mesmo lugar e jeito dos da janela.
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
    };
    let s = state.clone();
    let close = dot(WindowButton::Close, &look, &state, cx).on_press(move |e, window, cx| {
        cx.stop_propagation();
        set(&s, cx, |p| p.pressed = None);
        on_close(e, window, cx);
    });
    group(key).child(close)
}

/// O que muda o desenho de todos os botões.
struct Look {
    active: bool,
    maximized: bool,
}

fn set(state: &Entity<Pointer>, cx: &mut App, f: impl FnOnce(&mut Pointer)) {
    state.update(cx, |p, cx| {
        f(p);
        cx.notify();
    });
}

fn group(id: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .px(px(4.0))
}

/// Fundo do botão: vermelho no fechar com o mouse em cima; véu nos outros.
fn fill(b: WindowButton, look: &Look, hovered: bool, pressed: bool) -> gpui::Hsla {
    match (b == WindowButton::Close && hovered, pressed) {
        (true, true) => theme::with_alpha(theme::over(0, 0.2, CLOSE_RED), 1.0).into(),
        (true, false) => theme::with_alpha(CLOSE_RED, 1.0).into(),
        (false, true) => theme::color(VEIL_PRESSED),
        (false, false) if hovered => theme::color(VEIL_HOVER),
        (false, false) if look.active => theme::color(VEIL_IDLE),
        (false, false) => theme::color(VEIL_INACTIVE),
    }
}

fn dot(b: WindowButton, look: &Look, state: &Entity<Pointer>, cx: &App) -> gpui::Stateful<Div> {
    let p = state.read(cx);
    let (hovered, pressed) = (p.hovered == Some(b), p.pressed == Some(b));
    let (down, up, over) = (state.clone(), state.clone(), state.clone());
    div()
        .id(SharedString::from(format!("traffic-{}", b.id())))
        .size(px(DOT))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill(b, look, hovered, pressed))
        .cursor_pointer()
        .on_hover(move |inside, _, cx| {
            let inside = *inside;
            set(&over, cx, |p| {
                if inside {
                    p.hovered = Some(b);
                } else if p.hovered == Some(b) {
                    p.hovered = None;
                    p.pressed = None;
                }
            });
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            set(&down, cx, |p| p.pressed = Some(b));
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            set(&up, cx, |p| p.pressed = None);
        })
        .child(glyph(b, look, hovered))
}

/// O símbolo, sempre à vista: branco no fechar vermelho, o texto da casca
/// nos outros (apagado com a janela sem foco).
fn glyph(b: WindowButton, look: &Look, hovered: bool) -> gpui::Svg {
    let bytes = match b {
        WindowButton::Close => icon::CLOSE,
        WindowButton::Minimize => icon::WINDOW_MINIMIZE,
        WindowButton::Maximize if look.maximized => icon::WINDOW_RESTORE,
        WindowButton::Maximize => icon::WINDOW_MAXIMIZE,
    };
    let color: gpui::Hsla = match (b, hovered) {
        (WindowButton::Close, true) => theme::with_alpha(0xff_ffff, 0.95).into(),
        _ if look.active || hovered => theme::color(theme::TEXT),
        _ => theme::color(theme::TEXT_DIM),
    };
    gpui::svg().data(bytes).size(px(GLYPH)).text_color(color)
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
