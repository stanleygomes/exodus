//! Aba Stash: guardar (mensagem opcional, com ou sem não rastreados) e a
//! lista com aplicar, pop, apagar (com confirmação) e clique para ver os
//! arquivos e o diff.

use crate::press::Press;
use exodus_core::git::StashEntry;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::diff_model::DiffSource;
use super::history::{now, relative};
use super::ops::{Op, StashRef};
use super::ui::{self, ROW_H, button, c, dim};
use super::view::GitView;
use crate::app::theme::{BORDER, HOVER};
use crate::text_edit::{EditorEvent, TextEditor};

impl GitView {
    fn stash_push(&mut self, cx: &mut Context<Self>) {
        let message = self.stash_field.read(cx).text();
        self.run_op(
            Op::StashPush {
                message,
                untracked: self.stash_untracked,
            },
            cx,
        );
    }

    /// Enter no campo guarda o stash.
    pub(super) fn on_stash_field(
        &mut self,
        _: &Entity<TextEditor>,
        e: &EditorEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *e == EditorEvent::Submit {
            self.stash_push(cx);
        }
    }

    /// A aba Stash.
    pub(super) fn stash_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let check = if self.stash_untracked {
            t!("git.stash.untracked_on")
        } else {
            t!("git.stash.untracked_off")
        };
        let now = now();
        let rows: Vec<AnyElement> = self
            .stashes
            .clone()
            .iter()
            .map(|s| self.stash_row(s, now, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(c(BORDER))
                    .child(self.stash_field.clone())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(button("git-stash-untracked", check).on_press(cx.listener(
                                |v, _, _, cx| {
                                    v.stash_untracked = !v.stash_untracked;
                                    cx.notify();
                                },
                            )))
                            .child(div().flex_1())
                            .child(
                                ui::primary("git-stash-push", t!("git.stash.push"), true)
                                    .on_press(cx.listener(|v, _, _, cx| v.stash_push(cx))),
                            ),
                    ),
            )
            .child(
                div()
                    .id("git-stash-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |d| {
                        d.child(div().p(px(12.0)).child(dim(t!("git.stash.none"))))
                    })
                    .children(rows),
            )
            .into_any_element()
    }

    fn stash_row(&self, s: &StashEntry, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let i = s.index;
        let id = SharedString::from(format!("git-stash-{i}"));
        let (title, meta) = (s.message.clone(), relative(s.timestamp, now));
        let hash = s.hash.clone();
        div()
            .id(id.clone())
            .group(id.clone())
            .h(px(ROW_H + 8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .text_size(px(12.5))
            .cursor_pointer()
            .hover(|st| st.bg(c(HOVER)))
            .on_press(cx.listener(move |v, _, _, cx| {
                v.open_detail(
                    title.clone(),
                    meta.clone(),
                    hash.clone(),
                    DiffSource::Stash(i),
                    cx,
                );
            }))
            .child(dim(format!("{{{i}}}")))
            .child(ui::label(SharedString::from(
                stash_title(&s.message).to_owned(),
            )))
            .child(dim(relative(s.timestamp, now)))
            .child(ui::hover_actions(id, self.stash_actions(s, cx)))
            .into_any_element()
    }

    fn stash_actions(&self, s: &StashEntry, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let i = s.index;
        let at = StashRef {
            index: i,
            hash: s.hash.clone(),
        };
        let btn = |what: &str, label: &'static str| {
            button(SharedString::from(format!("git-stash-{what}-{i}")), label)
        };
        let (apply, pop, drop) = (at.clone(), at.clone(), at);
        let message = s.message.clone();
        vec![
            btn("apply", t!("git.stash.apply"))
                .on_press(cx.listener(move |v, _, _, cx| {
                    v.run_op(Op::StashApply(apply.clone()), cx);
                }))
                .into_any_element(),
            btn("pop", t!("git.stash.pop"))
                .on_press(cx.listener(move |v, _, _, cx| v.run_op(Op::StashPop(pop.clone()), cx)))
                .into_any_element(),
            btn("drop", t!("git.delete"))
                .on_press(cx.listener(move |v, _, _, cx| {
                    let q = t!(
                        "git.stash.ask_drop",
                        index = format!("{{{i}}}"),
                        message = message
                    );
                    v.ask(&q, t!("git.delete"), Op::StashDrop(drop.clone()), cx);
                }))
                .into_any_element(),
        ]
    }
}

/// A mensagem do stash sem o `On <branch>: ` que o git põe na frente.
fn stash_title(message: &str) -> &str {
    message
        .strip_prefix("On ")
        .and_then(|rest| rest.split_once(": "))
        .map_or(message, |(_, title)| title)
}
