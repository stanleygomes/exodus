//! Fase do cursor piscante (`cursor_blink` do config), sem GPUI: aceso e
//! apagado alternam a cada [`HALF_PERIOD`] desde o último recomeço
//! (tecla, saída, cursor movido). Quem desenha (terminal, editor de
//! texto) liga um timer só enquanto tem o foco e pergunta [`Phase::lit`].

use std::time::{Duration, Instant};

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
