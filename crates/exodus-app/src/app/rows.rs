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
use crate::motion::MotionExt as _;
use crate::notify::center::block_reason;
use crate::workspace::order::{display_name, titled};
use crate::workspace::{AgentState, Tab, TabKind};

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

/// O que vai na linha da aba além do nome: conectando (só os pontos, ao
/// lado do ×; a linha não muda de altura) ou um problema por escrito.
pub(super) enum Problem {
    /// Conectando ou reconectando.
    Loading,
    /// Terminal fechado ou o motivo, numa segunda linha.
    Text(String),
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
    let src = marked(tab);
    let info = &src.agent_info;
    match src.agent {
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

/// De quem é o estado da linha: o painel focado ou, parado ele, o painel
/// da janela que mais pede (esperando, erro, trabalhando).
fn marked(tab: &Tab) -> &Tab {
    let rank = |t: &&Tab| match t.agent {
        Some(AgentState::Blocked) => 3,
        Some(AgentState::Error) => 2,
        Some(AgentState::Working) => 1,
        _ => 0,
    };
    if tab.agent.is_some() {
        return tab;
    }
    tab.panes
        .iter()
        .filter(|p| rank(p) > 0)
        .max_by_key(rank)
        .unwrap_or(tab)
}

/// Texto apagado depois do nome: o caminho, encurtado no meio; nada
/// quando o nome já é o título que o programa pôs (`titled`).
pub(super) fn secondary(tab: &Tab) -> String {
    if titled(tab) {
        return String::new();
    }
    compact_path(&tab.detection.path)
}

/// A pergunta de quem está em `blocked` (a `msg` do agente), que vira o
/// nome da linha, como no Rex ("Allow pnpm db:migrate?"; dono,
/// 2026-12-14). Sem `msg`, a linha fica como está.
fn question(tab: &Tab) -> Option<String> {
    if tab.agent != Some(AgentState::Blocked) {
        return None;
    }
    tab.agent_info.msg.clone().filter(|m| !m.trim().is_empty())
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
/// `blocked`, a pergunta do agente no lugar do nome e sem caminho; a
/// espera fica na dica. `problem` (conexão caída, programa que saiu) vira uma linha embaixo,
/// só quando há. `selected`: texto da pílula selecionada
/// ([`theme::on_selected`]).
pub(super) fn tab_line(
    tab: &Tab,
    (now_ms, selected): (i64, bool),
    hover_group: SharedString,
    problem: Option<Problem>,
) -> Div {
    let (loading, problem) = match problem {
        Some(Problem::Text(t)) => (false, Some(t)),
        other => (other.is_some(), None),
    };
    let question = question(tab);
    let dim = dim_text(selected);
    // Título ou pergunta como nome ocupa a linha toda; nome curto deixa
    // espaço ao caminho.
    let long = question.is_some() || titled(tab);
    let text = question
        .clone()
        .unwrap_or_else(|| display_name(tab).to_owned());
    let name = div()
        .truncate()
        .map(|d| {
            if long {
                d.min_w_0().flex_shrink_1()
            } else {
                d.flex_none().max_w(px(140.0))
            }
        })
        .child(text);
    let marks = marks(tab, now_ms, loading, hover_group);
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
                .text_color(dim)
                .when(question.is_none(), |d| d.child(secondary(tab))),
        )
        .child(marks);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .min_w_0()
        .flex_1()
        .when(selected, |d| d.text_color(theme::on_selected(theme::TEXT)))
        .child(badge(tab, now_ms))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(first)
                .children(problem.map(problem_line)),
        )
}

/// O ícone da linha. Terminou e ninguém viu (o ✓): quica de vez em
/// quando, como o Dock do macOS, até a aba ser vista.
fn badge(tab: &Tab, now_ms: i64) -> gpui::AnyElement {
    let icon = super::badge::tab_badge(tab);
    if tab.agent != Some(AgentState::Done) {
        return icon;
    }
    let every = i64::try_from(crate::motion::BOUNCE_EVERY.as_millis()).unwrap_or(i64::MAX);
    let round = now_ms.div_euclid(every);
    div()
        .flex_none()
        .child(icon)
        .bounce(SharedString::from(format!("bounce:{}:{round}", tab.window)))
        .into_any_element()
}

/// Marcas à direita (estado do agente, pontos de conectando); somem no
/// hover, quando o × aparece no lugar.
fn marks(tab: &Tab, now_ms: i64, loading: bool, hover_group: SharedString) -> Div {
    let marks = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .children(state_marks(tab, now_ms))
        .when(loading, |d| d.child(dots(now_ms)));
    super::chrome::hide_on_hover(marks, hover_group)
}

/// O texto apagado da linha: branco 80% na pílula azul do claro.
fn dim_text(selected: bool) -> gpui::Hsla {
    if selected {
        theme::on_selected(TEXT_DIM)
    } else {
        theme::color(TEXT_DIM)
    }
}

/// Tipo de máquina, para o ícone do host (dono, 2026-12-14; como no
/// Rex: monitor, servidor, notebook).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HostKind {
    /// Notebook.
    Laptop,
    /// Desktop (monitor).
    Desktop,
    /// Servidor (host remoto).
    Server,
}

