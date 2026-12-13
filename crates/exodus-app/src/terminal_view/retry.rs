//! Política de reconexão sem UI: recuo entre tentativas, desistência
//! depois de falhas seguidas e a fila de teclas enquanto o control volta.

use std::collections::VecDeque;
use std::time::Duration;

/// Espera entre tentativas, em ms (depois satura na última).
pub const RETRY_MS: [u64; 5] = [100, 250, 500, 1000, 2000];
/// Falhas seguidas do stream antes de desistir (≈ 15 s de tentativas).
pub const MAX_FAILURES: u32 = 10;
/// Um stream que durou isto conta como sucesso (zera as falhas).
pub const STABLE: Duration = Duration::from_secs(5);
/// Teclas guardadas no máximo enquanto o control reconecta.
pub const MAX_PENDING_KEYS: usize = 256;

/// Espera da tentativa `attempt` (0 = primeira).
#[must_use]
pub fn delay(attempt: u32) -> Duration {
    let i = usize::try_from(attempt).unwrap_or(usize::MAX);
    Duration::from_millis(RETRY_MS[i.min(RETRY_MS.len() - 1)])
}

/// O que fazer depois de uma falha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Tentar de novo depois de esperar.
    Wait(Duration),
    /// Falhou demais: parar e mostrar o erro.
    GiveUp,
}

/// Conta as falhas seguidas do data stream.
#[derive(Debug, Default, Clone, Copy)]
pub struct Backoff {
    failures: u32,
}

impl Backoff {
    /// Registra uma falha de um stream que durou `lived`.
    pub fn failed(&mut self, lived: Duration) -> Next {
        if lived >= STABLE {
            self.failures = 0;
        }
        self.failures += 1;
        if self.failures > MAX_FAILURES {
            Next::GiveUp
        } else {
            Next::Wait(delay(self.failures - 1))
        }
    }

    /// Falhas seguidas até agora.
    #[must_use]
    pub const fn failures(&self) -> u32 {
        self.failures
    }

    /// Começa do zero (conexão nova).
    pub fn reset(&mut self) {
        self.failures = 0;
    }
}

/// Fila limitada: guarda até `cap` elementos; o excesso é descartado.
#[derive(Debug)]
pub struct Bounded<T> {
    items: VecDeque<T>,
    cap: usize,
}

impl<T> Bounded<T> {
    /// Fila vazia com capacidade `cap`.
    #[must_use]
    pub const fn new(cap: usize) -> Self {
        Self {
            items: VecDeque::new(),
            cap,
        }
    }

    /// Guarda `item`; `false` se a fila estava cheia (descartado).
    pub fn push(&mut self, item: T) -> bool {
        if self.items.len() >= self.cap {
            return false;
        }
        self.items.push_back(item);
        true
    }

    /// Tira tudo, na ordem de chegada.
    pub fn drain(&mut self) -> impl Iterator<Item = T> + '_ {
        self.items.drain(..)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falhas_seguidas_recuam_e_desistem() {
        let mut b = Backoff::default();
        let quick = Duration::from_millis(10);
        assert_eq!(b.failed(quick), Next::Wait(Duration::from_millis(100)));
        assert_eq!(b.failed(quick), Next::Wait(Duration::from_millis(250)));
        for _ in 2..MAX_FAILURES {
            assert!(matches!(b.failed(quick), Next::Wait(_)));
        }
        assert_eq!(b.failures(), MAX_FAILURES);
        assert_eq!(b.failed(quick), Next::GiveUp);
    }

    #[test]
    fn stream_estavel_zera_as_falhas() {
        let mut b = Backoff::default();
        for _ in 0..4 {
            let _ = b.failed(Duration::ZERO);
        }
        assert_eq!(b.failed(STABLE), Next::Wait(Duration::from_millis(100)));
        assert_eq!(b.failures(), 1);
        b.reset();
        assert_eq!(b.failures(), 0);
    }

    #[test]
    fn fila_guarda_na_ordem_ate_o_limite() {
        let mut q = Bounded::new(3);
        assert!(q.push(1) && q.push(2) && q.push(3));
        assert!(!q.push(4));
        assert_eq!(q.drain().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(q.drain().count(), 0);
        assert!(q.push(5), "esvaziou: cabe de novo");
    }

    #[test]
    fn espera_satura_na_ultima() {
        assert_eq!(delay(0), Duration::from_millis(100));
        assert_eq!(delay(99), Duration::from_millis(2000));
    }
}
