//! Peças da lateral (DESIGN.md "Linha da aba"): o ícone (quadrado
//! arredondado na cor da marca), a linha `ícone · nome · caminho`, o
//! cabeçalho da sessão e o do host.

use exodus_core::detect::Detection;
use gpui::{
    AnyElement, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, div, prelude::FluentBuilder, px, rgb, svg,
};

use exodus_core::agents::BlockKind;

use super::agents::DOTS_STEP_MS;
use super::theme::{self, ACCENT, TEXT, TEXT_DIM};
use crate::notify::center::block_reason;
use crate::workspace::icons::glyph;
use crate::workspace::order::display_name;
use crate::workspace::{AgentState, Tab, TabKind, elapsed};

/// O ícone da aba: o glifo do Simple Icons (ou a sigla, sem SVG) na cor
/// da marca.
pub(super) fn badge(d: &Detection, dot: bool) -> AnyElement {
    let g = glyph(d.icon, d.color);
    let mark = match crate::icons::svg(d.icon) {
        Some(bytes) => svg()
            .data(bytes)
            .size(px(11.0))
            .text_color(rgb(g.fg))
            .into_any_element(),
        None => div().child(g.text).into_any_element(),
    };
    div()
        .relative()
        .flex_none()
        .size(px(18.0))
        .rounded(px(5.0))
        .bg(rgb(g.bg))
        .border_1()
        .border_color(theme::color(0xffff_ff1a))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(9.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(g.fg))
        .child(mark)
        .when(dot, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(-3.0))
                    .right(px(-3.0))
                    .size(px(7.0))
                    .rounded_full()
                    .bg(theme::color(ACCENT)),
            )
        })
        .into_any_element()
}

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

fn small(text: String) -> Div {
    div()
        .flex_none()
        .text_size(px(10.5))
        .text_color(theme::color(TEXT_DIM))
        .child(text)
}

/// O que vai à direita da linha conforme o estado do agente.
fn state_marks(tab: &Tab, now_ms: i64) -> Vec<Div> {
    let info = &tab.agent_info;
    let since = |t: Option<i64>| t.map(|t| now_ms - t);
    match tab.agent {
        Some(AgentState::Working) => {
            let mut out = vec![dots(now_ms)];
            out.extend(since(info.started_ms).map(|ms| small(elapsed::short(ms))));
            out
        }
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
        Some(AgentState::Error) => vec![pill("erro", RED)],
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

/// Texto apagado depois do nome: num agente com título (o assunto que
/// ele põe no terminal), o título; senão o caminho, encurtado no meio.
pub(super) fn secondary(tab: &Tab) -> String {
    let agent = tab.detection.icon.starts_with("agent.");
    if agent && !tab.title.is_empty() && tab.title != tab.detection.title {
        return tab.title.clone();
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
            .text_size(px(11.5))
            .text_color(theme::color(ORANGE_TEXT))
            .child(text),
    )
}

/// Laranja do texto de quem espera (mais claro que o selo, lê bem em
/// tamanho pequeno).
const ORANGE_TEXT: u32 = 0xfbbf_24e6;

/// Caminho com o meio trocado por `…` quando tem mais de duas partes
/// (`~/projects/exodus-demo` → `~/…/exodus-demo`): o fim é o que diz
/// onde a aba está, e a lateral é estreita.
#[must_use]
pub(crate) fn compact_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let rooted = path.starts_with('/');
    let keep = if rooted { 2 } else { 3 };
    match parts.as_slice() {
        [first, .., last] if parts.len() >= keep => {
            let head = if rooted { "" } else { first };
            format!("{head}/…/{last}")
        }
        _ => path.to_owned(),
    }
}

/// Conteúdo da linha da aba (sem interação; quem chama põe clique,
/// arrastar e o fundo de selecionada): ícone · nome · texto apagado. Em
/// `blocked`, duas linhas: nome e selo; embaixo a pergunta e a espera.
pub(super) fn tab_line(tab: &Tab, now_ms: i64, hover_group: SharedString) -> Div {
    let waiting = waiting_line(tab, now_ms);
    let name = div()
        .flex_none()
        .max_w(px(140.0))
        .truncate()
        .child(display_name(tab).to_owned());
    let marks = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .group_hover(hover_group, |st| st.hidden())
        .children(state_marks(tab, now_ms));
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
                .text_size(px(12.0))
                .text_color(theme::color(TEXT_DIM))
                .when(waiting.is_none(), |d| d.child(secondary(tab))),
        )
        .child(marks);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_w_0()
        .flex_1()
        .child(badge(&tab.detection, tab.unseen))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(first)
                .children(waiting),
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

#[cfg(test)]
mod tests {
    use super::compact_path;

    #[test]
    fn caminho_longo_corta_no_meio() {
        assert_eq!(compact_path("~/projects/exodus-demo"), "~/…/exodus-demo");
        assert_eq!(compact_path("~/projects"), "~/projects");
        assert_eq!(compact_path("~"), "~");
        assert_eq!(compact_path("/tmp/a/exodus-demo"), "/…/exodus-demo");
        assert_eq!(compact_path("/srv"), "/srv");
        assert_eq!(compact_path(""), "");
    }
}
