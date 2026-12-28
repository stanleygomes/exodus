//! O desenho da aba Arquivos: a busca fixa no topo e, embaixo, a árvore
//! ou os resultados da busca, nas linhas da lista do Git.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    radians, uniform_list,
};

use super::glyph::glyph;
use super::kind;
use super::marks::is_hidden;
use super::tree::Row;
use super::{FilesView, Place};
use crate::app::chrome::{icon, search_pill};
use crate::app::theme::{self, ACCENT, GROUP_BG, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};
use crate::git_panel::ui::letter_color;
use crate::press::Press;

/// Altura de uma linha (a da lista do Git).
const LIST_ROW_H: f32 = 28.0;
/// Altura do campo de busca.
const SEARCH_H: f32 = 28.0;
/// Opacidade da linha oculta ou ignorada.
const FADED: f32 = 0.5;
/// Recuo por nível da árvore.
const INDENT: f32 = 12.0;

/// O que uma linha mostra (ver [`FilesView::parts`]).
pub(super) struct Parts {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) depth: usize,
    pub(super) dir: bool,
    pub(super) open: bool,
    pub(super) folder: String,
    pub(super) meta: super::columns::Meta,
}

/// Uma linha da lista: da árvore ou da busca (caminho relativo).
#[derive(Debug, Clone)]
pub(super) enum Line {
    Tree(Row),
    Hit(String),
}

impl FilesView {
    pub(super) fn lines(&self) -> Vec<Line> {
        if !self.query.trim().is_empty() {
            return self.hits.iter().cloned().map(Line::Hit).collect();
        }
        self.tree
            .as_ref()
            .map(|t| t.rows().into_iter().map(Line::Tree).collect())
            .unwrap_or_default()
    }

    fn message(&self) -> Option<&'static str> {
        match &self.place {
            Place::None => Some(t!("files.no_folder")),
            Place::Remote => Some(t!("files.remote")),
            Place::Dir(_) if !self.query.trim().is_empty() && self.hits.is_empty() => {
                Some(t!("search.nothing"))
            }
            Place::Dir(_) => None,
        }
    }

    /// O que uma linha mostra: caminho, nome, nível, se é pasta (e
    /// aberta) e, na busca, a pasta do arquivo.
    pub(super) fn parts(&self, line: &Line) -> Parts {
        match line {
            Line::Tree(r) => Parts {
                path: r.node.path.clone(),
                name: r.node.name.clone(),
                depth: r.depth,
                dir: r.node.dir,
                open: r.open,
                folder: String::new(),
                meta: r.node.meta,
            },
            Line::Hit(rel) => {
                let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
                let root = self.tree.as_ref().map(|t| t.root().join(rel));
                let meta = root
                    .as_deref()
                    .map(super::columns::Meta::of)
                    .unwrap_or_default();
                Parts {
                    path: root.unwrap_or_else(|| PathBuf::from(rel)),
                    name: name.to_owned(),
                    depth: 0,
                    dir: false,
                    open: false,
                    folder: folder.to_owned(),
                    meta,
                }
            }
        }
    }

    fn line(&self, i: usize, line: &Line, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let Parts {
            path,
            name,
            depth,
            dir,
            open,
            folder,
            meta,
        } = self.parts(line);
        // A pílula de destaque é do cursor com a lista focada; fora dela, do
        // arquivo aberto no cartão. O aberto que não é o cursor fica cinza
        // (a seleção inativa do Finder).
        let opened = !dir && self.selected.as_ref() == Some(&path);
        let at_cursor = self.cursor.as_ref() == Some(&path);
        let on = if focused { at_cursor } else { opened };
        let dim_pill = focused && opened && !at_cursor;
        // Oculto e ignorado pelo git ficam apagados (como no Finder).
        let faded = is_hidden(&name) || self.marks.is_ignored(&path);
        let target = path.clone();
        let row = div()
            .id(("files-row", i))
            .h_full()
            .flex()
            .items_center()
            .gap(px(5.0))
            .pl(px(6.0 + INDENT * depth as f32))
            .pr(px(8.0))
            .rounded(px(theme::ROW_RADIUS - 3.0))
            .text_size(px(13.0))
            .cursor_pointer()
            .map(|d| {
                if on {
                    d.bg(theme::color(ACCENT)).text_color(on_pill())
                } else if dim_pill {
                    d.bg(theme::color(ROW_SELECTED))
                        .text_color(theme::on_selected(TEXT))
                } else {
                    d.text_color(theme::color(TEXT))
                        .hover(|s| s.bg(theme::color(HOVER)))
                }
            })
            .child(chevron(dir, open))
            .child(label(&path, name, dir, on, faded))
            .when(!folder.is_empty(), |d| d.child(folder_label(folder, on)))
            .when(self.wide, |d| d.child(div().flex_1()))
            .children(self.marks.letter(&path, dir).map(|l| status(l, dir, on)))
            .when(self.wide, |d| {
                d.child(super::columns::cells(&path, dir, meta))
            });
        let row = Self::row_events(row, target, dir, cx);
        div()
            .w_full()
            .h(px(LIST_ROW_H))
            .px(px(6.0))
            // Zebra do Finder: uma linha sim, uma não, bem de leve.
            .when(i % 2 == 1, |d| d.bg(theme::color(GROUP_BG)))
            .child(row)
            .into_any_element()
    }

    /// Clique direito (menu) e clique (cursor, foco, abrir ou abrir a
    /// pasta) de uma linha.
    fn row_events(
        row: gpui::Stateful<Div>,
        target: PathBuf,
        dir: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        // no-pointer: o clique direito abre o menu; a linha já tem a mãozinha.
        row.on_mouse_down(gpui::MouseButton::Right, {
            let target = target.clone();
            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                v.open_menu(e.position, Some((target.clone(), dir)), cx);
            })
        })
        .on_drag(super::drag::payload(target.clone()), |p, _, _, cx| {
            let name = p.paths().first().and_then(|p| p.file_name());
            let name = name.map(|n| n.to_string_lossy().into_owned());
            cx.new(|_| super::drag::FileGhost(name.unwrap_or_default().into()))
        })
        .on_press(cx.listener(move |v, _, window, cx| {
            v.cursor = Some(target.clone());
            window.focus(&v.list_focus, cx);
            if dir {
                v.toggle(&target, cx);
            } else {
                v.open(target.clone(), cx);
            }
        }))
    }

    fn search_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let clear = (!self.query.is_empty()).then(|| {
            div()
                .id("files-search-clear")
                .flex_none()
                .size(px(16.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(theme::color(HOVER)))
                .on_press(cx.listener(|v, _, _, cx| v.clear_search(cx)))
                .child(
                    gpui::svg()
                        .data(icon::CLOSE)
                        .size(px(10.0))
                        .text_color(theme::color(TEXT_DIM)),
                )
        });
        div()
            .flex_none()
            .p(px(8.0))
            .child(
                search_pill(SEARCH_H)
                    .capture_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, window, cx| {
                        if e.keystroke.key == "down" {
                            cx.stop_propagation();
                            v.enter_list(window, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(18.0))
                            .child(self.search.clone()),
                    )
                    .children(clear),
            )
            .into_any_element()
    }
}

