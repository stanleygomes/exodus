//! O desenho do app Portas: o formulário "Abrir porta…" em cima e as
//! linhas por "host › sessão". Linha com túnel: `localhost:8011 → 8010`,
//! o programa, as conexões, ↗ (navegador) e × (fecha). Sem túnel: a
//! porta, o programa e "Abrir".

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{PortRow, PortsEvent, PortsView};
use crate::app::theme::{self, BORDER, HOVER, TEXT, TEXT_DIM};
use crate::notes::style::button;
use crate::press::Press;

impl PortsView {
    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(target) = &self.target else {
            return dim_line(t!("ports.panel.no_target")).into_any_element();
        };
        let field = |f: gpui::Entity<crate::text_edit::TextEditor>, w: f32| {
            div()
                .w(px(w))
                .h(px(28.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .child(f)
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(8.0))
            .child(
                div()
                    .px(px(2.0))
                    .text_size(px(12.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(t!("ports.panel.open_in", place = target.place)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(field(self.port_field.clone(), 96.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.sub_field.clone())
                            .h(px(28.0))
                            .rounded(px(6.0))
                            .overflow_hidden(),
                    )
                    .child(
                        button("ports-open", t!("ports.panel.open"))
                            .on_press(cx.listener(|v, _, _, cx| v.submit(cx))),
                    ),
            )
            .children(self.error.clone().map(|e| {
                div()
                    .px(px(2.0))
                    .text_size(px(11.5))
                    .text_color(theme::color(0xf871_71ff))
                    .child(e)
            }))
            .into_any_element()
    }

    fn rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let mut last: Option<&str> = None;
        for (i, r) in self.rows.iter().enumerate() {
            if last != Some(r.place.as_str()) {
                out.push(group_title(&r.place, last.is_none()));
                last = Some(&r.place);
            }
            out.push(self.row(i, r, cx));
        }
        out
    }

    fn row(&self, i: usize, r: &PortRow, cx: &mut Context<Self>) -> AnyElement {
        let (name, detail) = describe(r);
        let open = PortsEvent::Open {
            host: r.host.clone(),
            session: r.session.clone(),
            remote: r.remote,
            sub: None,
        };
        let close = r.tunnel.clone().map(|block| PortsEvent::Close {
            host: r.host.clone(),
            session: r.session.clone(),
            block,
        });
        let open_label = if r.local.is_some() {
            "↗" // no-i18n: símbolo
        } else {
            t!("ports.panel.open")
        };
        div()
            .id(("port-row", i))
            .mx(px(8.0))
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .hover(|s| s.bg(theme::color(HOVER)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(TEXT))
                            .child(name),
                    )
                    .child(dim_text(detail)),
            )
            .child(button(("port-open", i), open_label).on_press(cx.listener(
                move |v, _, _, cx| {
                    let mut e = open.clone();
                    if let PortsEvent::Open { sub, .. } = &mut e {
                        *sub = v.sub(cx);
                    }
                    cx.emit(e);
                },
            )))
            .when_some(close, |d, close| {
                d.child(
                    button(("port-close", i), "×") // no-i18n: símbolo
                        .on_press(cx.listener(move |_, _, _, cx| cx.emit(close.clone()))),
                )
            })
            .into_any_element()
    }
}

impl Render for PortsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        let empty = rows.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.form(cx))
            .child(div().h(px(1.0)).bg(theme::color(BORDER)))
            .child(
                div()
                    .id("ports-list")
                    .flex_1()
                    .min_h_0()
                    .pb(px(8.0))
                    .overflow_y_scroll()
                    .children(rows)
                    .when(empty, |d| d.child(dim_line(t!("ports.panel.empty")))),
            )
    }
}

fn group_title(place: &str, first: bool) -> AnyElement {
    div()
        .px(px(18.0))
        .pt(px(if first { 10.0 } else { 16.0 }))
        .pb(px(4.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::color(TEXT))
        .child(place.to_owned())
        .into_any_element()
}

fn dim_text(text: String) -> impl IntoElement {
    div()
        .truncate()
        .text_size(px(11.5))
        .text_color(theme::color(TEXT_DIM))
        .child(text)
}

fn dim_line(text: &str) -> impl IntoElement {
    div()
        .p(px(14.0))
        .text_size(px(12.5))
        .text_color(theme::color(TEXT_DIM))
        .child(text.to_owned())
}

/// O nome da linha (`localhost:8011 → 8010`) e o detalhe (programa e
/// conexões, ou "sem túnel").
fn describe(r: &PortRow) -> (String, String) {
    let name = match r.local {
        Some(l) if l == r.remote => format!("localhost:{l}"), // no-i18n: endereço
        Some(l) => format!("localhost:{l} → {}", r.remote),   // no-i18n: endereço
        None => r.remote.to_string(),
    };
    let mut detail: Vec<String> = r.program.iter().cloned().collect();
    if r.local.is_some() {
        detail.push(tp!("ports.panel.connections", r.connections));
    } else {
        detail.push(t!("ports.panel.no_tunnel").to_owned());
    }
    (name, detail.join(" · "))
}
