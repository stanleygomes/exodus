//! Peças da lateral (DESIGN.md "Linha da aba"): o ícone (quadrado
//! arredondado na cor da marca), a linha `ícone · nome · caminho`, o
//! cabeçalho da sessão e o do host.

use gpui::{
    Div, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};

use exodus_core::agents::BlockKind;

use super::agents::DOTS_STEP_MS;
use super::theme::{self, TEXT, TEXT_DIM};
use crate::notify::center::block_reason;
use crate::workspace::order::{display_name, titled};
use crate::workspace::{AgentState, Tab, TabKind, elapsed};

/// Laranja de `blocked`, verde de `done`, vermelho de `error`.
pub(super) const ORANGE: u32 = 0xf59e_0bff;
pub(super) const GREEN: u32 = 0x22c5_5eff;
pub(super) const RED: u32 = 0xef44_44ff;

/// Selo colorido (pílula) com texto.
pub(super) fn pill(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .px(px(5.0))
        .rounded(px(6.0))
        .bg(theme::with_alpha(color >> 8, 0.18))
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(color))
        .child(text.into())
}

/// `•••` animado: o ponto aceso anda a cada passo.
fn dots(now_ms: i64) -> Div {
    let lit = (now_ms / DOTS_STEP_MS).rem_euclid(3);
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(2.0))
        .children((0..3).map(|i| {
            let alpha = if i == lit { 0.95 } else { 0.35 };
            div()
                .size(px(3.5))
                .rounded_full()
                .bg(theme::with_alpha(TEXT >> 8, alpha))
        }))
}

/// O que vai à direita da linha conforme o estado do agente.
pub(super) fn state_marks(tab: &Tab, now_ms: i64) -> Vec<Div> {
    let info = &tab.agent_info;
    match tab.agent {
        // Só os pontos, como no Rex: o tempo fica na dica.
        Some(AgentState::Working) => vec![dots(now_ms)],
        Some(AgentState::Blocked) => {
            vec![pill(
                block_reason(info.kind.unwrap_or(BlockKind::Other)),
                ORANGE,
            )]
        }
        Some(AgentState::Done) => vec![
            div()
                .flex_none()
                .text_size(px(11.0))
                .text_color(theme::color(GREEN))
                .child("✓"),
        ],
        Some(AgentState::Error) => vec![pill(t!("status.error"), RED)],
        None if matches!(tab.kind, TabKind::Editor { modified: true, .. }) => vec![
            div()
                .flex_none()
                .text_size(px(11.0))
                .text_color(theme::color(TEXT))
                .child("●"),
        ],
        None => Vec::new(),
    }
}

/// Texto apagado depois do nome: o caminho, encurtado no meio; nada
/// quando o nome já é o título que o programa pôs (`titled`).
pub(super) fn secondary(tab: &Tab) -> String {
    if titled(tab) {
        return String::new();
    }
    compact_path(&tab.detection.path)
}

/// Segunda linha de quem está em `blocked`: a `msg` do agente (ou o
/// título) e há quanto tempo espera, em laranja (DESIGN "Agente
/// esperando resposta"). `None` fora de `blocked`.
fn waiting_line(tab: &Tab, now_ms: i64) -> Option<Div> {
    if tab.agent != Some(AgentState::Blocked) {
        return None;
    }
    let info = &tab.agent_info;
    let msg = info
        .msg
        .clone()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| secondary(tab));
    let ago = info.since_ms.map(|t| elapsed::ago(now_ms - t));
    let text = match ago {
        Some(ago) if msg.is_empty() => ago,
        Some(ago) => format!("{msg} · {ago}"),
        None => msg,
    };
    Some(
        div()
            .min_w_0()
            .truncate()
            .text_size(px(12.0))
            .text_color(theme::color(ORANGE_TEXT))
            .child(text),
    )
}

/// A linha do problema da conexão (laranja, uma linha).
fn problem_line(text: String) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(12.0))
        .text_color(theme::color(ORANGE_TEXT))
        .child(text)
}

/// Laranja do texto de quem espera (mais claro que o selo, lê bem em
/// tamanho pequeno).
const ORANGE_TEXT: u32 = 0xfbbf_24e6;

/// Caminho da linha: o fim (`~/…/exodus-demo`), a lateral é estreita.
fn compact_path(path: &str) -> String {
    crate::path_text::shorten(path, None, 1)
}

/// Conteúdo da linha da aba (sem interação; quem chama põe clique,
/// arrastar e o fundo de selecionada): ícone · nome · texto apagado. Em
/// `blocked`, duas linhas: nome e selo; embaixo a pergunta e a espera.
/// `problem` (conexão caída, programa que saiu) vira uma linha embaixo,
/// só quando há.
pub(super) fn tab_line(
    tab: &Tab,
    now_ms: i64,
    hover_group: SharedString,
    problem: Option<String>,
) -> Div {
    let waiting = waiting_line(tab, now_ms);
    // Título como nome ocupa a linha toda; nome curto deixa espaço ao
    // caminho.
    let name = div()
        .truncate()
        .map(|d| {
            if titled(tab) {
                d.min_w_0().flex_shrink_1()
            } else {
                d.flex_none().max_w(px(140.0))
            }
        })
        .child(display_name(tab).to_owned());
    let marks = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .children(state_marks(tab, now_ms));
    let marks = super::chrome::hide_on_hover(marks, hover_group);
    let first = div()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(name)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.5))
                .text_color(theme::color(TEXT_DIM))
                .when(waiting.is_none(), |d| d.child(secondary(tab))),
        )
        .child(marks);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .min_w_0()
        .flex_1()
        .child(super::badge::tab_badge(tab))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(first)
                .children(waiting)
                .children(problem.map(problem_line)),
        )
}

/// Ícone do host (notebook desenhado).
pub(super) fn host_icon() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(13.0))
                .h(px(9.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(theme::color(TEXT)),
        )
        .child(
            div()
                .w(px(16.0))
                .h(px(1.5))
                .rounded(px(1.0))
                .bg(theme::color(TEXT)),
        )
}

/// Fantasma do que está sendo arrastado.
pub(super) struct Ghost(pub SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(theme::with_alpha(theme::FLOAT_TINT, theme::FLOAT_OPACITY))
            .border_1()
            .border_color(theme::color(theme::FLOAT_BORDER))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .child(self.0.clone())
    }
}
