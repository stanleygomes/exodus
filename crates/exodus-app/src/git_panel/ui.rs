//! Cores e peças pequenas do painel Git: botões de texto e de ícone,
//! selo de estado do arquivo, cores do diff e paleta do grafo. Tudo
//! opaco sobre o cartão (regra do vidro). Medidas e cantos seguem a
//! lateral (dono, 2026-12-14: "mais cara de Apple").

use gpui::{
    Div, Hsla, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful, Styled, div,
    px,
};

use crate::app::theme::{ACCENT, HOVER, TEXT, TEXT_DIM};

/// Verde do adicionado.
pub const ADDED: u32 = 0x4ade_80ff;
/// Vermelho do removido.
pub const REMOVED: u32 = 0xf871_71ff;
/// Amarelo do alterado.
pub const MODIFIED: u32 = 0xfacc_15ff;
/// Laranja do conflito.
pub const CONFLICT: u32 = 0xfb92_3cff;
/// Fundo da linha adicionada.
pub const ADDED_BG: u32 = 0x22c5_5e1f;
/// Fundo da linha removida.
pub const REMOVED_BG: u32 = 0xef44_441f;
/// Fundo da palavra adicionada.
pub const ADDED_WORD: u32 = 0x22c5_5e55;
/// Fundo da palavra removida.
pub const REMOVED_WORD: u32 = 0xef44_4455;
/// Fundo da linha escolhida.
pub const PICKED_BG: u32 = 0x3b82_f640;
/// Fundo do cabeçalho do trecho.
pub const HUNK_BG: u32 = 0x3b82_f614;
/// Fundo dos avisos de erro.
pub const PROBLEM_BG: u32 = 0x3a16_16ff;
/// Fundo das confirmações.
pub const CONFIRM_BG: u32 = 0x3a28_10ff;
/// Altura de uma linha do diff.
pub const ROW_H: f32 = 20.0;
/// Altura de uma linha da lista de arquivos (como as da lateral).
pub const LIST_ROW_H: f32 = 28.0;

/// Ícones do Git (SVG nossos, traço de 1,5 px numa grade de 16).
pub mod icon {
    macro_rules! ui {
        ($name:literal) => {
            include_bytes!(concat!("../../assets/ui/", $name, ".svg"))
        };
    }
    /// Stage.
    pub const STAGE: &[u8] = ui!("plus");
    /// Unstage.
    pub const UNSTAGE: &[u8] = ui!("git-minus");
    /// Descartar.
    pub const DISCARD: &[u8] = ui!("git-discard");
    /// Branch.
    pub const BRANCH: &[u8] = ui!("git-branch");
    /// Enviar.
    pub const PUSH: &[u8] = ui!("git-push");
    /// Ver em árvore.
    pub const TREE: &[u8] = ui!("list-tree");
    /// Ver em lista.
    pub const FLAT: &[u8] = ui!("list-flat");
    /// Buscar do remoto.
    pub const FETCH: &[u8] = ui!("git-fetch");
    /// Receber.
    pub const PULL: &[u8] = ui!("git-pull");
    /// Trecho anterior.
    pub const UP: &[u8] = ui!("git-push");
    /// Próximo trecho.
    pub const DOWN: &[u8] = ui!("git-pull");
    /// Abrir lista.
    pub const CHEVRON: &[u8] = ui!("chevron-down");
    /// Marcado.
    pub const CHECK: &[u8] = ui!("check");
    /// Carregando (arco que gira).
    pub const SPINNER: &[u8] = ui!("spinner");
}

/// Uma volta do carregando.
const SPIN: std::time::Duration = std::time::Duration::from_millis(800);

/// Ícone de carregando girando sem parar (`size` px, cor `color`), para
/// o botão da operação que está rodando.
pub fn spinner(id: &'static str, size: f32, color: gpui::Hsla) -> impl gpui::IntoElement {
    use gpui::AnimationExt as _;
    gpui::svg()
        .data(icon::SPINNER)
        .flex_none()
        .size(px(size))
        .text_color(color)
        .with_animation(id, gpui::Animation::new(SPIN).repeat(), |svg, t| {
            svg.with_transformation(gpui::Transformation::rotate(gpui::radians(
                t * std::f32::consts::TAU,
            )))
        })
}
/// Altura de uma linha do histórico.
pub const LOG_ROW_H: f32 = 24.0;

/// Cores das colunas do grafo (`color % len`).
pub const LANES: [u32; 8] = [
    0x60a5_faff,
    0xf472_b6ff,
    0x34d3_99ff,
    0xfbbf_24ff,
    0xa78b_faff,
    0xf871_71ff,
    0x22d3_eeff,
    0xa3e6_35ff,
];

