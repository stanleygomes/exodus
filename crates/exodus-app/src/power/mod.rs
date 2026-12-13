//! Impedir suspensão (PLAN §7.2).
//!
//! - Suspensão e ociosidade: portal `org.freedesktop.portal.Inhibit`
//!   (aparece nas configurações de energia do GNOME com o motivo).
//! - Tampa: trava `handle-lid-switch` do logind, opção separada e
//!   desligada por padrão.
//!
//! [`wanted`] decide (Nunca / Enquanto um agente trabalha / Sempre);
//! [`Guard`] pede e solta cada trava atrás da trait [`InhibitBus`] (o
//! zbus em [`portal`], um dublê nos testes); [`Power`] roda o guarda numa
//! thread, criada só quando a primeira trava é pedida. Fechar o app solta
//! tudo: o guarda solta ao sair e o barramento solta as travas de uma
//! conexão que fechou.

pub mod portal;

use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use exodus_core::config::{InhibitSuspend, Power as PowerConfig};

/// Uma trava.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lock {
    /// Suspensão + ociosidade (portal).
    Suspend,
    /// Fechar a tampa (logind).
    Lid,
}

/// Erro do barramento (sem portal, sem logind, recusado).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InhibitError(pub String);

/// O transporte das travas.
pub trait InhibitBus {
    /// Pede a trava (o transporte guarda o que precisar para soltar).
    fn acquire(&mut self, lock: Lock, reason: &str) -> Result<(), InhibitError>;
    /// Solta a trava pedida antes.
    fn release(&mut self, lock: Lock) -> Result<(), InhibitError>;
}

/// As travas que deveriam estar pedidas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Want {
    /// Suspensão + ociosidade.
    pub suspend: bool,
    /// Tampa.
    pub lid: bool,
}

/// O que a opção pede agora. A tampa só junto com a suspensão: ignorar a
/// tampa sem impedir a suspensão não segura nada.
#[must_use]
pub const fn wanted(cfg: &PowerConfig, agent_working: bool) -> Want {
    let suspend = match cfg.inhibit_suspend {
        InhibitSuspend::Never => false,
        InhibitSuspend::AgentWorking => agent_working,
        InhibitSuspend::Always => true,
    };
    Want {
        suspend,
        lid: suspend && cfg.inhibit_lid,
    }
}

/// O motivo mostrado pelo sistema.
#[must_use]
pub const fn reason(cfg: &PowerConfig) -> &'static str {
    match cfg.inhibit_suspend {
        InhibitSuspend::AgentWorking => "Exodus: agente trabalhando",
        _ => "Exodus aberto",
    }
}

/// Pede e solta as travas conforme o [`Want`].
pub struct Guard<B: InhibitBus> {
    bus: B,
    held: Want,
    /// Motivo das travas pedidas (o portal não troca: pede de novo).
    reason: String,
}

impl<B: InhibitBus> Guard<B> {
    /// Sem nenhuma trava.
    pub const fn new(bus: B) -> Self {
        Self {
            bus,
            held: Want {
                suspend: false,
                lid: false,
            },
            reason: String::new(),
        }
    }

    /// As travas pedidas agora.
    pub const fn held(&self) -> Want {
        self.held
    }

    /// Leva as travas ao estado `want`. Pedido recusado = continua sem.
    /// Motivo novo com trava pedida (trocou o modo): solta e pede de novo,
    /// para o sistema mostrar o motivo certo.
    pub fn set(&mut self, want: Want, reason: &str) {
        let held = self.held != Want::default();
        if held && want != Want::default() && reason != self.reason {
            self.apply(Want::default(), "");
        }
        reason.clone_into(&mut self.reason);
        self.apply(want, reason);
    }

    fn apply(&mut self, want: Want, reason: &str) {
        self.held.suspend = self.step(Lock::Suspend, self.held.suspend, want.suspend, reason);
        self.held.lid = self.step(Lock::Lid, self.held.lid, want.lid, reason);
    }

    fn step(&mut self, lock: Lock, held: bool, want: bool, reason: &str) -> bool {
        match (held, want) {
            (false, true) => self.acquire(lock, reason),
            (true, false) => {
                self.release(lock);
                false
            }
            _ => held,
        }
    }

    /// `true` = pedida.
    fn acquire(&mut self, lock: Lock, reason: &str) -> bool {
        let result = self.bus.acquire(lock, reason);
        let error = result.as_ref().err().map(ToString::to_string);
        tracing::info!(?lock, reason, ?error, "trava de energia pedida");
        result.is_ok()
    }

    fn release(&mut self, lock: Lock) {
        let error = self.bus.release(lock).err().map(|e| e.to_string());
        tracing::info!(?lock, ?error, "trava de energia solta");
    }

    /// O transporte (testes).
    pub const fn bus(&self) -> &B {
        &self.bus
    }
}

impl<B: InhibitBus> Drop for Guard<B> {
    fn drop(&mut self) {
        self.set(Want::default(), "");
    }
}

/// Canal da thread das travas: estado desejado + motivo.
pub type WantSender = Sender<(Want, &'static str)>;

/// Ponta da UI: manda o estado desejado para a thread das travas.
#[derive(Default)]
pub struct Power {
    thread: Option<(WantSender, Option<JoinHandle<()>>)>,
    last: (Want, &'static str),
}

impl Power {
    /// Atualiza (só fala com a thread se mudou; nada pedido = nem sobe).
    pub fn update(&mut self, cfg: &PowerConfig, agent_working: bool) {
        let Some(next) = self.changed(cfg, agent_working) else {
            return;
        };
        let (tx, _) = self
            .thread
            .get_or_insert_with(|| spawn(portal::ZbusInhibit::connect));
        // Thread morta (sem barramento) = sem trava, nada a fazer.
        let _ = tx.send(next);
    }

    /// O que mandar à thread, se mudou: as travas ou, com trava pedida, o
    /// motivo (trocar o modo pede de novo com o motivo novo).
    fn changed(&mut self, cfg: &PowerConfig, agent_working: bool) -> Option<(Want, &'static str)> {
        let next = (wanted(cfg, agent_working), reason(cfg));
        let nothing_held = next.0 == self.last.0 && next.0 == Want::default();
        if next == self.last || nothing_held {
            return None;
        }
        self.last = next;
        Some(next)
    }

    /// App fechando: solta as travas e espera a thread terminar.
    pub fn shutdown(&mut self) {
        if let Some((tx, handle)) = self.thread.take() {
            drop(tx);
            if let Some(handle) = handle {
                let _ = handle.join();
            }
        }
        self.last = (Want::default(), "");
    }
}

/// Sobe a thread do guarda com o transporte que `make` cria lá dentro.
/// Fechar o `Sender` (app fechando) solta tudo e encerra a thread.
pub fn spawn<B, F>(make: F) -> (WantSender, Option<JoinHandle<()>>)
where
    B: InhibitBus,
    F: FnOnce() -> Result<B, InhibitError> + Send + 'static,
{
    let (tx, rx) = channel::<(Want, &'static str)>();
    let spawned = std::thread::Builder::new()
        .name("exodus-power".into())
        .spawn(move || {
            let mut guard = match make() {
                Ok(bus) => Guard::new(bus),
                Err(e) => {
                    tracing::info!(error = %e, "sem trava de energia");
                    return;
                }
            };
            for (want, reason) in rx {
                guard.set(want, reason);
            }
        });
    let handle = spawned
        .map_err(|e| tracing::warn!(error = %e, "thread de energia não subiu"))
        .ok();
    (tx, handle)
}

#[cfg(test)]
mod tests;
