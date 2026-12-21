//! A lógica das notificações, sem D-Bus: uma notificação por aba (a nova
//! substitui a velha), `blocked` residente e retirada quando sai de
//! `blocked`, ação t!("notify.open") que devolve a aba, contador da dock só quando
//! muda. O transporte fica atrás de [`DesktopBus`] (zbus no app, dublê
//! nos testes).

use std::collections::HashMap;

use exodus_core::agents::{BlockKind, Notification, NotifyKind, TabKey};

/// Chave da ação t!("notify.open") (o clique no corpo manda `default`).
pub const OPEN_ACTION: &str = "open";
/// Chave da ação do clique no corpo da notificação.
pub const DEFAULT_ACTION: &str = "default";

/// Falha do transporte.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct BusError(pub String);

/// Uma notificação pronta para o `org.freedesktop.Notifications.Notify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusNote {
    /// ID a substituir (0 = nova).
    pub replaces_id: u32,
    /// Título.
    pub summary: String,
    /// Corpo (texto puro).
    pub body: String,
    /// Ações `(chave, rótulo)`.
    pub actions: Vec<(String, String)>,
    /// Fica na bandeja depois de clicada (`resident`) e não expira.
    pub resident: bool,
    /// 0 baixa, 1 normal, 2 crítica.
    pub urgency: u8,
    /// Expiração em ms (-1 = padrão do servidor, 0 = nunca).
    pub expire_ms: i32,
    /// Sem som (`[notifications] sound = false`: dica `suppress-sound`).
    pub silent: bool,
}

/// O transporte das notificações e do contador da dock.
pub trait DesktopBus {
    /// `Notify`; devolve o ID dado pelo servidor.
    fn notify(&mut self, note: &BusNote) -> Result<u32, BusError>;
    /// `CloseNotification`.
    fn close(&mut self, id: u32) -> Result<(), BusError>;
    /// `com.canonical.Unity.LauncherEntry.Update` com `count`.
    fn launcher_count(&mut self, count: usize) -> Result<(), BusError>;
}

/// Estado das notificações mostradas.
#[derive(Debug)]
pub struct NotifyCenter<B: DesktopBus> {
    bus: B,
    by_tab: HashMap<TabKey, (u32, NotifyKind)>,
    by_id: HashMap<u32, TabKey>,
    count: Option<usize>,
    silent: bool,
}

/// Texto do motivo de `blocked`.
#[must_use]
pub fn block_reason(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Question => t!("agent.block.question"),
        BlockKind::Permission => t!("agent.block.permission"),
        BlockKind::Auth => t!("agent.block.auth"),
        BlockKind::Other => t!("agent.block.other"),
    }
}

