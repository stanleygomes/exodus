//! Aviso de desfazer (dono, 2026-12-18): fechar aba, painel ou sessão
//! mostra embaixo, no centro, "Aba fechada", o atalho de reabrir e os
//! segundos que faltam, contando. O Rex guarda o que fechou por cerca de
//! um minuto (medido: o processo morre ~60 s depois) e então mata; o
//! aviso some junto. Reabrir pelo botão ou pelo atalho também o tira.

use std::time::{Duration, Instant};

use exodus_core::keymap::Action;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, Task, div, px,
};

use super::Root;
use super::chrome;
use super::theme::{self, ACCENT, TEXT, TEXT_DIM};
use crate::press::Press;
use crate::settings::shortcuts::pretty;

/// Quanto o Rex guarda o que fechou para o `client.undo_close`.
const GRACE: Duration = Duration::from_secs(60);
/// Passo da contagem.
const TICK: Duration = Duration::from_secs(1);

/// O que fechou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Closed {
    /// Uma aba.
    Tab,
    /// Um painel da aba.
    Pane,
    /// A sessão inteira.
    Session,
}

/// O aviso na tela.
pub(super) struct UndoToast {
    what: Closed,
    until: Instant,
    _tick: Task<()>,
}

/// Segundos que faltam (arredonda para cima: 59,2 s mostra 60).
fn secs_left(until: Instant, now: Instant) -> u64 {
    let left = until.saturating_duration_since(now);
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

impl Root {
    /// Mostra o aviso de `what` (troca o anterior: o atalho desfaz o
    /// último fechado).
    pub(super) fn show_undo(&mut self, what: Closed, cx: &mut Context<Self>) {
        let until = Instant::now() + GRACE;
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let done = this
                    .update(cx, |r, cx| {
                        let over = Instant::now() >= until;
                        if over {
                            r.undo = None;
                        }
                        cx.notify();
                        over
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        });
        self.undo = Some(UndoToast {
            what,
            until,
            _tick: tick,
        });
        cx.notify();
    }

    /// Tira o aviso (reabriu ou fechou no `×`).
    pub(super) fn hide_undo(&mut self, cx: &mut Context<Self>) {
        if self.undo.take().is_some() {
            cx.notify();
        }
    }

    /// O aviso, flutuando embaixo e no centro da janela.
    pub(super) fn undo_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let toast = self.undo.as_ref()?;
        let secs = secs_left(toast.until, Instant::now());
        let title = match toast.what {
            Closed::Tab => t!("undo.tab"),
            Closed::Pane => t!("undo.pane"),
            Closed::Session => t!("undo.session"),
        };
        let hint = self.keymap.keys_for(Action::TabReopen).first().map_or_else(
            || t!("undo.hint_no_key", secs = secs),
            |k| t!("undo.hint", key = pretty(k), secs = secs),
        );
        let reopen = div()
            .id("undo-reopen")
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .text_color(theme::color(ACCENT))
            .font_weight(FontWeight::MEDIUM)
            .hover(|s| s.bg(theme::with_alpha(ACCENT >> 8, 0.14)))
            .on_press(cx.listener(|this, _, _, cx| this.reopen(cx)))
            .child(t!("undo.reopen"));
        let close = chrome::small_svg_button("undo-close", chrome::icon::CLOSE)
            .on_press(cx.listener(|this, _, _, cx| this.hide_undo(cx)));
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(TEXT))
                    .child(title),
            )
            .child(div().text_color(theme::color(TEXT_DIM)).child(hint));
        let bubble = super::menu::float_panel()
            .id("undo-toast")
            .occlude()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .text_size(px(13.0))
            .child(body)
            .child(reopen)
            .child(close);
        Some(
            div()
                .absolute()
                .bottom(px(28.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(bubble),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contagem_arredonda_para_cima_e_para_em_zero() {
        let now = Instant::now();
        assert_eq!(secs_left(now + Duration::from_millis(59_200), now), 60);
        assert_eq!(secs_left(now + Duration::from_secs(3), now), 3);
        assert_eq!(secs_left(now, now + Duration::from_secs(1)), 0);
    }
}
