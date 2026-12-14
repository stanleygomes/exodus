//! O diff na tela: cabeçalho (voltar, caminho, +/−, unificado ↔ lado a
//! lado, trecho anterior/próximo), a barra de ações da seleção e as
//! linhas (só as visíveis são montadas). Clique escolhe a linha,
//! Ctrl+clique soma, arrastar escolhe o intervalo.

use crate::press::Press;
use std::ops::Range;

use exodus_core::git::PatchAction;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, ScrollStrategy, SharedString, Styled, Window, div, px,
    uniform_list,
};

use super::diff_model::{DiffSource, Layout, Row};
use super::diff_rows::LineCell;
use super::ui::{self, ROW_H, button, c, dim};
use super::view::GitView;
use crate::app::theme::BORDER;

/// Texto do botão de cada ação.
fn action_label(action: PatchAction, hunk: bool) -> &'static str {
    match (action, hunk) {
        (PatchAction::Stage, false) => t!("git.diff.stage_lines"),
        (PatchAction::Unstage, false) => t!("git.diff.unstage_lines"),
        (PatchAction::Discard, false) => t!("git.diff.discard_lines"),
        (PatchAction::Stage, true) => t!("git.diff.stage_hunk"),
        (PatchAction::Unstage, true) => t!("git.diff.unstage_hunk"),
        (PatchAction::Discard, true) => t!("git.diff.discard_hunk"),
    }
}

impl GitView {
    /// O arquivo do diff aberto, se há (o painel do diff existe enquanto
    /// houver um).
    #[must_use]
    pub fn diff_path(&self) -> Option<&str> {
        self.diff.as_ref().map(|d| d.file.path())
    }

    /// Fecha o diff (o × do painel dele).
    pub fn close_diff_pane(&mut self, cx: &mut Context<Self>) {
        self.close_diff();
        cx.notify();
    }

