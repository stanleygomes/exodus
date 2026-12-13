//! Extensões do GNOME Shell que desfocam janelas de apps, pela API
//! oficial do Shell no D-Bus (interface `org.gnome.Shell.Extensions` no
//! `org.gnome.Shell`).
//!
//! As extensões são achadas pelo começo do UUID (`liquid-glass@`,
//! `blur-my-shell@`): o resto do UUID é do autor e muda entre forks.
//! Por isso a lista vem de `ListExtensions` (o mesmo dicionário que
//! `GetExtensionInfo` devolve por UUID), e cada `ExtensionStateChanged`
//! atualiza o estado na hora. Estado `1` = ativa.

use std::collections::{BTreeMap, HashMap};

use zbus::blocking::{Connection, Proxy, proxy::SignalIterator};
use zbus::zvariant::OwnedValue;

/// Começos de UUID das extensões que desfocam janelas.
pub const KNOWN: [&str; 2] = ["liquid-glass@", "blur-my-shell@"];
/// `ExtensionState.ACTIVE` (antes `ENABLED`) do GNOME Shell.
pub const ACTIVE: f64 = 1.0;

/// O próprio Shell (o nome `org.gnome.Shell.Extensions` é o app
/// Extensões, ativável: chamar lá abriria o app).
const DEST: &str = "org.gnome.Shell";
const PATH: &str = "/org/gnome/Shell";
const IFACE: &str = "org.gnome.Shell.Extensions";

/// O transporte (zbus de verdade ou um dublê nos testes).
pub trait ExtensionsBus {
    /// `(uuid, state)` de cada extensão instalada.
    fn list(&mut self) -> Result<Vec<(String, f64)>, String>;
    /// Espera o próximo `ExtensionStateChanged`; `None` = acabou.
    fn next_change(&mut self) -> Option<(String, f64)>;
}

/// Estado das extensões que interessam.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Extensions {
    states: BTreeMap<String, f64>,
}

impl Extensions {
    /// Acompanha `uuid` se for uma das conhecidas.
    pub fn set(&mut self, uuid: &str, state: f64) {
        if KNOWN.iter().any(|k| uuid.starts_with(k)) {
            self.states.insert(uuid.to_owned(), state);
        }
    }

    /// A primeira conhecida que está ativa.
    #[must_use]
    pub fn active(&self) -> Option<String> {
        self.states
            .iter()
            .find(|(_, s)| (**s - ACTIVE).abs() < f64::EPSILON)
            .map(|(u, _)| u.clone())
    }
}

/// Lê a lista e segue os sinais, mandando a extensão ativa (ou nenhuma)
/// no começo e a cada mudança. Para quando `send` devolve `false`.
pub fn follow<B: ExtensionsBus>(mut bus: B, mut send: impl FnMut(Option<String>) -> bool) {
    let mut ext = Extensions::default();
    match bus.list() {
        Ok(list) => list.iter().for_each(|(u, s)| ext.set(u, *s)),
        Err(e) => tracing::debug!(error = %e, "extensões do GNOME ilegíveis"),
    }
    let mut last = ext.active();
    if !send(last.clone()) {
        return;
    }
    while let Some((uuid, state)) = bus.next_change() {
        ext.set(&uuid, state);
        let now = ext.active();
        if now != last {
            last = now;
            if !send(last.clone()) {
                return;
            }
        }
    }
}

/// zbus no barramento de sessão.
pub struct ZbusExtensions {
    proxy: Proxy<'static>,
    signals: Option<SignalIterator<'static>>,
}

fn state_of(info: &HashMap<String, OwnedValue>) -> f64 {
    info.get("state")
        .and_then(|v| f64::try_from(&**v).ok())
        .unwrap_or(0.0)
}

impl ZbusExtensions {
    /// Conecta e assina `ExtensionStateChanged` antes de listar (nenhuma
    /// mudança se perde no meio).
    pub fn connect() -> Result<Self, zbus::Error> {
        let conn = Connection::session()?;
        let proxy = Proxy::new(&conn, DEST, PATH, IFACE)?;
        let signals = proxy.receive_signal("ExtensionStateChanged").ok();
        Ok(Self { proxy, signals })
    }
}

impl ExtensionsBus for ZbusExtensions {
    fn list(&mut self) -> Result<Vec<(String, f64)>, String> {
        let reply = self
            .proxy
            .call_method("ListExtensions", &())
            .map_err(|e| e.to_string())?;
        let all: HashMap<String, HashMap<String, OwnedValue>> =
            reply.body().deserialize().map_err(|e| e.to_string())?;
        Ok(all.iter().map(|(u, i)| (u.clone(), state_of(i))).collect())
    }

    fn next_change(&mut self) -> Option<(String, f64)> {
        let msg = self.signals.as_mut()?.next()?;
        let (uuid, info): (String, HashMap<String, OwnedValue>) = msg.body().deserialize().ok()?;
        Some((uuid, state_of(&info)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use exodus_core::config::GlassMode;

    use zbus::zvariant::Value;

    use super::*;
    use crate::glass::{Support, translucent};

    /// O dicionário de uma extensão como o Shell manda.
    fn info(state: f64) -> HashMap<String, OwnedValue> {
        let v = OwnedValue::try_from(Value::from(state)).unwrap();
        HashMap::from([("state".to_owned(), v)])
    }

    /// Dublê do Shell: uma lista e uma fila de sinais.
    struct FakeShell {
        list: Result<Vec<(String, f64)>, String>,
        signals: VecDeque<(String, HashMap<String, OwnedValue>)>,
    }

    impl ExtensionsBus for FakeShell {
        fn list(&mut self) -> Result<Vec<(String, f64)>, String> {
            self.list.clone()
        }

        fn next_change(&mut self) -> Option<(String, f64)> {
            self.signals.pop_front().map(|(u, i)| (u, state_of(&i)))
        }
    }

    fn run(shell: FakeShell) -> Vec<bool> {
        let mut seen = Vec::new();
        follow(shell, |ext| {
            let support = Support {
                protocol: None,
                extension: ext,
            };
            seen.push(translucent(GlassMode::Auto, &support));
            true
        });
        seen
    }

    const LG: &str = "liquid-glass@exemplo.org";

    #[test]
    fn extensao_ativa_inativa_e_ausente() {
        let active = FakeShell {
            list: Ok(vec![(LG.into(), 1.0), ("outra@x".into(), 1.0)]),
            signals: VecDeque::new(),
        };
        assert_eq!(run(active), [true], "ativa → translúcido");
        let inactive = FakeShell {
            list: Ok(vec![(LG.into(), 2.0)]),
            signals: VecDeque::new(),
        };
        assert_eq!(run(inactive), [false], "inativa → sólido");
        let absent = FakeShell {
            list: Ok(vec![("outra@x".into(), 1.0)]),
            signals: VecDeque::new(),
        };
        assert_eq!(run(absent), [false], "ausente → sólido");
        let no_shell = FakeShell {
            list: Err("sem dono no barramento".into()),
            signals: VecDeque::new(),
        };
        assert_eq!(run(no_shell), [false], "sem GNOME Shell → sólido");
    }

    #[test]
    fn sinal_liga_e_desliga_na_hora() {
        let shell = FakeShell {
            list: Ok(vec![("blur-my-shell@aunetx".into(), 2.0)]),
            signals: VecDeque::from([
                ("blur-my-shell@aunetx".into(), info(1.0)),
                ("qualquer@x".into(), info(2.0)),
                ("blur-my-shell@aunetx".into(), info(2.0)),
            ]),
        };
        assert_eq!(run(shell), [false, true, false], "só manda quando muda");
    }
}
