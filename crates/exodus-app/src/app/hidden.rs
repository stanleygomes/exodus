//! Abas escondidas que inundam a thread da UI. Cada vista viva aplica o
//! stream na thread da UI, mesmo escondida; medido com `yes` numa aba
//! escondida, isso tomava ~70% da thread (lotes de até 15 ms, também em
//! release), roubando quadros da aba visível. A cada segundo, enquanto
//! alguma vista escondida recebe saída, a que gastou mais que
//! [`HIDDEN_BUDGET`] é solta: o stream fecha e, ao voltar, reabre com
//! snapshot (como na saída pelo limite de vistas). Escondidas quietas =
//! a checagem para (nada de acordar parado); o primeiro lote de uma
//! vista depois disso ([`Busy`](crate::terminal_view::Busy)) religa.

use std::time::Duration;

use gpui::Context;

use super::Root;
use crate::workspace::TabKey;

/// Intervalo entre as checagens.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Quanto de UI por segundo uma aba escondida pode gastar (15%).
pub const HIDDEN_BUDGET: Duration = Duration::from_millis(150);

/// As abas a soltar: escondidas que passaram do orçamento.
#[must_use]
pub fn over_budget(spent: &[(TabKey, Duration)], active: Option<&TabKey>) -> Vec<TabKey> {
    spent
        .iter()
        .filter(|(k, d)| Some(k) != active && *d > HIDDEN_BUDGET)
        .map(|(k, _)| k.clone())
        .collect()
}

/// Continuar checando? Só se alguma escondida que fica gastou algo.
#[must_use]
pub fn keep_checking(spent: &[(TabKey, Duration)], active: Option<&TabKey>) -> bool {
    spent
        .iter()
        .any(|(k, d)| Some(k) != active && !d.is_zero() && *d <= HIDDEN_BUDGET)
}

impl Root {
    /// Liga a checagem (se ainda não está ligada e há vista escondida).
    pub(super) fn watch_hidden(&mut self, cx: &mut Context<Self>) {
        if self.hidden_watch || self.views.len() < 2 {
            return;
        }
        self.hidden_watch = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK_EVERY).await;
                let more = this.update(cx, |r, cx| r.check_hidden(cx));
                if !matches!(more, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Solta as escondidas que gastaram demais; `false` = parar de checar.
    fn check_hidden(&mut self, cx: &mut Context<Self>) -> bool {
        // Por aba: a soma dos painéis dela (a aba escondida sai inteira).
        let mut spent: Vec<(TabKey, Duration)> = Vec::new();
        let terms: Vec<_> = self
            .views
            .iter()
            .filter_map(|(k, v)| Some((k.tab.clone(), v.terminal()?.clone())))
            .collect();
        for (tab, t) in terms {
            let d = t.update(cx, |t, _| t.take_busy());
            match spent.iter_mut().find(|(k, _)| *k == tab) {
                Some((_, sum)) => *sum += d,
                None => spent.push((tab, d)),
            }
        }
        let drop = over_budget(&spent, self.active.as_ref());
        for key in &drop {
            tracing::info!(window = %key.window, "aba escondida inundando: soltando o stream");
        }
        self.views.retain(|k, _| !drop.contains(&k.tab));
        self.hidden_watch = self.views.len() > 1 && keep_checking(&spent, self.active.as_ref());
        self.hidden_watch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exodus_proto::{SessionId, WindowId};

    fn key(w: &str) -> TabKey {
        TabKey {
            host: "local".into(),
            session: SessionId("s".into()),
            window: WindowId(w.into()),
        }
    }

    #[test]
    fn solta_so_a_escondida_que_passou_do_orcamento() {
        let ms = Duration::from_millis;
        let spent = [
            (key("ativa"), ms(900)),
            (key("calma"), ms(20)),
            (key("inunda"), ms(700)),
        ];
        assert_eq!(
            over_budget(&spent, Some(&key("ativa"))),
            vec![key("inunda")]
        );
    }

    #[test]
    fn para_de_checar_com_as_escondidas_quietas() {
        let ms = Duration::from_millis;
        let ativa = Some(key("ativa"));
        // A visível ocupada não segura a checagem.
        let quietas = [(key("ativa"), ms(900)), (key("calma"), ms(0))];
        assert!(!keep_checking(&quietas, ativa.as_ref()));
        // A que vai ser solta também não.
        let solta = [(key("calma"), ms(0)), (key("inunda"), ms(700))];
        assert!(!keep_checking(&solta, ativa.as_ref()));
        let recebendo = [(key("calma"), ms(3))];
        assert!(keep_checking(&recebendo, ativa.as_ref()));
    }
}
