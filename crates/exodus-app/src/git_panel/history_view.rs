//! Aba Histórico: o log de todas as branches com o grafo desenhado
//! (uma cor por coluna), hash, refs, assunto, autor e data relativa.
//! Rolagem infinita: a próxima página é lida quando a tela chega perto
//! do fim. Clique abre os arquivos do commit.

use std::ops::Range;

use exodus_core::git::{EdgeKind, GraphCommit, GraphRow};
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    Pixels, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder, px, size, uniform_list,
};

use super::diff_model::DiffSource;
use super::history::{now, relative};
use super::ui::{self, LOG_ROW_H, c, dim, lane};
use super::view::GitView;
use crate::app::theme::{HOVER, TEXT};

/// Largura de uma coluna do grafo.
const LANE_W: f32 = 12.0;
/// Colunas desenhadas no máximo (o resto é cortado).
const MAX_LANES: usize = 12;

impl GitView {
    /// A aba Histórico.
    pub(super) fn history_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.history.commits.len();
        if count == 0 {
            let text = if self.history.loading() {
                "Lendo o histórico…"
            } else {
                "Sem commits ainda."
            };
            return div().p(px(16.0)).child(dim(text)).into_any_element();
        }
        let graph_w = LANE_W * self.history.max_columns().min(MAX_LANES) as f32 + 6.0;
        let now = now();
        uniform_list(
            "git-log",
            count,
            cx.processor(move |v: &mut Self, range: Range<usize>, _, cx| {
                v.more_history(range.end, cx);
                range
                    .filter_map(|i| v.history.commits.get(i).cloned().map(|c| (i, c)))
                    .map(|(i, commit)| log_row(i, &commit, graph_w, now, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.log_scroll)
        .size_full()
        .into_any_element()
    }
}

fn log_row(
    i: usize,
    gc: &GraphCommit,
    graph_w: f32,
    now: i64,
    cx: &mut Context<GitView>,
) -> AnyElement {
    let commit = &gc.commit;
    let short: String = commit.hash.chars().take(7).collect();
    let date = relative(commit.timestamp, now);
    let (title, hash) = (commit.subject.clone(), commit.hash.clone());
    let meta = format!("{} · {date}", commit.author_name);
    let graph = gc.graph.clone();
    div()
        .id(("git-log-row", i))
        .h(px(LOG_ROW_H))
        .flex()
        .items_center()
        .gap(px(6.0))
        .pr(px(8.0))
        .text_size(px(12.5))
        .cursor_pointer()
        .hover(|s| s.bg(c(HOVER)))
        .on_click(cx.listener(move |v, _, _, cx| {
            let source = DiffSource::Commit(hash.clone());
            v.open_detail(title.clone(), meta.clone(), hash.clone(), source, cx);
        }))
        .child(
            div().flex_none().w(px(graph_w)).h_full().child(
                canvas(|_, _, _| (), move |b, (), w, _| paint_graph(&graph, b, w)).size_full(),
            ),
        )
        .children(commit.refs.iter().map(|r| ref_chip(r, gc.graph.color)))
        .child(ui::label(SharedString::from(commit.subject.clone())))
        .child(
            dim(commit.author_name.clone())
                .flex_none()
                .max_w(px(110.0))
                .overflow_hidden()
                .whitespace_nowrap(),
        )
        .child(dim(date).flex_none())
        .child(dim(short).flex_none().font_family("monospace"))
        .into_any_element()
}

/// Selo de uma ref (`HEAD -> main`, `origin/main`, `tag: v1`).
fn ref_chip(name: &str, color: usize) -> AnyElement {
    let head = name.starts_with("HEAD");
    let text = name.strip_prefix("HEAD -> ").unwrap_or(name).to_owned();
    div()
        .flex_none()
        .px(px(5.0))
        .rounded(px(4.0))
        .text_size(px(11.0))
        .border_1()
        .border_color(lane(color))
        .text_color(c(TEXT))
        .when(head, |d| d.bg(lane(color).opacity(0.35)))
        .child(SharedString::from(text))
        .into_any_element()
}

/// Desenha as arestas e o ponto do commit de uma linha.
fn paint_graph(row: &GraphRow, b: Bounds<Pixels>, window: &mut Window) {
    let x = |col: usize| b.origin.x + px(LANE_W * col.min(MAX_LANES) as f32 + LANE_W / 2.0 + 2.0);
    let (top, bottom) = (b.origin.y, b.origin.y + b.size.height);
    let mid = top + b.size.height / 2.0;
    for e in &row.edges {
        let (from, to) = match e.kind {
            EdgeKind::Through => (point(x(e.from), top), point(x(e.to), bottom)),
            EdgeKind::In => (point(x(e.from), top), point(x(e.to), mid)),
            EdgeKind::Out => (point(x(e.from), mid), point(x(e.to), bottom)),
        };
        let mut path = PathBuilder::stroke(px(1.5));
        path.move_to(from);
        if from.x == to.x {
            path.line_to(to);
        } else {
            // Curva suave: sai na vertical e chega na vertical.
            let ctrl_y = if e.kind == EdgeKind::Out {
                to.y
            } else {
                from.y
            };
            path.curve_to(
                to,
                point(
                    if e.kind == EdgeKind::Out {
                        to.x
                    } else {
                        from.x
                    },
                    ctrl_y,
                ),
            );
        }
        if let Ok(p) = path.build() {
            window.paint_path(p, lane(e.color));
        }
    }
    let r = 4.0;
    let dot = Bounds::new(
        point(x(row.column) - px(r), mid - px(r)),
        size(px(r * 2.0), px(r * 2.0)),
    );
    window.paint_quad(fill(dot, lane(row.color)).corner_radii(px(r)));
}
