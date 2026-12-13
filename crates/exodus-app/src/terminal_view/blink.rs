//! Cursor piscante (`cursor_blink` do config). O timer só existe enquanto
//! a janela está ativa, o terminal tem o foco e o cursor está na tela;
//! sem foco o cursor fica vazado e nada roda (CPU ~0 parado). Tecla ou
//! saída do programa recomeçam a fase com o cursor aceso.
//!
//! A regra (fase, meio período) é [`crate::blink::Phase`], a mesma do
//! cursor do editor de texto; aqui a vista só liga e desliga o timer.

use std::time::{Duration, Instant};

use gpui::Context;

use super::TerminalView;
use crate::blink::Phase;

/// Estado do pisca na vista.
#[derive(Default)]
pub(super) struct Blink {
    /// O config pede pisca.
    pub(super) enabled: bool,
    phase: Option<Phase>,
    task: Option<gpui::Task<()>>,
}

impl TerminalView {
    /// Para a pintura: a janela está ativa, e o cursor aparece agora?
    /// (Sempre aparece sem pisca ou sem foco.)
    pub(super) fn cursor_state(&self) -> (bool, bool) {
        let lit = match (&self.blink.task, &self.blink.phase) {
            (Some(_), Some(phase)) => phase.lit(Instant::now()),
            _ => true,
        };
        (self.active, lit)
    }

    /// Liga ou desliga o pisca (config).
    pub(super) fn set_blink(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.blink.enabled = enabled;
        self.sync_blink(cx);
    }

    /// Tecla ou saída: recomeça aceso.
    pub(super) fn restart_blink(&mut self) {
        if let Some(phase) = &mut self.blink.phase {
            phase.restart(Instant::now());
        }
    }

    /// Liga o timer se a janela e o terminal têm foco; senão, solta.
    pub(super) fn sync_blink(&mut self, cx: &mut Context<Self>) {
        let cursor = self.cache.cursor();
        let on_screen = cursor.visible && cursor.pos.is_some();
        let wanted = self.blink.enabled && self.active && self.focused && on_screen;
        if !wanted {
            self.blink.task = None;
            self.blink.phase = None;
            return;
        }
        if self.blink.task.is_some() {
            return;
        }
        self.blink.phase = Some(Phase::new(Instant::now()));
        self.blink.task = Some(cx.spawn(async move |this, cx| {
            loop {
                let wait = this.update(cx, |v, _| v.next_toggle()).ok().flatten();
                let Some(wait) = wait else { return };
                cx.background_executor().timer(wait).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        }));
    }

    /// Espera até a próxima troca; `None` = parar (cursor fora da tela
    /// ou escondido pelo programa: nada a piscar até o próximo foco).
    fn next_toggle(&mut self) -> Option<Duration> {
        let cursor = self.cache.cursor();
        let phase = self.blink.phase?;
        if !cursor.visible || cursor.pos.is_none() {
            self.blink.task = None;
            self.blink.phase = None;
            return None;
        }
        Some(phase.until_toggle(Instant::now()))
    }
}
