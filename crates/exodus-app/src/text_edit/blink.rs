//! Cursor piscante do editor (notas, campos, abas de arquivo), com a
//! mesma regra do terminal ([`crate::blink::Phase`], `cursor_blink` do
//! config): timer só com o editor focado e a janela ativa; o cursor
//! acende de novo quando muda de lugar ou o texto muda.

use std::time::Instant;

use gpui::{Context, Window};

use super::TextEditor;
use crate::blink::Phase;
use crate::settings::live::ActiveLook;

/// Estado do pisca no editor.
#[derive(Default)]
pub(super) struct CaretBlink {
    phase: Option<Phase>,
    /// Versão do texto e posição dos cursores da última pintura.
    seen: (u64, Vec<usize>),
    task: Option<gpui::Task<()>>,
}

impl TextEditor {
    /// Na pintura: liga ou solta o timer e recomeça a fase se o cursor
    /// andou. Devolve se o cursor aparece agora.
    pub(super) fn sync_caret_blink(
        &mut self,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let enabled = cx.try_global::<ActiveLook>().is_some_and(|l| l.0.blink);
        if !(enabled && focused && window.is_window_active()) {
            self.blink = CaretBlink::default();
            return true;
        }
        let now = Instant::now();
        let seen = (
            self.model.version(),
            self.model.selections().iter().map(|s| s.head).collect(),
        );
        let phase = self.blink.phase.get_or_insert(Phase::new(now));
        if seen != self.blink.seen {
            phase.restart(now);
            self.blink.seen = seen;
        }
        let lit = phase.lit(now);
        if self.blink.task.is_none() {
            self.blink.task = Some(cx.spawn_in(window, async move |this, cx| {
                loop {
                    let wait = this.update(cx, |e, _| {
                        e.blink.phase.map(|p| p.until_toggle(Instant::now()))
                    });
                    let Ok(Some(wait)) = wait else { return };
                    cx.background_executor().timer(wait).await;
                    let alive = this.update_in(cx, |e, window, cx| {
                        let keep = e.focus.is_focused(window) && window.is_window_active();
                        if !keep {
                            // Solta o próprio timer: o próximo foco liga outro.
                            e.blink = CaretBlink::default();
                        }
                        cx.notify();
                        keep
                    });
                    if !alive.unwrap_or(false) {
                        return;
                    }
                }
            }));
        }
        lit
    }
}
