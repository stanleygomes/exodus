//! O transporte de verdade: `org.freedesktop.Notifications` e o evento
//! `com.canonical.Unity.LauncherEntry.Update` no barramento de sessão
//! (zbus, API bloqueante, numa thread própria). Sem barramento = nada.

use std::collections::HashMap;
use std::sync::mpsc::Sender;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use super::Cmd;
use super::center::{BusError, BusNote, DesktopBus};

const DEST: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// ID do app (o `.desktop` instalado).
pub const APP_ID: &str = "dev.exodus.Exodus";
const LAUNCHER_URI: &str = "application://dev.exodus.Exodus.desktop";
const LAUNCHER_PATH: &str = "/dev/exodus/Exodus/launcher";

/// zbus no barramento de sessão.
pub struct ZbusBus {
    conn: Connection,
    /// O servidor lê marcação no corpo (`body-markup`): o texto, que vem
    /// do programa da aba, vai escapado.
    markup: bool,
}

fn err(e: zbus::Error) -> BusError {
    BusError(e.to_string())
}

impl ZbusBus {
    /// Conecta ao barramento de sessão e escuta `ActionInvoked` e
    /// `NotificationClosed` numa thread, mandando-os para `tx`.
    pub fn connect(tx: Sender<Cmd>) -> Result<Self, BusError> {
        let conn = Connection::session().map_err(err)?;
        let listen = conn.clone();
        std::thread::Builder::new()
            .name("exodus-notify-signals".into())
            .spawn(move || listen_signals(&listen, &tx))
            .map_err(|e| BusError(e.to_string()))?;
        let markup = body_markup(&conn);
        Ok(Self { conn, markup })
    }
}

/// O servidor diz ler marcação? Sem resposta, conta que sim (escapar à
/// toa só mostra `&lt;`; não escapar deixa o programa pôr link e imagem).
fn body_markup(conn: &Connection) -> bool {
    conn.call_method(Some(DEST), PATH, Some(DEST), "GetCapabilities", &())
        .and_then(|reply| reply.body().deserialize::<Vec<String>>())
        .map_or(true, |caps| caps.iter().any(|c| c == "body-markup"))
}

fn listen_signals(conn: &Connection, tx: &Sender<Cmd>) {
    let signals = Proxy::new(conn, DEST, PATH, DEST).and_then(|p| p.receive_all_signals());
    let signals = match signals {
        Ok(s) => s,
        Err(e) => {
            tracing::debug!(error = %e, "sem sinais das notificações");
            return;
        }
    };
    for msg in signals {
        let header = msg.header();
        let cmd = match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => msg
                .body()
                .deserialize::<(u32, String)>()
                .ok()
                .map(|(id, action)| Cmd::Invoked(id, action)),
            Some("NotificationClosed") => msg
                .body()
                .deserialize::<(u32, u32)>()
                .ok()
                .map(|(id, _)| Cmd::Closed(id)),
            _ => None,
        };
        if let Some(cmd) = cmd
            && tx.send(cmd).is_err()
        {
            return;
        }
    }
}

impl DesktopBus for ZbusBus {
    fn notify(&mut self, note: &BusNote) -> Result<u32, BusError> {
        let actions: Vec<&str> = note
            .actions
            .iter()
            .flat_map(|(k, l)| [k.as_str(), l.as_str()])
            .collect();
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("desktop-entry", Value::from(APP_ID));
        hints.insert("urgency", Value::from(note.urgency));
        if note.resident {
            hints.insert("resident", Value::from(true));
        }
        if note.silent {
            hints.insert("suppress-sound", Value::from(true));
        }
        let text = if self.markup {
            super::center::escape_markup(&note.body)
        } else {
            note.body.clone()
        };
        let body = (
            "Exodus", // no-i18n: nome do app (D-Bus)
            note.replaces_id,
            APP_ID,
            note.summary.as_str(),
            text.as_str(),
            actions,
            hints,
            note.expire_ms,
        );
        let reply = self
            .conn
            .call_method(Some(DEST), PATH, Some(DEST), "Notify", &body)
            .map_err(err)?;
        reply.body().deserialize::<u32>().map_err(err)
    }

    fn close(&mut self, id: u32) -> Result<(), BusError> {
        self.conn
            .call_method(Some(DEST), PATH, Some(DEST), "CloseNotification", &(id,))
            .map(|_| ())
            .map_err(err)
    }

    fn launcher_count(&mut self, count: usize) -> Result<(), BusError> {
        let mut props: HashMap<&str, Value<'_>> = HashMap::new();
        props.insert(
            "count",
            Value::from(i64::try_from(count).unwrap_or(i64::MAX)),
        );
        props.insert("count-visible", Value::from(count > 0));
        self.conn
            .emit_signal(
                None::<&str>,
                LAUNCHER_PATH,
                "com.canonical.Unity.LauncherEntry",
                "Update", // no-i18n: sinal D-Bus
                &(LAUNCHER_URI, props),
            )
            .map_err(err)
    }
}
