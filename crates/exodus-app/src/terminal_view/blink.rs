//! Cursor piscante (`cursor_blink` do config). O timer só existe enquanto
//! a janela está ativa, o terminal tem o foco e o cursor está na tela;
//! sem foco o cursor fica vazado e nada roda (CPU ~0 parado). Tecla ou
//! saída do programa recomeçam a fase com o cursor aceso.
//!
//! [`Phase`] é a regra sem GPUI (testada); a vista só liga e desliga o
//! timer e pinta o que ela diz.

use std::time::{Duration, Instant};

use gpui::Context;

use super::TerminalView;

/// Meio período: aceso por isso, apagado por isso (o dos terminais GTK).
pub const HALF_PERIOD: Duration = Duration::from_millis(600);

/// A fase do pisca a partir do último recomeço.
#[derive(Debug, Clone, Copy)]
pub struct Phase {
    since: Instant,
}

impl Phase {
    /// Começa aceso em `now`.
    #[must_use]
    pub const fn new(now: Instant) -> Self {
        Self { since: now }
    }

    /// Recomeça aceso (tecla, saída).
    pub const fn restart(&mut self, now: Instant) {
        self.since = now;
    }

    /// Aceso em `now`?
    #[must_use]
    pub fn lit(&self, now: Instant) -> bool {
        let n = now.saturating_duration_since(self.since).as_millis() / HALF_PERIOD.as_millis();
        n.is_multiple_of(2)
    }

    /// Quanto falta para a próxima troca (aceso ↔ apagado) depois de `now`.
    #[must_use]
    pub fn until_toggle(&self, now: Instant) -> Duration {
        let half = HALF_PERIOD.as_millis();
        let into = now.saturating_duration_since(self.since).as_millis() % half;
        let left = u64::try_from(half - into).unwrap_or(0);
        Duration::from_millis(left.max(1))
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aceso_e_apagado_alternam_a_cada_meio_periodo() {
        let t0 = Instant::now();
        let p = Phase::new(t0);
        assert!(p.lit(t0));
        assert!(p.lit(t0 + HALF_PERIOD - Duration::from_millis(1)));
        assert!(!p.lit(t0 + HALF_PERIOD));
        assert!(p.lit(t0 + HALF_PERIOD * 2));
    }

    #[test]
    fn recomeco_acende_e_reinicia_a_contagem() {
        let t0 = Instant::now();
        let mut p = Phase::new(t0);
        let t1 = t0 + HALF_PERIOD + Duration::from_millis(100);
        assert!(!p.lit(t1));
        p.restart(t1);
        assert!(p.lit(t1));
        assert_eq!(p.until_toggle(t1), HALF_PERIOD);
    }

    #[test]
    fn espera_ate_a_proxima_troca() {
        let t0 = Instant::now();
        let p = Phase::new(t0);
        let at = t0 + Duration::from_millis(250);
        assert_eq!(p.until_toggle(at), HALF_PERIOD - Duration::from_millis(250));
    }
}