/// Texto e ícone na pílula de seleção (cor de destaque): branco, como
/// no Finder.
pub(super) fn on_pill() -> gpui::Hsla {
    theme::solid(0xFF_FFFF)
}

/// Ícone e nome; `faded`: oculto ou ignorado.
fn label(path: &std::path::Path, name: String, dir: bool, on: bool, faded: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        // Encolhe antes da letra do git: o nome corta com "…", não passa
        // por cima dela.
        .flex_shrink(1.0)
        .min_w_0()
        .when(faded, |d| d.opacity(FADED))
        .child(glyph(kind::of(path, dir), on))
        .child(div().min_w_0().truncate().child(SharedString::from(name)))
}

/// O estado do git no fim da linha: a letra do arquivo (cor do painel
/// Git) ou, na pasta, um ponto na cor da mudança mais forte de dentro.
fn status(letter: char, dir: bool, on: bool) -> AnyElement {
    let color = if on {
        on_pill()
    } else {
        theme::color(letter_color(letter))
    };
    let mark = div().flex_none().ml_auto().pl(px(6.0));
    if dir {
        mark.child(div().size(px(6.0)).rounded_full().bg(color))
            .into_any_element()
    } else {
        mark.text_size(px(11.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(color)
            .child(SharedString::from(letter.to_string()))
            .into_any_element()
    }
}

/// A pasta do arquivo, apagada, ao lado do nome (resultado da busca).
fn folder_label(folder: String, on: bool) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(px(12.0))
        .text_color(if on {
            on_pill()
        } else {
            theme::color(TEXT_DIM)
        })
        .child(SharedString::from(folder))
}

/// A seta das pastas (vazio do mesmo tamanho nos arquivos, para alinhar).
fn chevron(dir: bool, open: bool) -> AnyElement {
    if !dir {
        return div().flex_none().size(px(13.0)).into_any_element();
    }
    let angle: f32 = if open { 0.0 } else { -90.0 };
    gpui::svg()
        .data(icon::CHEVRON_DOWN)
        .flex_none()
        .size(px(13.0))
        .text_color(theme::color(TEXT_DIM))
        .with_transformation(gpui::Transformation::rotate(radians(angle.to_radians())))
        .into_any_element()
}

impl Render for FilesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.lines();
        let focused = self.list_focus.is_focused(window);
        let body = match self.message() {
            Some(text) if lines.is_empty() => div()
                .p(px(14.0))
                .text_size(px(12.5))
                .text_color(theme::color(TEXT_DIM))
                .child(text)
                .into_any_element(),
            _ => uniform_list(
                "files-list",
                lines.len(),
                cx.processor(move |v: &mut Self, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|i| lines.get(i).map(|l| v.line(i, l, focused, cx)))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .size_full()
            .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.search_bar(cx))
            .when(self.wide && self.message().is_none(), |d| {
                d.child(super::columns::header())
            })
            .children(self.name_bar())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.list_focus)
                    .relative()
                    .child(self.width_probe(cx))
                    .on_key_down(cx.listener(Self::on_list_key))
                    // no-pointer: clique direito no vazio abre o menu da pasta.
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
                            v.open_menu(e.position, None, cx);
                        }),
                    )
                    .child(body)
                    .children(self.preview_view(cx)),
            )
            .children(self.path_bar(cx))
            .children(self.menu_view(cx))
    }
}
