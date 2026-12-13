//! Extensões do GNOME Shell que desfocam janelas de apps, pela API
//! oficial do Shell no D-Bus (interface `org.gnome.Shell.Extensions` no
//! `org.gnome.Shell`).
//!
//! As extensões são achadas pelo começo do UUID (`liquid-glass@`,
//! `blur-my-shell@`): o resto do UUID é do autor e muda entre forks.
//! Por isso a lista vem de `ListExtensions` (o mesmo dicionário que
//! `GetExtensionInfo` devolve por UUID), e cada `ExtensionStateChanged`
//! atualiza o estado na hora. Estado `1` = ativa.
//!
//! Blur my Shell ativa não basta: ela só desfoca janelas de apps com o
//! desfoque de aplicativos ligado nas configurações dela (chave `blur` do
//! schema `org.gnome.shell.extensions.blur-my-shell.applications`, que
//! vem na pasta `schemas/` da extensão). Liquid Glass idem: só com
//! `enable-application-glass` ligado e o Exodus coberto (todas as janelas
//! ou na lista de permitidos, e fora da de bloqueados), schema
//! `org.gnome.shell.extensions.<uuid>`. Lido com `gsettings` na hora em
//! que ela fica ativa; sem conseguir ler, não conta como suporte.

use std::collections::{BTreeMap, HashMap};

use zbus::blocking::{Connection, Proxy, proxy::SignalIterator};
use zbus::zvariant::OwnedValue;

/// Começos de UUID das extensões que desfocam janelas.
pub const KNOWN: [&str; 2] = ["liquid-glass@", "blur-my-shell@"];
/// `ExtensionState.ACTIVE` (antes `ENABLED`) do GNOME Shell.
pub const ACTIVE: f64 = 1.0;
/// Extensão que só conta com o desfoque de apps ligado.
pub const BLUR_MY_SHELL: &str = "blur-my-shell@";
/// Extensão que só conta com o vidro de janelas ligado.
pub const LIQUID_GLASS: &str = "liquid-glass@";
/// Schema das configurações de apps da Blur my Shell.
pub const BMS_APPS_SCHEMA: &str = "org.gnome.shell.extensions.blur-my-shell.applications";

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
    /// A extensão `uuid` desfoca a janela do Exodus? `None` = não deu
    /// para saber.
    fn blurs_apps(&mut self, uuid: &str) -> Option<bool>;
}

/// Estado das extensões que interessam.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Extensions {
    states: BTreeMap<String, f64>,
    /// Desfoca a janela do Exodus (lido quando fica ativa).
    blurs: BTreeMap<String, bool>,
}

impl Extensions {
    /// Acompanha `uuid` se for uma das conhecidas.
    pub fn set(&mut self, uuid: &str, state: f64) {
        if KNOWN.iter().any(|k| uuid.starts_with(k)) {
            self.states.insert(uuid.to_owned(), state);
        }
    }

    /// A primeira conhecida que está ativa (e desfoca apps).
    #[must_use]
    pub fn active(&self) -> Option<String> {
        self.states
            .iter()
            .find(|(u, s)| is_active(**s) && self.blurs.get(*u).copied().unwrap_or(true))
            .map(|(u, _)| u.clone())
    }

    /// Lê, pelo `bus`, se a Blur my Shell que ficou ativa desfoca apps.
    fn check<B: ExtensionsBus>(&mut self, bus: &mut B, uuid: &str) {
        let active = self.states.get(uuid).is_some_and(|s| is_active(*s));
        if active && KNOWN.iter().any(|k| uuid.starts_with(k)) {
            let blurs = bus.blurs_apps(uuid) == Some(true);
            self.blurs.insert(uuid.to_owned(), blurs);
        }
    }
}

fn is_active(state: f64) -> bool {
    (state - ACTIVE).abs() < f64::EPSILON
}