    /// O conteúdo do painel do diff (`super::diff_pane`).
    pub fn diff_pane_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.diff_body(window, cx)
    }

    fn diff_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(doc) = &self.diff else {
            return div().into_any_element();
        };
        let (added, removed) = doc.stats();
        let split = doc.layout == Layout::Split;
        let mode = if split {
            t!("editor.diff.unified")
        } else {
            t!("editor.diff.split")
        };
        div()
            .h(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(dim(format!("+{added}")).text_color(c(ui::ADDED)))
            .child(dim(format!("−{removed}")).text_color(c(ui::REMOVED)))
            .child(div().flex_1())
            .child(
                ui::icon_button("git-diff-prev", ui::icon::UP, t!("git.diff.prev_hunk"))
                    .on_press(cx.listener(|v, _, _, cx| v.nav_hunk(-1, cx))),
            )
            .child(
                ui::icon_button("git-diff-next", ui::icon::DOWN, t!("git.diff.next_hunk"))
                    .on_press(cx.listener(|v, _, _, cx| v.nav_hunk(1, cx))),
            )
            .child(
                button("git-diff-mode", mode).on_press(cx.listener(move |v, _, _, cx| {
                    v.layout = if split {
                        Layout::Unified
                    } else {
                        Layout::Split
                    };
                    if let Some(d) = &mut v.diff {
                        d.set_layout(v.layout);
                    }
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// Vai para o trecho anterior (`-1`) ou próximo (`1`).
    fn nav_hunk(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(doc) = &self.diff else {
            return;
        };
        let last = doc.file.hunks.len().saturating_sub(1);
        self.hunk_cursor = self.hunk_cursor.saturating_add_signed(step).min(last);
        if let Some(row) = doc.header_row(self.hunk_cursor) {
            self.diff_scroll.scroll_to_item(row, ScrollStrategy::Top);
        }
        cx.notify();
    }

    fn selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let doc = self.diff.as_ref()?;
        let bar = div()
            .h(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .border_b_1()
            .border_color(c(BORDER));
        if doc.source == DiffSource::Untracked {
            let path = vec![doc.file.path().to_owned()];
            return Some(
                bar.child(dim(t!("git.diff.new_file")))
                    .child(div().flex_1())
                    .child(
                        ui::primary("git-stage-file", t!("git.diff.stage_file"), true).on_press(
                            cx.listener(move |v, _, _, cx| {
                                v.run_op(super::ops::Op::Stage(path.clone()), cx);
                            }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        let actions = doc.source.actions();
        if actions.is_empty() {
            return None;
        }
        let count = doc.selected.len();
        if count == 0 {
            // Sem seleção, só a dica: os botões apagados só ocupavam lugar.
            let hint = dim(t!("git.diff.pick_hint")).min_w_0().truncate();
            return Some(bar.child(hint).into_any_element());
        }
        let hint = tp!("git.diff.picked", count);
        let buttons = actions.iter().map(|&action| {
            let id = SharedString::from(format!("git-sel-{action:?}"));
            let label = action_label(action, false);
            let el = if action == PatchAction::Discard {
                button(id, label).text_color(c(ui::REMOVED))
            } else {
                ui::primary(id, label, count > 0)
            };
            el.on_press(cx.listener(move |v, _, _, cx| v.apply_picks(action, None, cx)))
        });
        Some(
            bar.child(dim(hint))
                .child(div().flex_1())
                .children(buttons)
                .into_any_element(),
        )
    }

    /// A tela do diff.
    pub(super) fn diff_body(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(doc) = &self.diff else {
            return div().into_any_element();
        };
        let count = doc.rows.len();
        let list = if doc.file.binary {
            div()
                .p(px(16.0))
                .child(dim(t!("git.diff.binary")))
                .into_any_element()
        } else {
            uniform_list(
                "git-diff",
                count,
                cx.processor(|v: &mut Self, range: Range<usize>, _, cx| v.diff_rows(range, cx)),
            )
            .track_scroll(&self.diff_scroll)
            .size_full()
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, _| v.dragging = false),
            )
            .child(self.diff_header(cx))
            .children(self.selection_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .font_family(self.mono.clone())
                    .font_features(gpui::FontFeatures::disable_ligatures())
                    .child(list),
            )
            .into_any_element()
    }

    fn diff_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range.map(|i| self.diff_row(i, cx)).collect()
    }

    fn diff_row(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(doc) = &self.diff else {
            return div().into_any_element();
        };
        let row = div().id(("git-diff-row", i)).h(px(ROW_H)).w_full().flex();
        match doc.rows.get(i) {
            Some(Row::Header { hunk, text }) => self.hunk_header(row, *hunk, text, cx),
            Some(Row::Line { hunk, line }) => {
                let cell = LineCell::unified(doc, *hunk, *line);
                self.pickable(row, i, None, cx)
                    .child(cell.render())
                    .into_any_element()
            }
            Some(Row::Pair { hunk, left, right }) => {
                let mut side = |l: &Option<usize>, right: bool| {
                    let cell =
                        l.map_or_else(LineCell::blank, |l| LineCell::side(doc, *hunk, l, right));
                    let half = div()
                        .id(("git-diff-half", i * 2 + usize::from(right)))
                        .w_1_2()
                        .h_full();
                    self.pickable(half, i, Some(right), cx).child(cell.render())
                };
                row.child(side(left, false))
                    .child(div().w(px(1.0)).h_full().bg(c(BORDER)))
                    .child(side(right, true))
                    .into_any_element()
            }
            None => row.into_any_element(),
        }
    }

    /// Liga clique e arrasto de seleção num pedaço da linha.
    fn pickable(
        &self,
        el: gpui::Stateful<gpui::Div>,
        row: usize,
        side: Option<bool>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        if self
            .diff
            .as_ref()
            .is_none_or(|d| d.source.actions().is_empty())
        {
            return el;
        }
        el.cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(d) = &mut v.diff {
                        d.click(row, side, e.modifiers.control);
                        v.dragging = true;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                if !v.dragging || e.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                if let Some(d) = &mut v.diff {
                    d.drag_to(row);
                    cx.notify();
                }
            }))
    }

    fn hunk_header(
        &self,
        row: gpui::Stateful<gpui::Div>,
        hunk: usize,
        text: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let actions = self.diff.as_ref().map_or(&[][..], |d| d.source.actions());
        let buttons = actions.iter().map(|&action| {
            let id = SharedString::from(format!("git-hunk-{hunk}-{action:?}"));
            button(id, action_label(action, true))
                .h(px(18.0))
                .font_family(crate::app::theme::UI_FONT)
                .on_press(cx.listener(move |v, _, _, cx| v.apply_picks(action, Some(hunk), cx)))
        });
        row.items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .bg(c(ui::HUNK_BG))
            .child(
                dim(text.to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap(),
            )
            .children(buttons)
            .into_any_element()
    }
}