/// O corpo como texto puro para um servidor que lê marcação: o programa
/// da aba (OSC 9/777) e a API escolhem o texto, e `<a href>` ou `<img>`
/// dele não viram link nem imagem na notificação.
#[must_use]
pub fn escape_markup(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    for c in body.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// Título e corpo da notificação; `place` diz onde (aba · sessão).
#[must_use]
pub fn note_text(n: &Notification, place: &str) -> (String, String) {
    let what = match n.kind {
        NotifyKind::Blocked(k) => t!("notify.blocked", reason = block_reason(k)),
        NotifyKind::Done => t!("notify.done").to_owned(),
        NotifyKind::Error => t!("notify.error").to_owned(),
        NotifyKind::Bell => t!("notify.bell").to_owned(),
        NotifyKind::Desktop => String::new(),
    };
    let summary = match (n.title.is_empty(), place.is_empty()) {
        (false, false) => format!("{} · {place}", n.title),
        (false, true) => n.title.clone(),
        (true, _) => place.to_owned(),
    };
    let body = [what.as_str(), n.body.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(": ");
    (summary, body)
}

/// A notificação de `n`; `blocked` é residente, crítica e não expira.
fn bus_note(n: &Notification, place: &str, replaces_id: u32, silent: bool) -> BusNote {
    let (summary, body) = note_text(n, place);
    let blocked = matches!(n.kind, NotifyKind::Blocked(_));
    BusNote {
        replaces_id,
        summary,
        body,
        actions: vec![
            (DEFAULT_ACTION.to_owned(), t!("notify.open").to_owned()),
            (OPEN_ACTION.to_owned(), t!("notify.open").to_owned()),
        ],
        resident: blocked,
        // Normal mesmo em `blocked`: crítica furaria o "do not disturb" do GNOME,
        // e o dono quer que ele seja respeitado (residente já basta).
        urgency: 1,
        expire_ms: if blocked { 0 } else { -1 },
        silent,
    }
}

impl<B: DesktopBus> NotifyCenter<B> {
    /// Centro sem nada mostrado.
    pub fn new(bus: B) -> Self {
        Self {
            bus,
            by_tab: HashMap::new(),
            by_id: HashMap::new(),
            count: None,
            silent: false,
        }
    }

    /// Liga ou desliga o som das próximas notificações.
    pub fn set_silent(&mut self, silent: bool) {
        self.silent = silent;
    }

    /// O transporte (para os testes olharem o dublê).
    pub fn bus(&self) -> &B {
        &self.bus
    }

    /// Mostra (ou troca a da mesma aba).
    pub fn show(&mut self, n: &Notification, place: &str) {
        let current = self.by_tab.get(&n.key).copied();
        // Bell/OSC 9 não toma o lugar da notificação de quem espera.
        let side = matches!(n.kind, NotifyKind::Bell | NotifyKind::Desktop);
        let keep_blocked = side && matches!(current, Some((_, NotifyKind::Blocked(_))));
        let replaces_id = current.filter(|_| !keep_blocked).map_or(0, |(id, _)| id);
        let note = bus_note(n, place, replaces_id, self.silent);
        match self.bus.notify(&note) {
            // A do lado não toma o lugar da de `blocked`, mas o t!("notify.open")
            // dela também leva à aba.
            Ok(id) if keep_blocked => {
                self.by_id.insert(id, n.key.clone());
            }
            Ok(id) => {
                self.forget_tab(&n.key);
                self.by_tab.insert(n.key.clone(), (id, n.kind));
                self.by_id.insert(id, n.key.clone());
            }
            Err(e) => tracing::debug!(error = %e, "notificação não saiu"),
        }
    }

    /// Aviso solto, sem aba nem ação (some sozinho).
    pub fn plain(&mut self, summary: String, body: String) {
        let note = BusNote {
            replaces_id: 0,
            summary,
            body,
            actions: Vec::new(),
            resident: false,
            urgency: 1,
            expire_ms: -1,
            silent: self.silent,
        };
        if let Err(e) = self.bus.notify(&note) {
            tracing::debug!(error = %e, "aviso não saiu");
        }
    }

    /// A aba saiu de `blocked` (ou fechou): retira a notificação de
    /// `blocked` dela, se houver. As outras ficam (o servidor expira).
    pub fn withdraw(&mut self, key: &TabKey) {
        let Some((id, NotifyKind::Blocked(_))) = self.by_tab.get(key).copied() else {
            return;
        };
        if let Err(e) = self.bus.close(id) {
            tracing::debug!(error = %e, "CloseNotification falhou");
        }
        self.forget_tab(key);
    }

    /// `ActionInvoked`: a aba a focar, se a ação é t!("notify.open").
    pub fn invoked(&mut self, id: u32, action: &str) -> Option<TabKey> {
        if action != OPEN_ACTION && action != DEFAULT_ACTION {
            return None;
        }
        self.by_id.get(&id).cloned()
    }

    /// `NotificationClosed`: esquece o ID.
    pub fn closed(&mut self, id: u32) {
        let Some(key) = self.by_id.remove(&id) else {
            return;
        };
        // Fechou a do lado (bell): a de `blocked` da aba continua.
        if self.by_tab.get(&key).is_some_and(|(shown, _)| *shown == id) {
            self.by_tab.remove(&key);
        }
    }

    /// Contador da dock (abas em `blocked`); só manda se mudou.
    pub fn set_count(&mut self, count: usize) {
        if self.count == Some(count) {
            return;
        }
        match self.bus.launcher_count(count) {
            Ok(()) => self.count = Some(count),
            Err(e) => tracing::debug!(error = %e, "contador da dock falhou"),
        }
    }

    fn forget_tab(&mut self, key: &TabKey) {
        if let Some((id, _)) = self.by_tab.remove(key) {
            self.by_id.remove(&id);
        }
    }
}
