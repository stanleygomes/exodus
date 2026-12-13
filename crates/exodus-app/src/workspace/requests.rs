//! Fila de `session.attach`/`session.view` de um host, sem GPUI nem rede
//! (testável com um dublê): um pedido por sessão de cada vez, e o que
//! chega no meio espera o fim.
//!
//! - O que espera guarda o pedido mais forte: um `Attach` não vira
//!   `FetchView` só porque havia uma view em andamento.
//! - `Attach` que falhou é refeito algumas vezes, com espera (quem chama
//!   espera e confere se a sessão ainda existe).
//! - Cada conexão é uma geração: resposta do control antigo, chegando
//!   depois de reconectar, não mexe nos pedidos da conexão nova.

use std::collections::HashMap;

use exodus_proto::SessionId;

/// Quantas vezes refazer um `Attach` que falhou.
pub const ATTACH_RETRIES: u32 = 3;

/// Tipo do pedido (`Attach` vale mais: também traz a view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `session.view`.
    View,
    /// `session.attach`.
    Attach,
}

/// Um pedido que saiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    generation: u64,
    /// Sessão.
    pub session: SessionId,
    /// Tipo.
    pub kind: Kind,
}

/// O que fazer quando uma resposta chega.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Aplicar a resposta e nada mais.
    Apply,
    /// Aplicar e mandar outro pedido deste tipo para a sessão.
    ApplyThen(Kind),
    /// O `Attach` falhou: tentar de novo (tentativa `n`, de 1) depois de
    /// esperar.
    RetryAttach(u32),
    /// Resposta de uma conexão anterior: ignorar.
    Stale,
}

/// A fila de um host.
#[derive(Debug, Default)]
pub struct Requests {
    generation: u64,
    inflight: HashMap<SessionId, Kind>,
    queued: HashMap<SessionId, Kind>,
    failures: HashMap<SessionId, u32>,
}

impl Requests {
    /// Conexão nova: esquece tudo o que estava em andamento.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.inflight.clear();
        self.queued.clear();
        self.failures.clear();
    }

    /// Pede `kind` para a sessão: `Some` = pode mandar agora; `None` =
    /// ficou esperando o pedido em andamento.
    pub fn start(&mut self, session: &SessionId, kind: Kind) -> Option<Ticket> {
        if self.inflight.contains_key(session) {
            let queued = self.queued.entry(session.clone()).or_insert(kind);
            *queued = (*queued).max(kind);
            return None;
        }
        self.inflight.insert(session.clone(), kind);
        Some(Ticket {
            generation: self.generation,
            session: session.clone(),
            kind,
        })
    }

    /// A resposta do pedido `t` chegou (`ok` = deu certo).
    pub fn finish(&mut self, t: &Ticket, ok: bool) -> Next {
        if t.generation != self.generation {
            return Next::Stale;
        }
        self.inflight.remove(&t.session);
        if t.kind == Kind::Attach {
            if ok {
                self.failures.remove(&t.session);
            } else {
                let n = self.failures.entry(t.session.clone()).or_insert(0);
                *n += 1;
                if *n <= ATTACH_RETRIES {
                    // O novo Attach cobre o que estava esperando.
                    self.queued.remove(&t.session);
                    return Next::RetryAttach(*n);
                }
                self.failures.remove(&t.session);
            }
        }
        match self.queued.remove(&t.session) {
            Some(kind) => Next::ApplyThen(kind),
            None => Next::Apply,
        }
    }

    /// Algum pedido em andamento para a sessão?
    #[must_use]
    pub fn busy(&self, session: &SessionId) -> bool {
        self.inflight.contains_key(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> SessionId {
        SessionId(id.to_owned())
    }

    #[test]
    fn um_por_sessao_e_o_do_meio_vem_depois() {
        let mut r = Requests::default();
        let t = r.start(&s("a"), Kind::View).unwrap();
        assert!(r.start(&s("a"), Kind::View).is_none());
        assert!(r.start(&s("b"), Kind::View).is_some(), "outra sessão anda");
        assert_eq!(r.finish(&t, true), Next::ApplyThen(Kind::View));
        assert!(!r.busy(&s("a")));
    }

    #[test]
    fn attach_nao_e_absorvido_por_view() {
        let mut r = Requests::default();
        let t = r.start(&s("a"), Kind::View).unwrap();
        assert!(r.start(&s("a"), Kind::Attach).is_none());
        assert!(r.start(&s("a"), Kind::View).is_none());
        assert_eq!(r.finish(&t, true), Next::ApplyThen(Kind::Attach));
    }

    #[test]
    fn attach_que_falhou_e_refeito_ate_o_limite() {
        let mut r = Requests::default();
        for n in 1..=ATTACH_RETRIES {
            let t = r.start(&s("a"), Kind::Attach).unwrap();
            assert_eq!(r.finish(&t, false), Next::RetryAttach(n));
        }
        let t = r.start(&s("a"), Kind::Attach).unwrap();
        assert_eq!(r.finish(&t, false), Next::Apply, "desiste");
        // Uma view que falha não é refeita.
        let t = r.start(&s("a"), Kind::View).unwrap();
        assert_eq!(r.finish(&t, false), Next::Apply);
    }

    #[test]
    fn resposta_da_conexao_antiga_nao_limpa_a_nova() {
        let mut r = Requests::default();
        let old = r.start(&s("a"), Kind::Attach).unwrap();
        r.reset();
        let new = r.start(&s("a"), Kind::Attach).unwrap();
        assert_eq!(r.finish(&old, false), Next::Stale);
        assert!(r.busy(&s("a")), "o pedido novo segue em andamento");
        assert!(r.start(&s("a"), Kind::View).is_none());
        assert_eq!(r.finish(&new, true), Next::ApplyThen(Kind::View));
    }
}
