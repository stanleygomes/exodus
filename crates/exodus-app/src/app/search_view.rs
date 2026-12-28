//! O desenho da busca global (dono, 2026-12-26, a paleta do Rex no
//! celular): campo em pílula com a lupa e o `×` redondo ao lado, linhas
//! grandes e arredondadas, a escolhida no tom do destaque do tema, o atalho
//! e o `›` à direita.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::menu::float_panel;
use super::rows;
use super::search::Search;
use super::search_list::{Line, Mark, Pick, Row, Sub};
use super::theme::{self, ACCENT, HOVER, SELECTED, TEXT_DIM};
use crate::motion::MotionExt as _;
use crate::press::Press;
use crate::workspace::find::Target;

/// O cursor do campo.
const CARET: &str = "▏"; // no-i18n: glifo
/// O sinal de subnível.
const CHEVRON: &str = "›"; // no-i18n: glifo
/// Altura do campo e das linhas.
const FIELD_H: f32 = 44.0;
const ROW_H: f32 = 40.0;
/// Quanto a lista cresce antes de rolar.
const LIST_MAX_H: f32 = 440.0;
/// Opacidade do destaque na linha escolhida.
const PICKED_ALPHA: f32 = 0.24;

impl Root {
    /// O modal.
    pub(super) fn search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(search) = &self.search else {
            return div().into_any_element();
        };
        let lines = self.search_lines(search, cx);
        let empty = lines.is_empty();
        let list = self.search_list(search, &lines, cx);
        let panel = float_panel()
            .w(px(600.0))
            .rounded(px(22.0))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_size(px(15.0))
            .track_focus(&search.focus)
            .on_key_down(cx.listener(Self::on_search_key))
            .child(self.search_head(search, cx))
            .child(list)
            .when(empty, |d| {
                d.child(
                    div()
                        .py(px(14.0))
                        .flex()
                        .justify_center()
                        .text_color(theme::color(TEXT_DIM))
                        .child(t!("search.nothing")),
                )
            });
        div()
            .id("search-backdrop")
            // Sem isto o clique atravessava e chegava ao terminal de trás,
            // como nas Configurações (dono, 2026-12-16).
            .occlude()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(70.0))
            .rounded(px(self.corner))
            .bg(theme::color(super::confirm::scrim(theme::is_light())))
            // no-pointer: clicking outside the panel only closes it.
            .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child(
                div()
                    .id("search-panel")
                    // no-pointer: only keeps the click inside the panel.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(panel.pop_in("search-pop")),
            )
            .fade_in("search-veil", crate::motion::POP)
            .into_any_element()
    }

    /// O campo em pílula (com o subnível aberto antes do texto) e o `×`.
    fn search_head(&self, search: &Search, cx: &mut Context<Self>) -> gpui::Div {
        let crumb = search.level.as_ref().map(|l| sub_title(&l.sub));
        let hint = if search.level.is_some() {
            t!("search.filter")
        } else {
            t!("search.placeholder")
        };
        let text = self.search_text(search, hint, cx);
        let field = div()
            .flex_1()
            .min_w_0()
            .h(px(FIELD_H))
            .px(px(16.0))
            .rounded_full()
            .bg(theme::color(SELECTED))
            .flex()
            .items_center()
            .gap(px(10.0))
            .text_size(px(15.0))
            .child(
                gpui::svg()
                    .data(super::chrome::icon::SEARCH)
                    .flex_none()
                    .size(px(16.0))
                    .text_color(theme::color(TEXT_DIM)),
            )
            .children(crumb.map(|c| {
                div()
                    .flex_none()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme::with_alpha(ACCENT >> 8, PICKED_ALPHA))
                    .text_size(px(13.0))
                    .child(c)
            }))
            .child(text);
        div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(field)
            .child(self.search_close(cx))
    }

    /// O texto do campo com o cursor (pisca: [`super::search_caret`]); vazio,
    /// a dica apagada depois do cursor.
    fn search_text(&self, search: &Search, hint: &'static str, cx: &Context<Self>) -> gpui::Div {
        // Apagado, o cursor fica transparente: o texto não pula.
        let caret = div()
            .flex_none()
            .when(!self.search_caret_lit(cx), |d| {
                d.text_color(gpui::transparent_black())
            })
            .child(CARET);
        if search.query.is_empty() {
            // O cursor aparece já vazio: sem ele o campo não parecia focado.
            div().flex().min_w_0().child(caret).child(
                div()
                    .truncate()
                    .text_color(theme::color(TEXT_DIM))
                    .child(hint),
            )
        } else {
            div()
                .flex()
                .min_w_0()
                .child(div().truncate().child(search.query.clone()))
                .child(caret)
        }
    }

    /// O `×` redondo ao lado do campo: fecha a busca.
    fn search_close(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id("search-close")
            .flex_none()
            .size(px(FIELD_H))
            .rounded_full()
            .bg(theme::color(SELECTED))
            .hover(|s| s.bg(theme::color(HOVER)))
            .flex()
            .items_center()
            .justify_center()
            .on_press(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child(
                gpui::svg()
                    .data(super::chrome::icon::CLOSE)
                    .size(px(16.0))
                    .text_color(theme::color(TEXT_DIM)),
            )
    }

    /// A lista: títulos de grupo e linhas; rola quando passa do teto.
    fn search_list(&self, search: &Search, lines: &[Line], cx: &mut Context<Self>) -> AnyElement {
        let mut n = 0;
        let mut children = Vec::with_capacity(lines.len());
        for line in lines {
            match line {
                Line::Title(text) => children.push(group_title(text)),
                Line::Row(row) => {
                    children.push(self.search_row(search, n, row, n == search.selected, cx));
                    n += 1;
                }
            }
        }
        div()
            .id("search-list")
            .max_h(px(LIST_MAX_H))
            .overflow_y_scroll()
            .track_scroll(&search.scroll)
            .flex()
            .flex_col()
            .children(children)
            .into_any_element()
    }

    fn search_row(
        &self,
        search: &Search,
        i: usize,
        row: &Row,
        picked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self.row_body(search, row);
        let right = self.row_right(i, row, cx);
        div()
            .id(("search-row", i))
            .flex_none()
            .h(px(ROW_H))
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .rounded_full()
            .when(picked, |d| {
                d.bg(theme::with_alpha(ACCENT >> 8, PICKED_ALPHA))
            })
            .when(!picked, |d| d.hover(|s| s.bg(theme::color(HOVER))))
            .on_press(cx.listener(move |this, _, window, cx| this.run_row(i, window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(body),
            )
            .children(right)
            .into_any_element()
    }

    /// O miolo da linha: aba (com o ícone dela), sessão, nota ou texto.
    fn row_body(&self, search: &Search, row: &Row) -> Vec<AnyElement> {
        match &row.pick {
            Pick::Hit(id) => self.hit_body(id),
            Pick::Note(id) => note_body(search, id),
            _ => text_body(&row.title, row.detail.as_deref()),
        }
    }

    fn hit_body(&self, id: &str) -> Vec<AnyElement> {
        match Target::decode(id) {
            Some(Target::Tab(key)) => {
                let session = self
                    .ws
                    .session(&key.host, &key.session)
                    .map(|s| s.label.clone());
                let now = self.ws.agent_now_ms();
                let line = self.ws.tab(&key).map(|t| {
                    rows::tab_line(t, (now, false), "search-tab".into(), None).into_any_element()
                });
                let mut out: Vec<AnyElement> = line.into_iter().collect();
                out.extend(session.map(|s| dim(s).into_any_element()));
                out
            }
            Some(Target::Session { host, session }) => {
                let label = self
                    .ws
                    .session(&host, &session)
                    .map(|s| s.label.clone())
                    .unwrap_or_default();
                let host = self.ws.host(&host).map(|h| h.label.clone());
                text_body(&t!("search.session", label = label), host.as_deref())
            }
            None => Vec::new(),
        }
    }

    /// À direita: o atalho e a marca (`›`, a chave ou o ✓).
    fn row_right(&self, i: usize, row: &Row, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if let Some(keys) = &row.keys {
            out.push(dim(keys.clone()).flex_none().into_any_element());
        }
        match row.mark {
            Mark::Plain => {}
            Mark::Chevron => out.push(
                div()
                    .flex_none()
                    .text_size(px(18.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(CHEVRON)
                    .into_any_element(),
            ),
            Mark::Toggle(on) => out.push(crate::settings::widgets::toggle(
                ("search-toggle", i),
                on,
                Box::new(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.run_row(i, window, cx);
                })),
            )),
            Mark::Current => out.push(
                gpui::svg()
                    .data(super::chrome::icon::CHECK)
                    .flex_none()
                    .size(px(15.0))
                    .text_color(theme::color(ACCENT))
                    .into_any_element(),
            ),
        }
        out
    }
}

/// O nome do subnível no campo.
fn sub_title(sub: &Sub) -> &'static str {
    match sub {
        Sub::Sessions(_) => t!("search.sub.sessions"),
        Sub::Hosts => t!("search.sub.hosts"),
        Sub::Ports => t!("search.sub.ports"),
        Sub::Files => t!("search.sub.files"),
        Sub::Themes => t!("search.set.theme"),
        Sub::Mode => t!("search.set.mode"),
        Sub::Language => t!("search.set.language"),
        Sub::Font => t!("search.set.font"),
        Sub::FontSize => t!("search.set.font_size"),
        Sub::Cursor => t!("search.set.cursor"),
        Sub::CloseLast => t!("settings.tabs.on_close_last"),
        Sub::Inhibit => t!("settings.power.inhibit"),
    }
}

fn text_body(title: &str, detail: Option<&str>) -> Vec<AnyElement> {
    let mut out = vec![
        div()
            .flex_none()
            .max_w(px(360.0))
            .truncate()
            .child(title.to_owned())
            .into_any_element(),
    ];
    out.extend(detail.map(|d| dim(d.to_owned()).into_any_element()));
    out
}

fn note_body(search: &Search, id: &str) -> Vec<AnyElement> {
    let info = search.note_info.get(id);
    let title = info.map(|n| n.title.clone()).unwrap_or_default();
    let preview = info.map(|n| n.preview.clone()).unwrap_or_default();
    vec![
        gpui::svg()
            .data(super::chrome::icon::NOTE)
            .flex_none()
            .size(px(15.0))
            .text_color(theme::color(TEXT_DIM))
            .into_any_element(),
        div()
            .flex_none()
            .max_w(px(220.0))
            .truncate()
            .child(title)
            .into_any_element(),
        dim(preview).into_any_element(),
    ]
}

/// Texto secundário, cortado no fim.
fn dim(text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(12.0))
        .text_color(theme::color(TEXT_DIM))
        .child(text.into())
}

/// Título de um grupo de resultados.
fn group_title(text: &'static str) -> AnyElement {
    div()
        .flex_none()
        .px(px(14.0))
        .pt(px(8.0))
        .pb(px(4.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::color(TEXT_DIM))
        .child(text)
        .into_any_element()
}
