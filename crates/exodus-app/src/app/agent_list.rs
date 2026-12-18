//! A lateral no modo agentes (dono, 2026-12-18): o pulso do rodapé troca
//! a árvore de hosts e sessões pela lista de todos os agentes, separada
//! em "precisa de você", "trabalhando" e "concluído" (a lógica mora em
//! `workspace::agent_list`). Clicar leva para a aba; o pulso de novo
//! volta para as sessões.

use gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::chrome;
use super::rows;
use super::theme::{self, HOVER, ROW_RADIUS, ROW_SELECTED, SELECTED, TEXT_DIM};
use crate::press::Press;
use crate::workspace::agent_list::{Entry, Group, entries};
use crate::workspace::elapsed;
use crate::workspace::order::display_name;

/// Lado do ícone da linha.
const BADGE: f32 = 22.0;

impl Root {
    /// O pulso do rodapé: marcado no modo agentes.
    pub(super) fn agents_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.agent_view;
        let tip = if on {
            t!("sidebar.agents.on")
        } else {
            t!("sidebar.agents.off")
        };
        chrome::footer_button("agents", chrome::icon::PULSE)
            .when(on, |d| d.bg(theme::color(SELECTED)))
            .tooltip(super::history_tip::text(tip))
            .on_press(cx.listener(|this, _, _, cx| {
                this.agent_view = !this.agent_view;
                cx.notify();
            }))
    }

    /// As linhas do modo agentes: título de cada grupo e os agentes dele.
    pub(super) fn agent_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let all = entries(&self.ws);
        if all.is_empty() {
            return vec![empty_line()];
        }
        let now = self.ws.agent_now_ms();
        let many_hosts = self.ws.hosts.len() > 1;
        let mut out = Vec::new();
        let mut last = None;
        for (i, e) in all.iter().enumerate() {
            if last != Some(e.group) {
                let count = all.iter().filter(|x| x.group == e.group).count();
                out.push(group_head(e.group, count, last.is_none()));
                last = Some(e.group);
            }
            out.push(self.agent_row(i, e, (now, many_hosts), cx));
        }
        out
    }

    fn agent_row(
        &self,
        i: usize,
        e: &Entry<'_>,
        (now, many_hosts): (i64, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.active.as_ref() == Some(&e.key);
        let key = e.key.clone();
        let place = if many_hosts {
            format!("{} · {}", e.session, e.host)
        } else {
            e.session.to_owned()
        };
        let when = e.at_ms.map(|at| elapsed::ago(now - at));
        let dim = if selected {
            theme::on_selected(TEXT_DIM)
        } else {
            theme::color(TEXT_DIM)
        };
        let first = div()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(div().flex_1().min_w_0().truncate().child(title(e)))
            .children(rows::state_marks(e.tab, now));
        let second = div()
            .min_w_0()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .text_size(px(12.0))
            .text_color(dim)
            .child(div().flex_1().min_w_0().truncate().child(place))
            .children(when.map(|w| div().flex_none().child(w)));
        div()
            .id(ElementId::Name(SharedString::from(format!(
                "agent:{}:{i}",
                e.key.window
            ))))
            .py(px(6.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .rounded(px(ROW_RADIUS))
            .when(selected, |d| {
                d.bg(theme::color(ROW_SELECTED))
                    .text_color(theme::on_selected(theme::TEXT))
            })
            .when(!selected, |d| d.hover(|st| st.bg(theme::color(HOVER))))
            .on_press(cx.listener(move |this, _, window, cx| this.activate(&key, window, cx)))
            .child(super::badge::sized_badge(&e.tab.detection, e.unseen, BADGE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(first)
                    .child(second),
            )
            .into_any_element()
    }
}

/// O nome da linha: a pergunta de quem espera, se houver; senão o nome
/// da aba.
fn title(e: &Entry<'_>) -> String {
    let ask = (e.group == Group::Waiting)
        .then(|| e.tab.agent_info.msg.clone())
        .flatten()
        .filter(|m| !m.trim().is_empty());
    ask.unwrap_or_else(|| display_name(e.tab).to_owned())
}

/// O título de um grupo com quantos tem.
fn group_head(group: Group, count: usize, first: bool) -> AnyElement {
    let name = match group {
        Group::Waiting => t!("sidebar.agents.waiting"),
        Group::Working => t!("sidebar.agents.working"),
        Group::Done => t!("sidebar.agents.done"),
    };
    div()
        .h(px(26.0))
        .mt(px(if first { 4.0 } else { 14.0 }))
        .mb(px(2.0))
        .pl(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(TEXT_DIM))
        .child(name)
        .child(div().opacity(0.7).child(count.to_string()))
        .into_any_element()
}

/// Sem nenhum agente aberto.
fn empty_line() -> AnyElement {
    div()
        .pt(px(16.0))
        .px(px(10.0))
        .text_size(px(13.0))
        .text_color(theme::color(TEXT_DIM))
        .child(t!("sidebar.agents.empty"))
        .into_any_element()
}
