//! Notificações nativas e contador da dock (DESIGN.md § Agentes).
//!
//! - [`center`]: a lógica (uma por aba, `blocked` residente e retirada,
//!   "Abrir", contador), atrás da trait [`DesktopBus`].
//! - [`dbus`]: o transporte com zbus (`org.freedesktop.Notifications` e
//!   `com.canonical.Unity.LauncherEntry`).
//!
//! [`Notifier`] roda o centro numa thread: a UI só manda comandos e recebe
//! as abas a focar (ação "Abrir") por um canal. Criado na primeira
//! notificação, não na abertura do app. [`commands`] decide, sem GPUI, o
//! que mandar depois de cada mudança dos agentes (o `Root` e os testes
//! usam o mesmo caminho).

pub mod center;
pub mod dbus;

use std::sync::mpsc::{Sender, channel};

use exodus_core::agents::{HistoryEvent, Notification, NotifyKind, TabKey};
use exodus_core::config::Notifications;

use crate::workspace::AgentOutput;
use crate::workspace::agents::core_key;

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
    /// Aviso solto, sem aba (versão nova): título e corpo.
    Plain(String, String),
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
        Cmd::Plain(summary, body) => center.plain(summary, body),
    }
    None
}

/// `[notifications]` deixa mostrar? Desligado = nada; "só sem foco" não
/// segura quem precisa de você (agente esperando ou com erro: DESIGN.md
/// § Estados na linha da aba).
#[must_use]
pub fn allowed(cfg: &Notifications, kind: NotifyKind, window_active: bool) -> bool {
    let always = matches!(kind, NotifyKind::Blocked(_) | NotifyKind::Error);
    cfg.enabled && (always || !(cfg.only_unfocused && window_active))
}

/// O que fazer com a saída dos agentes: as linhas do histórico e os
/// comandos ao centro, na ordem (retirar, som, mostrar, contador).
/// `place` dá o "aba · sessão" de cada notificação; `waiting` é o
/// "N precisam de você".
pub fn commands(
    out: AgentOutput,
    waiting: usize,
    cfg: &Notifications,
    window_active: bool,
    place: impl Fn(&TabKey) -> String,
) -> (Vec<HistoryEvent>, Vec<Cmd>) {
    let AgentOutput {
        notifications,
        withdrawn,
        history,
    } = out;
    let mut cmds: Vec<Cmd> = withdrawn
        .iter()
        .map(|k| Cmd::Withdraw(core_key(k)))
        .collect();
    let shown: Vec<_> = notifications
        .into_iter()
        .filter(|n| allowed(cfg, n.kind, window_active))
        .collect();
    if !shown.is_empty() {
        cmds.push(Cmd::Sound(cfg.sound));
    }
    cmds.extend(shown.into_iter().map(|n| {
        let at = place(&n.key);
        Cmd::Show(n, at)
    }));
    cmds.push(Cmd::Count(waiting));
    (history, cmds)
}

#[cfg(test)]
mod tests;
