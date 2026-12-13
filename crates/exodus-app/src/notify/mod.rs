//! Notificações nativas e contador da dock (DESIGN.md § Agentes).
//!
//! - [`center`]: a lógica (uma por aba, `blocked` residente e retirada,
//!   "Abrir", contador), atrás da trait [`DesktopBus`].
//! - [`dbus`]: o transporte com zbus (`org.freedesktop.Notifications` e
//!   `com.canonical.Unity.LauncherEntry`).
//!
//! [`Notifier`] roda o centro numa thread: a UI só manda comandos e recebe
//! as abas a focar (ação "Abrir") por um canal. Criado na primeira
//! notificação, não na abertura do app.

pub mod center;
pub mod dbus;

use std::sync::mpsc::{Sender, channel};

use exodus_core::agents::{Notification, TabKey};

pub use center::{BusError, BusNote, DesktopBus, NotifyCenter};

/// Comando para a thread das notificações.
#[derive(Debug)]
pub enum Cmd {
    /// Mostrar; o texto diz onde (aba · sessão).
    Show(Notification, String),
    /// A aba saiu de `blocked`: retirar a notificação dela.
    Withdraw(TabKey),
    /// Abas em `blocked` (contador da dock).
    Count(usize),
    /// `ActionInvoked` (ID, ação).
    Invoked(u32, String),
    /// `NotificationClosed` (ID).
    Closed(u32),
    /// Som ligado (`true`) ou não nas próximas.
    Sound(bool),
}

/// Ponta da UI: manda comandos e não espera nada.
#[derive(Debug, Clone)]
pub struct Notifier {
    tx: Sender<Cmd>,
}

impl Notifier {
    /// Sobe a thread com o transporte que `make` cria lá dentro (o
    /// `Sender` serve para o transporte devolver sinais). Devolve também o
    /// canal das abas a focar. Transporte que falhou = comandos ignorados.
    pub fn spawn<B, F>(make: F) -> (Self, async_channel::Receiver<TabKey>)
    where
        B: DesktopBus,
        F: FnOnce(Sender<Cmd>) -> Result<B, BusError> + Send + 'static,
    {
        let (tx, rx) = channel::<Cmd>();
        let (open_tx, open_rx) = async_channel::unbounded();
        let back = tx.clone();
        let spawned = std::thread::Builder::new()
            .name("exodus-notify".into())
            .spawn(move || {
                let bus = match make(back) {
                    Ok(bus) => bus,
                    Err(e) => {
                        tracing::info!(error = %e, "sem notificações nativas");
                        return;
                    }
                };
                let mut center = NotifyCenter::new(bus);
                for cmd in rx {
                    if let Some(key) = apply(&mut center, cmd)
                        && open_tx.send_blocking(key).is_err()
                    {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "thread das notificações não subiu");
        }
        (Self { tx }, open_rx)
    }

    /// Notificações pelo barramento de sessão (zbus).
    #[must_use]
    pub fn dbus() -> (Self, async_channel::Receiver<TabKey>) {
        Self::spawn(dbus::ZbusBus::connect)
    }

    /// Manda um comando (thread morta = ignora).
    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

/// Aplica um comando no centro; devolve a aba a focar, se houver.
pub fn apply<B: DesktopBus>(center: &mut NotifyCenter<B>, cmd: Cmd) -> Option<TabKey> {
    match cmd {
        Cmd::Show(n, place) => center.show(&n, &place),
        Cmd::Withdraw(key) => center.withdraw(&key),
        Cmd::Count(n) => center.set_count(n),
        Cmd::Invoked(id, action) => return center.invoked(id, &action),
        Cmd::Closed(id) => center.closed(id),
        Cmd::Sound(on) => center.set_silent(!on),
    }
    None
}

#[cfg(test)]
mod tests;
