//! Tela de branches: busca rápida (Enter troca para a primeira), criar,
//! renomear e apagar (sem merge pede "apagar mesmo assim"). Remotas sem
//! local criam a local rastreando.

use crate::press::Press;
use exodus_core::git::Branch;
use gpui::{
    AnyElement, Context, Entity, Focusable as _, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::branches::{filter, valid_name};
use super::ops::Op;
use super::ui::{self, ROW_H, button, c, dim};
use super::view::{BranchMode, GitView, Screen};
use crate::app::theme::{BORDER, HOVER};
use crate::text_edit::{EditorEvent, TextEditor};

impl GitView {
    /// Abre a tela de branches com o foco na busca.
    pub(super) fn open_branches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Branches;
        self.set_branch_mode(BranchMode::Search, window, cx);
        self.schedule_refresh(std::time::Duration::ZERO, cx);
    }

    fn set_branch_mode(&mut self, mode: BranchMode, window: &mut Window, cx: &mut Context<Self>) {
        let (hint, text) = match &mode {
            BranchMode::Search => (t!("git.branch.search"), String::new()),
            BranchMode::Create => (t!("git.branch.create"), String::new()),
            BranchMode::Rename(old) => (t!("git.branch.rename"), old.clone()),
        };
        self.branch_field.update(cx, |f, cx| {
            f.set_placeholder(hint);
            f.reset(&text, cx);
            f.select_all_text();
        });
        window.focus(&self.branch_field.focus_handle(cx), cx);
        self.branch_mode = mode;
        cx.notify();
    }

    /// Enter/Esc/digitação no campo das branches.
    pub(super) fn on_branch_field(
        &mut self,
        field: &Entity<TextEditor>,
        e: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = field.read(cx).text().trim().to_owned();
        match (e, self.branch_mode.clone()) {
            (EditorEvent::Changed, _) => cx.notify(),
            (EditorEvent::Escape, BranchMode::Search) => {
                self.screen = Screen::Main;
                cx.notify();
            }
            (EditorEvent::Escape, _) => self.set_branch_mode(BranchMode::Search, window, cx),
            (EditorEvent::Submit, BranchMode::Search) => {
                let first = filter(&self.branches, &text).first().map(|b| switch_op(b));
                if let Some(op) = first {
                    self.run_op(op, cx);
                }
            }
            (EditorEvent::Submit, mode) => self.submit_name(&text, mode, cx),
        }
    }

    fn submit_name(&mut self, name: &str, mode: BranchMode, cx: &mut Context<Self>) {
        if !valid_name(name) {
            self.notice = Some(t!("git.branch.invalid_name", name = format!("{name:?}")).into());
            return cx.notify();
        }
        let op = match mode {
            BranchMode::Rename(old) if old == name => return,
            BranchMode::Rename(old) => Op::RenameBranch {
                old,
                new: name.to_owned(),
            },
            _ => Op::CreateBranch(name.to_owned()),
        };
        self.run_op(op, cx);
    }

    /// A tela de branches.
    pub(super) fn branches_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let query = if self.branch_mode == BranchMode::Search {
            self.branch_field.read(cx).text()
        } else {
            String::new()
        };
        let list: Vec<Branch> = filter(&self.branches, &query)
            .into_iter()
            .cloned()
            .collect();
        let rows: Vec<AnyElement> = list
            .iter()
            .enumerate()
            .map(|(i, b)| self.branch_row(i, b, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(6.0))
                    .border_b_1()
                    .border_color(c(BORDER))
                    .child(
                        button("git-br-back", "←").on_press(cx.listener(|v, _, _, cx| {
                            v.screen = Screen::Main;
                            cx.notify();
                        })),
                    )
                    .child(div().flex_1().child(self.branch_field.clone()))
                    .child(button("git-br-new", t!("git.branch.new")).on_press(
                        cx.listener(|v, _, w, cx| v.set_branch_mode(BranchMode::Create, w, cx)),
                    )),
            )
            .child(
                div()
                    .id("git-br-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |d| {
                        d.child(div().p(px(12.0)).child(dim(t!("git.branch.none"))))
                    })
                    .children(rows),
            )
            .into_any_element()
    }

    fn branch_actions(&self, i: usize, b: &Branch, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut actions: Vec<AnyElement> = Vec::new();
        if !b.is_remote {
            let old = b.name.clone();
            actions.push(
                button(
                    SharedString::from(format!("git-br-ren-{i}")),
                    t!("notes.rename"),
                )
                .on_press(cx.listener(move |v, _, w, cx| {
                    v.set_branch_mode(BranchMode::Rename(old.clone()), w, cx);
                }))
                .into_any_element(),
            );
        }
        if !b.is_remote && !b.is_current {
            let name = b.name.clone();
            actions.push(
                button(
                    SharedString::from(format!("git-br-del-{i}")),
                    t!("git.delete"),
                )
                .on_press(cx.listener(move |v, _, _, cx| {
                    let op = Op::DeleteBranch {
                        name: name.clone(),
                        force: false,
                    };
                    v.ask(
                        &t!("git.branch.ask_delete", name = name),
                        t!("git.delete"),
                        op,
                        cx,
                    );
                }))
                .into_any_element(),
            );
        }
        actions
    }

    fn branch_row(&self, i: usize, b: &Branch, cx: &mut Context<Self>) -> AnyElement {
        let id = SharedString::from(format!("git-br-{i}"));
        let switch = switch_op(b);
        let track = match (b.ahead, b.behind) {
            (0, 0) => String::new(),
            (a, 0) => format!("↑{a}"),
            (0, z) => format!("↓{z}"),
            (a, z) => format!("↑{a} ↓{z}"),
        };
        let actions = self.branch_actions(i, b, cx);
        div()
            .id(id.clone())
            .group(id.clone())
            .h(px(ROW_H + 4.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .text_size(px(12.5))
            .cursor_pointer()
            .hover(|s| s.bg(c(HOVER)))
            .when(!b.is_current, |d| {
                d.on_press(cx.listener(move |v, _, _, cx| v.run_op(switch.clone(), cx)))
            })
            .child(div().w(px(12.0)).child(if b.is_current { "✓" } else { "" }))
            .child(ui::label(SharedString::from(b.name.clone())))
            .child(dim(track))
            .when(b.is_remote, |d| d.child(dim(t!("git.branch.remote"))))
            .child(ui::hover_actions(id, actions))
            .into_any_element()
    }
}

fn switch_op(b: &Branch) -> Op {
    Op::Switch {
        name: b.name.clone(),
        remote: b.is_remote,
    }
}
