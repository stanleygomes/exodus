//! A caixa do commit (contador de 72, amend, Ctrl+Enter) e, sem nada para
//! commitar, o cartão de enviar (dono, 2026-12-14: um botão azul só).

use crate::press::Press;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};

use super::message;
use super::ops::Op;
use super::ui::{self, c, dim, icon};
use super::view::GitView;
use crate::app::theme::{self, ACCENT, CARD_BG, GROUP_BG, TEXT, TEXT_DIM};

impl GitView {
    /// Commit (ou amend) com a mensagem da caixa.
    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        let text = self.message.read(cx).text();
        if text.trim().is_empty() {
            self.notice = Some(t!("git.commit.need_message").into());
            return cx.notify();
        }
        let staged = self.status.as_ref().is_some_and(|s| s.has_staged());
        if !staged && !self.amend {
            self.notice = Some(t!("git.commit.nothing_staged").into());
            return cx.notify();
        }
        self.run_op(
            Op::Commit {
                message: text,
                amend: self.amend,
            },
            cx,
        );
    }

    /// Liga/desliga o amend; ligado com a caixa vazia, traz a última
    /// mensagem.
    fn toggle_amend(&mut self, cx: &mut Context<Self>) {
        self.amend = !self.amend;
        if self.amend && self.message.read(cx).text().trim().is_empty() {
            self.spawn_git(
                cx,
                |repo| repo.last_message(),
                |v, result, cx| match result {
                    Ok(Some(msg)) if v.amend => {
                        v.message.update(cx, |m, cx| m.reset(msg.trim_end(), cx));
                    }
                    Ok(_) => {}
                    Err(e) => v.report(&e),
                },
            );
        }
        cx.notify();
    }

    fn on_message_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "enter" && k.modifiers.control {
            cx.stop_propagation();
            self.commit(cx);
        }
    }

    /// Nada para commitar: no lugar da caixa, o estado e o botão azul de
    /// enviar (puxa com rebase e envia; dono, 2026-12-14).
    fn push_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let branch = self.status.as_ref().map(|s| &s.branch);
        let ahead = branch.map_or(0, |b| b.ahead);
        let published = branch.is_some_and(|b| b.upstream.is_some());
        let (state, label) = if !published {
            (
                t!("git.nothing_to_commit").to_owned(),
                t!("git.publish").to_owned(),
            )
        } else if ahead > 0 {
            (
                t!("git.ahead", count = ahead),
                t!("git.push_count", count = ahead),
            )
        } else {
            (t!("git.synced").to_owned(), t!("git.push").to_owned())
        };
        card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(done_icon())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(c(TEXT))
                                    .child(t!("git.nothing_to_commit")),
                            )
                            .child(dim(state)),
                    ),
            )
            .child(
                // Rodando: o nome da operação ("Enviando…") e o carregando
                // no lugar da seta (dono, 2026-12-16).
                ui::primary("git-sync", self.busy.unwrap_or(&label), self.busy.is_none())
                    .w_full()
                    .gap(px(6.0))
                    .map(|b| match self.busy {
                        Some(_) => b.child(ui::spinner("git-sync-spin", 14.0, c(TEXT_DIM))),
                        None => b.child(
                            gpui::svg()
                                .data(icon::PUSH)
                                .size(px(14.0))
                                .text_color(gpui::white()),
                        ),
                    })
                    .on_press(cx.listener(|v, _, _, cx| v.run_op(Op::Sync, cx))),
            )
            .into_any_element()
    }

    /// Há algo para commitar (ou o amend está ligado)?
    fn has_work(&self) -> bool {
        self.amend
            || self.status.as_ref().is_some_and(|s| {
                !s.staged.is_empty()
                    || !s.changes.is_empty()
                    || !s.untracked.is_empty()
                    || !s.conflicts.is_empty()
            })
    }

    /// A mensagem, o amend, o contador e o botão azul de commit; sem nada
    /// para commitar, o de enviar.
    pub(super) fn commit_box(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.has_work() {
            return self.push_box(cx);
        }
        let text = self.message.read(cx).text();
        let counter = message::counter(&text);
        let staged = self.status.as_ref().map_or(0, |s| s.staged.len());
        let label = if self.amend {
            t!("git.commit.amend").to_owned()
        } else if staged > 0 {
            t!("git.commit.count", count = staged)
        } else {
            t!("git.commit.commit").to_owned()
        };
        let ready = !text.trim().is_empty() && (staged > 0 || self.amend);
        card()
            .child(
                div()
                    .h(px(72.0))
                    .rounded(px(8.0))
                    .bg(theme::solid(CARD_BG))
                    .border_1()
                    .border_color(c(if counter.warn {
                        ui::REMOVED
                    } else {
                        0x0000_0000
                    }))
                    .overflow_hidden()
                    .capture_key_down(cx.listener(Self::on_message_key))
                    .child(self.message.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.amend_toggle(cx))
                    .child(div().flex_1())
                    .child(dim(counter.text).when(counter.warn, |d| d.text_color(c(ui::REMOVED)))),
            )
            .child(
                ui::primary(
                    "git-commit",
                    self.busy.unwrap_or(&label),
                    ready && self.busy.is_none(),
                )
                .w_full()
                .gap(px(6.0))
                .when(self.busy.is_some(), |b| {
                    b.child(ui::spinner("git-commit-spin", 14.0, c(TEXT_DIM)))
                })
                .on_press(cx.listener(|v, _, _, cx| v.commit(cx))),
            )
            .into_any_element()
    }

    /// "Amend" com a caixinha de marcar.
    fn amend_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.amend;
        div()
            .id("git-amend")
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(12.5))
            .text_color(c(if on { TEXT } else { TEXT_DIM }))
            .cursor_pointer()
            .on_press(cx.listener(|v, _, _, cx| v.toggle_amend(cx)))
            .child(
                div()
                    .size(px(15.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| {
                        if on {
                            d.bg(c(ACCENT)).child(
                                gpui::svg()
                                    .data(icon::CHECK)
                                    .size(px(11.0))
                                    .text_color(gpui::white()),
                            )
                        } else {
                            d.border_1().border_color(c(TEXT_DIM))
                        }
                    }),
            )
            .child(t!("git.commit.amend"))
            .into_any_element()
    }
}

/// O cartão da caixa do commit (e do enviar), com margem e cantos da
/// lateral.
fn card() -> gpui::Div {
    div()
        .flex_none()
        .mx(px(12.0))
        .mb(px(10.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .rounded(px(10.0))
        .bg(c(GROUP_BG))
}

/// O sinal de "tudo commitado" do cartão de enviar.
fn done_icon() -> gpui::Div {
    div()
        .flex_none()
        .size(px(28.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::with_alpha(ui::ADDED >> 8, 0.16))
        .child(
            gpui::svg()
                .data(icon::CHECK)
                .size(px(15.0))
                .text_color(c(ui::ADDED)),
        )
}