/// `chassis_type` do SMBIOS (`/sys/class/dmi/id`) que são portáteis:
/// portable, laptop, notebook, sub notebook, convertible, detachable.
const LAPTOP_CHASSIS: [u32; 6] = [8, 9, 10, 14, 31, 32];

/// O tipo do host: remoto é servidor; o local, notebook ou desktop pelo
/// `chassis_type` (lido uma vez).
pub(super) fn host_kind(local: bool) -> HostKind {
    static LOCAL: std::sync::OnceLock<HostKind> = std::sync::OnceLock::new();
    if !local {
        return HostKind::Server;
    }
    *LOCAL.get_or_init(|| {
        let chassis = std::fs::read_to_string("/sys/class/dmi/id/chassis_type").ok();
        kind_of_chassis(chassis.as_deref())
    })
}

fn kind_of_chassis(chassis: Option<&str>) -> HostKind {
    match chassis.and_then(|c| c.trim().parse::<u32>().ok()) {
        Some(c) if LAPTOP_CHASSIS.contains(&c) => HostKind::Laptop,
        Some(_) => HostKind::Desktop,
        None => HostKind::Laptop,
    }
}

/// Ícone do host, desenhado: notebook, monitor ou servidor.
pub(super) fn host_icon(kind: HostKind) -> Div {
    let outline = |w: f32, h: f32| {
        div()
            .w(px(w))
            .h(px(h))
            .rounded(px(2.0))
            .border_1()
            .border_color(theme::color(TEXT))
    };
    let bar = |w: f32| {
        div()
            .w(px(w))
            .h(px(1.5))
            .rounded(px(1.0))
            .bg(theme::color(TEXT))
    };
    let icon = div().w(px(16.0)).flex().flex_col().items_center();
    match kind {
        HostKind::Laptop => icon.child(outline(13.0, 9.0)).child(bar(16.0)),
        HostKind::Desktop => icon.gap(px(1.0)).child(outline(15.0, 10.0)).child(bar(7.0)),
        HostKind::Server => icon
            .gap(px(1.5))
            .child(outline(15.0, 5.5))
            .child(outline(15.0, 5.5)),
    }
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
    use super::{HostKind, kind_of_chassis};

    #[test]
    fn chassis_diz_notebook_ou_desktop() {
        assert_eq!(kind_of_chassis(Some("10\n")), HostKind::Laptop);
        assert_eq!(kind_of_chassis(Some("3\n")), HostKind::Desktop);
        assert_eq!(kind_of_chassis(None), HostKind::Laptop);
    }
}