/// Lê a lista e segue os sinais, mandando a extensão ativa (ou nenhuma)
/// no começo e a cada mudança. Para quando `send` devolve `false`.
pub fn follow<B: ExtensionsBus>(mut bus: B, mut send: impl FnMut(Option<String>) -> bool) {
    let mut ext = Extensions::default();
    match bus.list() {
        Ok(list) => {
            for (uuid, state) in &list {
                ext.set(uuid, *state);
                ext.check(&mut bus, uuid);
            }
        }
        Err(e) => tracing::debug!(error = %e, "extensões do GNOME ilegíveis"),
    }
    let mut last = ext.active();
    if !send(last.clone()) {
        return;
    }
    while let Some((uuid, state)) = bus.next_change() {
        ext.set(&uuid, state);
        ext.check(&mut bus, &uuid);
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

    fn blurs_apps(&mut self, uuid: &str) -> Option<bool> {
        let reply = self.proxy.call_method("GetExtensionInfo", &(uuid,)).ok()?;
        let info: HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
        let path = info.get("path").and_then(|v| <&str>::try_from(&**v).ok())?;
        if uuid.starts_with(LIQUID_GLASS) {
            let schema = format!("org.gnome.shell.extensions.{uuid}");
            let get = |key: &str| gsettings_get(path, &schema, key);
            return liquid_glass_covers(
                &get("enable-application-glass")?,
                &get("application-glass-all-windows")?,
                &get("application-window-whitelist")?,
                &get("application-window-blacklist")?,
            );
        }
        match gsettings_get(path, BMS_APPS_SCHEMA, "blur")?.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

/// Liquid Glass cobre a janela do Exodus? Valores como o `gsettings`
/// imprime (`true`, `['exodus']`, `@as []`).
fn liquid_glass_covers(enabled: &str, all: &str, allow: &str, deny: &str) -> Option<bool> {
    let flag = |v: &str| match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    };
    let names = |v: &str| v.to_ascii_lowercase().contains("exodus");
    if !flag(enabled)? || names(deny) {
        return Some(false);
    }
    Some(flag(all)? || names(allow))
}

/// `gsettings get` de uma chave, com os schemas da pasta da extensão (só
/// leitura). `None` = não deu para ler.
fn gsettings_get(extension_dir: &str, schema: &str, key: &str) -> Option<String> {
    let out = std::process::Command::new("gsettings")
        .arg("--schemadir")
        .arg(std::path::Path::new(extension_dir).join("schemas"))
        .args(["get", schema, key])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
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
        /// Respostas de `blurs_apps`, na ordem (vazio = não deu para ler).
        app_blur: VecDeque<Option<bool>>,
    }

    impl ExtensionsBus for FakeShell {
        fn list(&mut self) -> Result<Vec<(String, f64)>, String> {
            self.list.clone()
        }

        fn next_change(&mut self) -> Option<(String, f64)> {
            self.signals.pop_front().map(|(u, i)| (u, state_of(&i)))
        }

        fn blurs_apps(&mut self, uuid: &str) -> Option<bool> {
            assert!(
                KNOWN.iter().any(|k| uuid.starts_with(k)),
                "só as conhecidas"
            );
            self.app_blur.pop_front().flatten()
        }
    }

    fn shell(list: Vec<(String, f64)>) -> FakeShell {
        FakeShell {
            list: Ok(list),
            signals: VecDeque::new(),
            app_blur: VecDeque::new(),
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
            app_blur: VecDeque::from([Some(true)]),
        };
        assert_eq!(run(active), [true], "ativa → translúcido");
        let inactive = FakeShell {
            list: Ok(vec![(LG.into(), 2.0)]),
            signals: VecDeque::new(),
            app_blur: VecDeque::new(),
        };
        assert_eq!(run(inactive), [false], "inativa → sólido");
        let absent = FakeShell {
            list: Ok(vec![("outra@x".into(), 1.0)]),
            signals: VecDeque::new(),
            app_blur: VecDeque::new(),
        };
        assert_eq!(run(absent), [false], "ausente → sólido");
        let no_shell = FakeShell {
            list: Err("sem dono no barramento".into()),
            signals: VecDeque::new(),
            app_blur: VecDeque::new(),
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
            app_blur: VecDeque::from([Some(true)]),
        };
        assert_eq!(run(shell), [false, true, false], "só manda quando muda");
    }

    const BMS: &str = "blur-my-shell@aunetx";

    #[test]
    fn blur_my_shell_so_conta_com_o_desfoque_de_apps_ligado() {
        let mut on = shell(vec![(BMS.into(), 1.0)]);
        on.app_blur = VecDeque::from([Some(true)]);
        assert_eq!(run(on), [true], "desfoque de apps ligado");
        let mut off = shell(vec![(BMS.into(), 1.0)]);
        off.app_blur = VecDeque::from([Some(false)]);
        assert_eq!(run(off), [false], "só painel/dock: sólido");
        let unknown = shell(vec![(BMS.into(), 1.0)]);
        assert_eq!(run(unknown), [false], "sem saber: não conta");
        let mut both = shell(vec![(BMS.into(), 1.0), (LG.into(), 1.0)]);
        both.app_blur = VecDeque::from([Some(false), Some(true)]);
        assert_eq!(run(both), [true], "Liquid Glass ainda conta");
    }

    #[test]
    fn liquid_glass_so_conta_com_o_vidro_de_janelas_cobrindo_o_exodus() {
        let mut off = shell(vec![(LG.into(), 1.0)]);
        off.app_blur = VecDeque::from([Some(false)]);
        assert_eq!(run(off), [false], "vidro de janelas desligado: sólido");
        let unknown = shell(vec![(LG.into(), 1.0)]);
        assert_eq!(run(unknown), [false], "sem saber: não conta");
        let none = "@as []";
        assert_eq!(
            liquid_glass_covers("false", "true", none, none),
            Some(false)
        );
        assert_eq!(liquid_glass_covers("true", "true", none, none), Some(true));
        assert_eq!(
            liquid_glass_covers("true", "true", none, "['dev.exodus.Exodus']"),
            Some(false),
            "bloqueado"
        );
        assert_eq!(
            liquid_glass_covers("true", "false", none, none),
            Some(false)
        );
        assert_eq!(
            liquid_glass_covers("true", "false", "['exodus']", none),
            Some(true),
            "na lista de permitidos"
        );
        assert_eq!(liquid_glass_covers("x", "true", none, none), None);
    }
}
