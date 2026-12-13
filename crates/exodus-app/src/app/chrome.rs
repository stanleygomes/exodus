//! Decoração própria da janela (client-side): botões na posição do
//! `button-layout` do GNOME (o GPUI lê do portal; padrão
//! `:minimize,maximize,close`), arrastar pela área vazia do topo (duplo
//! clique maximiza, botão direito abre o menu da janela) e bordas de
//! redimensionar. Com decoração do servidor, nada disso é desenhado.

use gpui::{
    AnyElement, App, BoxShadow, Corners, CursorStyle, Decorations, Div, InteractiveElement,
    IntoElement, MouseButton, ParentElement, ResizeEdge, StatefulInteractiveElement, Styled,
    Window, WindowButton, WindowButtonLayout, div, hsla, point, prelude::FluentBuilder, px,
};

use super::theme::{self, HOVER, TEXT};

/// Sombra em volta da janela solta (decoração própria): a superfície é
/// maior que a janela e essa faixa transparente também redimensiona.
pub(super) const SHADOW: f32 = 12.0;
/// Raio dos cantos externos da janela solta.
pub(super) const WINDOW_RADIUS: f32 = 10.0;
/// Largura da borda de redimensionar (a faixa da sombra).
const EDGE: f32 = SHADOW;

/// Lado da barra de título.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Esquerda.
    Left,
    /// Direita.
    Right,
}

/// Decoração própria e sem lado colado (janela solta)?
fn client_free(window: &Window) -> Option<bool> {
    match window.window_decorations() {
        Decorations::Server => None,
        Decorations::Client { tiling } => {
            Some(!(tiling.top || tiling.bottom || tiling.left || tiling.right))
        }
    }
}

/// Moldura da janela: com decoração própria e janela solta, a faixa de
/// sombra em volta e os cantos arredondados (o compositor vê a superfície
/// transparente e a geometria sem a sombra); maximizada, colada num lado
/// ou com decoração do servidor, nada disso. Devolve a área externa
/// (onde ficam as bordas de redimensionar), a interna (o conteúdo) e o
/// raio dos cantos que o conteúdo deve seguir.
pub(crate) fn window_frame(window: &mut Window) -> (Div, Div, f32) {
    let outer = div().size_full().relative();
    let inner = div().size_full().relative();
    match client_free(window) {
        None => (outer, inner, 0.0),
        Some(free) => {
            let free = free && !window.is_maximized();
            let (inset, radius) = if free {
                (SHADOW, WINDOW_RADIUS)
            } else {
                (0.0, 0.0)
            };
            window.set_client_inset(px(inset));
            window.set_client_corner_radii(Corners::all(px(radius)));
            let inner = inner.rounded(px(radius)).when(free, |d| {
                d.shadow(vec![BoxShadow {
                    color: hsla(0.0, 0.0, 0.0, 0.35),
                    offset: point(px(0.0), px(2.0)),
                    blur_radius: px(SHADOW - 2.0),
                    spread_radius: px(0.0),
                    inset: false,
                }])
            });
            (outer.p(px(inset)), inner, radius)
        }
    }
}

/// Torna `bar` a área de arrastar a janela.
pub(crate) fn draggable(bar: Div) -> Div {
    bar.on_mouse_down(MouseButton::Left, |e, window, _| {
        if e.click_count >= 2 {
            window.zoom_window();
        } else {
            window.start_window_move();
        }
    })
    .on_mouse_down(MouseButton::Right, |e, window, _| {
        window.show_window_menu(e.position)
    })
}

/// O fechar da janela fica à esquerda (`button-layout` do GNOME)?
pub(super) fn window_close_on_left(cx: &App) -> bool {
    let layout = cx
        .button_layout()
        .unwrap_or_else(WindowButtonLayout::linux_default);
    layout
        .left
        .iter()
        .flatten()
        .any(|b| *b == WindowButton::Close)
}

