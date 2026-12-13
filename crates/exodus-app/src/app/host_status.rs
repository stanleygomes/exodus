//! Estado do host na lateral (DESIGN.md "Barra lateral"): a etiqueta no
//! cabeçalho (t!("status.offline"), t!("status.error")) e, embaixo, o porquê em até duas linhas
//! (o texto inteiro na dica) com t!("host.retry"), que disca na hora em
//! vez de esperar a próxima tentativa.

use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};

use super::Root;
use super::theme::{self, TEXT_DIM};
use crate::press::Press;
use crate::workspace::{Host, HostStatus};

/// Vermelho claro do erro do host (contraste bom sobre a lateral).
const ERROR_TEXT: u32 = 0xf8_7171ff;

/// Etiqueta curta no cabeçalho do host (nada quando conectado).
pub(super) fn status_tag(status: &HostStatus) -> Option<Div> {
    let (text, color) = match status {
        HostStatus::Online => return None,
        HostStatus::Connecting => (t!("status.connecting"), TEXT_DIM),
        HostStatus::Offline(_) => (t!("status.offline"), TEXT_DIM),
        HostStatus::Error(_) => (t!("status.error"), ERROR_TEXT),
    };
    Some(
        div()
            .flex_none()
            .text_size(px(10.5))
            .text_color(theme::color(color))
            .child(text),
    )
}

/// O porquê e a cor; `None` conectado ou conectando.
fn why(status: &HostStatus) -> Option<(&String, u32)> {
    match status {
        HostStatus::Offline(why) => Some((why, TEXT_DIM)),
        HostStatus::Error(why) => Some((why, ERROR_TEXT)),
        HostStatus::Online | HostStatus::Connecting => None,
    }
}

impl Root {
    /// O porquê do host fora do ar (até 2 linhas, o resto na dica) e o
    /// t!("host.retry"), embaixo do cabeçalho.
    pub(super) fn host_status_detail(&self, host: &Host, cx: &mut Context<Self>) -> Option<Div> {
        let (why, color) = why(&host.status)?;
        let text = SharedString::from(why.clone());
        let id = host.id.clone();
        let retry = div()
            .id(SharedString::from(format!("host-retry:{}", host.id)))
            .mt(px(3.0))
            .px(px(6.0))
            .py(px(1.0))
            .ml(px(-6.0))
            .rounded(px(5.0))
            .text_color(theme::color(theme::ACCENT))
            .font_weight(gpui::FontWeight::MEDIUM)
            .hover(|s| s.bg(theme::color(theme::HOVER)))
            .on_press(cx.listener(move |this, _, _, cx| this.retry_host(&id, cx)))
            .child(t!("host.retry"));
        Some(
            div()
                .pl(px(30.0))
                .pr(px(6.0))
                .pb(px(2.0))
                .flex()
                .flex_col()
                .items_start()
                .text_size(px(11.0))
                .child(
                    div()
                        .id(SharedString::from(format!("host-why:{}", host.id)))
                        .text_color(theme::color(color))
                        .line_clamp(2)
                        .tooltip(super::history_tip::text(text.clone()))
                        .child(text),
                )
                .child(retry),
        )
    }
}
