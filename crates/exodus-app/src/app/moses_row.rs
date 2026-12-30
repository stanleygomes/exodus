//! A linha fixa do Moses na lateral, abaixo da busca: o rosto, o nome, o
//! agente (com o modelo e o host, se não é este computador) e as marcas
//! de estado da conversa.

use exodus_core::moses::MosesCommand;
use exodus_core::moses::tune::{Tune, pretty};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::theme::{self, BORDER, GROUP_BG, HOVER, ROW_SELECTED, TEXT_DIM};
use super::{LOCAL_HOST, Root};
use crate::moses::face;
use crate::press::Press as _;

/// O tamanho do rosto na linha da lateral.
const ROW_FACE: f32 = 28.0;

impl Root {
    /// A linha fixa da lateral, abaixo da busca.
    pub(super) fn moses_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.moses_shown();
        let tab = self.moses_tab().and_then(|k| self.ws.tab(&k).cloned());
        let marks = tab
            .as_ref()
            .map(|t| super::rows::state_marks(t, self.ws.agent_now_ms()))
            .unwrap_or_default();
        let chevron = gpui::svg()
            .data(super::chrome::icon::CHEVRON_RIGHT)
            .flex_none()
            .size(px(14.0))
            .text_color(theme::color(TEXT_DIM));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(self.config.moses.name().to_owned()),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme::color(TEXT_DIM))
                    .truncate()
                    .child(self.moses_subtitle()),
            );
        div()
            .id("moses-row")
            .mx(px(8.0))
            .mt(px(6.0))
            .mb(px(4.0))
            .min_h(px(46.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .rounded(px(theme::CARD_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .bg(theme::color(GROUP_BG))
            .when(selected, |d| {
                d.bg(theme::color(ROW_SELECTED))
                    .text_color(theme::on_selected(theme::TEXT))
            })
            .when(!selected, |d| d.hover(|st| st.bg(theme::color(HOVER))))
            .on_press(cx.listener(|this, _, window, cx| this.open_moses(window, cx)))
            .child(face::avatar(
                ROW_FACE,
                self.config.moses.avatar().as_deref(),
            ))
            .child(text)
            .when(marks.is_empty(), |d| d.child(chevron))
            .children(marks)
            .into_any_element()
    }

    /// A linha apagada da linha do Moses: o agente, o modelo e o host
    /// (quando não é este computador), ou o convite para configurar.
    fn moses_subtitle(&self) -> String {
        let command = &self.config.moses.command;
        let Ok(cmd) = MosesCommand::parse(command) else {
            return t!("moses.row_setup").to_owned();
        };
        let mut out = t!("moses.with", agent = cmd.launcher());
        if let Some(model) = Tune::read(command).and_then(|t| t.model) {
            out = format!("{out} · {}", pretty(&model));
        }
        if self.moses_host() != LOCAL_HOST {
            out = format!("{out} · {}", self.moses_host_label());
        }
        out
    }
}
