//! Hover de uma aba da barra de abas (ref: `mac/IMG_8014`): o nome da
//! aba e a lista dos painéis, cada um com ícone, título, caminho e o
//! estado à direita. O tempo do agente ("trabalhando há 12 min") mora
//! aqui, não na pílula.

use exodus_core::detect::Detection;
use gpui::{
    AnyView, App, AppContext, Div, FontWeight, IntoElement, ParentElement, Render, Styled, Window,
    div, px,
};

use super::badge::sized_badge;
use super::history_tip::{BELOW_POINTER, bubble};
use super::rows::{GREEN, ORANGE, RED};
use super::theme::{self, TEXT_DIM};
use crate::workspace::order::display_name;
use crate::workspace::{AgentState, Tab, elapsed};

/// Um painel da lista.
#[derive(Clone)]
struct PaneLine {
    detection: Detection,
    name: String,
    path: String,
    state: Option<AgentState>,
}

/// O conteúdo do hover.
struct StripTip {
    name: String,
    status: Option<String>,
    panes: Vec<PaneLine>,
}

/// O estado em uma palavra e a cor dele.
fn state_word(state: AgentState) -> (&'static str, u32) {
    match state {
        AgentState::Working => (t!("agent.state.working"), theme::TEXT_DIM),
        AgentState::Blocked => (t!("agent.state.blocked"), ORANGE),
        AgentState::Done => (t!("agent.state.done"), GREEN),
        AgentState::Error => (t!("agent.state.error"), RED),
    }
}

fn pane_row(p: &PaneLine) -> Div {
    let state = p.state.map(|s| {
        let (word, color) = state_word(s);
        div()
            .flex_none()
            .text_size(px(11.5))
            .text_color(theme::color(color))
            .child(word)
    });
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().truncate().child(p.name.clone()))
        .child(
            div()
                .truncate()
                .text_size(px(11.5))
                .text_color(theme::color(TEXT_DIM))
                .child(p.path.clone()),
        );
    div()
        .py(px(3.0))
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .child(
            div()
                .pt(px(1.0))
                .child(sized_badge(&p.detection, false, 16.0)),
        )
        .child(text)
        .children(state)
}

impl Render for StripTip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let status = self.status.clone().map(|s| {
            div()
                .text_size(px(11.5))
                .text_color(theme::color(TEXT_DIM))
                .child(s)
        });
        div().pt(px(BELOW_POINTER)).child(
            bubble()
                .w(px(300.0))
                .gap(px(4.0))
                .child(
                    div()
                        .truncate()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.name.clone()),
                )
                .children(status)
                .children(self.panes.iter().map(pane_row)),
        )
    }
}

fn pane_line(t: &Tab) -> PaneLine {
    PaneLine {
        detection: t.detection.clone(),
        name: display_name(t).to_owned(),
        path: crate::path_text::shorten(&t.detection.path, None, 2),
        state: t.agent,
    }
}

/// Monta o hover da aba `tab` (copiado agora: a dica não lê o modelo).
pub(super) fn builder(
    tab: &Tab,
    now_ms: i64,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let name = display_name(tab).to_owned();
    let status = elapsed::status_line(tab, now_ms);
    let panes: Vec<PaneLine> = std::iter::once(tab)
        .chain(tab.panes.iter())
        .map(pane_line)
        .collect();
    move |_, cx| {
        let tip = StripTip {
            name: name.clone(),
            status: status.clone(),
            panes: panes.clone(),
        };
        cx.new(|_| tip).into()
    }
}