/// Os botões da janela de um lado (vazio com decoração do servidor).
pub(crate) fn window_buttons(side: Side, window: &Window, cx: &App) -> Option<Div> {
    client_free(window)?;
    let layout = cx
        .button_layout()
        .unwrap_or_else(WindowButtonLayout::linux_default);
    let buttons = match side {
        Side::Left => layout.left,
        Side::Right => layout.right,
    };
    let buttons: Vec<WindowButton> = buttons.into_iter().flatten().collect();
    if buttons.is_empty() {
        return None;
    }
    let maximized = window.is_maximized();
    Some(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .children(buttons.into_iter().map(|b| button(b, maximized))),
    )
}

fn button(b: WindowButton, maximized: bool) -> impl IntoElement {
    let glyph: AnyElement = match b {
        WindowButton::Minimize => div()
            .w(px(9.0))
            .h(px(1.5))
            .bg(theme::color(TEXT))
            .into_any_element(),
        WindowButton::Maximize => div()
            .size(px(if maximized { 7.0 } else { 9.0 }))
            .border_1()
            .border_color(theme::color(TEXT))
            .rounded(px(1.5))
            .into_any_element(),
        WindowButton::Close => div()
            .text_size(px(15.0))
            .mt(px(-1.0))
            .child("×")
            .into_any_element(),
    };
    div()
        .id(b.id())
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::color(0xffff_ff10))
        .hover(|s| s.bg(theme::color(0xffff_ff24)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match b {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                // Na janela principal, o Root pergunta se há ● (`quit`).
                WindowButton::Close => match window.root::<super::Root>().flatten() {
                    Some(root) => root.update(cx, |r, cx| r.request_close_window(window, cx)),
                    None => window.remove_window(),
                },
            }
        })
        .child(glyph)
}

/// Botão pequeno da barra/lateral (texto ou símbolo).
pub(crate) fn icon_button(
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(px(26.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(15.0))
        .text_color(theme::color(theme::TEXT_DIM))
        .hover(|s| s.bg(theme::color(HOVER)).text_color(theme::color(TEXT)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(glyph)
}

/// Lupa do rodapé da lateral (SVG nosso: o `⌕` não existe nas fontes
/// padrão do Ubuntu 22.04 e virava quadradinho).
pub(crate) const SEARCH_SVG: &[u8] = include_bytes!("../../assets/ui/search.svg");

/// [`icon_button`] com um SVG de um traço só no lugar do glifo; a cor
/// segue o hover do botão.
pub(crate) fn svg_button(id: &'static str, svg_bytes: &'static [u8]) -> gpui::Stateful<Div> {
    icon_button(id, "").group(id).child(
        gpui::svg()
            .data(svg_bytes)
            .size(px(14.0))
            .text_color(theme::color(theme::TEXT_DIM))
            .group_hover(id, |s| s.text_color(theme::color(TEXT))),
    )
}

/// Bordas e cantos de redimensionar (só com decoração própria e janela
/// solta).
pub(crate) fn resize_edges(window: &Window) -> Vec<AnyElement> {
    if client_free(window) != Some(true) || window.is_maximized() {
        return Vec::new();
    }
    let (e, c) = (px(EDGE), px(EDGE * 2.0));
    let edges = [
        (
            ResizeEdge::Top,
            div().top_0().left(c).right(c).h(e),
            CursorStyle::ResizeUpDown,
        ),
        (
            ResizeEdge::Bottom,
            div().bottom_0().left(c).right(c).h(e),
            CursorStyle::ResizeUpDown,
        ),
        (
            ResizeEdge::Left,
            div().left_0().top(c).bottom(c).w(e),
            CursorStyle::ResizeLeftRight,
        ),
        (
            ResizeEdge::Right,
            div().right_0().top(c).bottom(c).w(e),
            CursorStyle::ResizeLeftRight,
        ),
        (
            ResizeEdge::TopLeft,
            div().top_0().left_0().size(c),
            CursorStyle::ResizeUpLeftDownRight,
        ),
        (
            ResizeEdge::TopRight,
            div().top_0().right_0().size(c),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            ResizeEdge::BottomLeft,
            div().bottom_0().left_0().size(c),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            ResizeEdge::BottomRight,
            div().bottom_0().right_0().size(c),
            CursorStyle::ResizeUpLeftDownRight,
        ),
    ];
    edges
        .into_iter()
        .map(|(edge, d, cursor)| {
            d.absolute()
                .cursor(cursor)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge);
                })
                .into_any_element()
        })
        .collect()
}