/// `0xRRGGBBAA` → `Hsla`, no modo (claro/escuro) da casca.
#[must_use]
pub fn c(hex: u32) -> Hsla {
    crate::app::theme::color(hex)
}

/// Cor da coluna `color` do grafo.
#[must_use]
pub fn lane(color: usize) -> Hsla {
    c(LANES[color % LANES.len()])
}

/// Cor da letra de estado (M, A, D, R, U, ?).
#[must_use]
pub const fn letter_color(letter: char) -> u32 {
    match letter {
        'A' | '?' => ADDED,
        'D' => REMOVED,
        'U' => CONFLICT,
        'R' | 'C' => ACCENT,
        _ => MODIFIED,
    }
}

/// Botão de texto pequeno (o clique não vira arrasto da janela).
pub fn button(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    base(id, label).hover(|s| s.bg(c(HOVER)).text_color(c(TEXT)))
}

/// O botão sem o hover (o GPUI só aceita um `hover` por elemento).
fn base(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(24.0))
        .px(px(8.0))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .text_size(px(12.5))
        .text_color(c(TEXT_DIM))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label.into())
}

/// Botão principal: azul quando dá para usar, apagado quando não.
pub fn primary(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    let b = base(id, label)
        .justify_center()
        .h(px(28.0))
        .px(px(14.0))
        .rounded(px(8.0))
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM);
    if on {
        b.bg(c(ACCENT))
            .text_color(gpui::white())
            .hover(|s| s.bg(c(crate::app::theme::ACCENT_HOVER)))
    } else {
        b.bg(c(HOVER)).text_color(c(TEXT_DIM))
    }
}

/// Selo de uma letra (estado do arquivo): quadradinho arredondado com
/// fundo na cor do estado, como os ícones da lateral.
pub fn badge(letter: char) -> Div {
    let color = letter_color(letter);
    div()
        .flex_none()
        .size(px(16.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(crate::app::theme::with_alpha(color >> 8, 0.18))
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(c(color))
        .child(SharedString::from(letter.to_string()))
}

/// Botão de ícone das linhas (22 px, ícone de 14 px), alinhado ao centro
/// da linha; `tip` no hover.
pub fn icon_button(
    id: impl Into<SharedString>,
    svg: &'static [u8],
    tip: &'static str,
) -> Stateful<Div> {
    use gpui::{AppContext as _, StatefulInteractiveElement};
    crate::app::chrome::svg_icon_button(id, svg, 22.0, 14.0)
        .cursor_pointer()
        .tooltip(move |_, cx| gpui::AnyView::from(cx.new(|_| Tip(tip))))
}

/// A dica dos botões de ícone.
struct Tip(&'static str);

impl gpui::Render for Tip {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(c(crate::app::theme::FLOAT_TINT << 8 | 0xff))
            .border_1()
            .border_color(c(crate::app::theme::FLOAT_BORDER))
            .text_size(px(12.0))
            .text_color(c(TEXT))
            .child(self.0)
    }
}

/// Título de seção da lista (como os grupos da lateral).
pub fn section(title: impl Into<SharedString>, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(c(TEXT_DIM))
        .child(title.into())
        .child(
            div()
                .px(px(6.0))
                .rounded(px(8.0))
                .bg(c(crate::app::theme::GROUP_BG))
                .text_size(px(11.0))
                .child(SharedString::from(count.to_string())),
        )
}

/// Texto secundário pequeno.
pub fn dim(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.5))
        .text_color(c(TEXT_DIM))
        .child(text.into())
}

/// Texto principal de uma linha: ocupa o resto e corta com "…".
pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(c(TEXT))
        .child(text.into())
}

/// Botões que só aparecem com o mouse sobre a linha do grupo `group`
/// (escondidos não ocupam lugar: o texto da linha usa a largura toda).
///
/// Precisa de `id`: a largura sai no layout, antes de o grupo se
/// registrar, e aí o GPUI só sabe do hover pelo estado do elemento, que
/// só existe com `id`. Sem ele os botões nunca apareciam (dono,
/// 2026-12-16: "só tem o stage de todos").
pub fn hover_actions(group: SharedString, children: Vec<gpui::AnyElement>) -> Stateful<Div> {
    let row = div()
        .id(SharedString::from(format!("{group}-actions")))
        .flex()
        .flex_none()
        .gap(px(2.0))
        .children(children);
    crate::app::chrome::show_on_hover(row, group)
}
