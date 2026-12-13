//! O transporte de verdade (zbus, API bloqueante, na thread de energia):
//!
//! - suspensão: `org.freedesktop.portal.Inhibit.Inhibit` com as flags
//!   suspensão (4) + ociosidade (8); soltar = `Request.Close` no handle;
//! - tampa: `org.freedesktop.login1.Manager.Inhibit("handle-lid-switch",
//!   ..., "block")`; soltar = fechar o descritor devolvido.
//!
//! Só o app de verdade usa este arquivo; os testes usam um dublê.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, Value};

use super::{InhibitBus, InhibitError, Lock};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// Suspensão (4) + ociosidade (8).
const SUSPEND_AND_IDLE: u32 = 4 | 8;
const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";

fn err(e: impl std::fmt::Display) -> InhibitError {
    InhibitError(e.to_string())
}

/// zbus no barramento de sessão (portal) e no do sistema (logind, só se
/// a tampa for pedida).
pub struct ZbusInhibit {
    session: Connection,
    system: Option<Connection>,
    suspend: Option<OwnedObjectPath>,
    lid: Option<OwnedFd>,
}

impl ZbusInhibit {
    /// Conecta ao barramento de sessão.
    pub fn connect() -> Result<Self, InhibitError> {
        Ok(Self {
            session: Connection::session().map_err(err)?,
            system: None,
            suspend: None,
            lid: None,
        })
    }

    fn inhibit_suspend(&self, reason: &str) -> Result<OwnedObjectPath, InhibitError> {
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("reason", Value::from(reason));
        options.insert("handle_token", Value::from("exodus_power"));
        let reply = self
            .session
            .call_method(
                Some(PORTAL),
                PORTAL_PATH,
                Some(INHIBIT),
                "Inhibit", // no-i18n: método D-Bus
                &("", SUSPEND_AND_IDLE, options),
            )
            .map_err(err)?;
        reply.body().deserialize::<OwnedObjectPath>().map_err(err)
    }

    fn inhibit_lid(&mut self, reason: &str) -> Result<OwnedFd, InhibitError> {
        if self.system.is_none() {
            self.system = Some(Connection::system().map_err(err)?);
        }
        let Some(system) = &self.system else {
            return Err(InhibitError("sem barramento do sistema".into())); // no-i18n: log
        };
        let reply = system
            .call_method(
                Some(LOGIN),
                LOGIN_PATH,
                Some(LOGIN_MANAGER),
                "Inhibit",                                         // no-i18n: método D-Bus
                &("handle-lid-switch", "Exodus", reason, "block"), // no-i18n: D-Bus
            )
            .map_err(err)?;
        reply.body().deserialize::<OwnedFd>().map_err(err)
    }
}

impl InhibitBus for ZbusInhibit {
    fn acquire(&mut self, lock: Lock, reason: &str) -> Result<(), InhibitError> {
        match lock {
            Lock::Suspend => self.suspend = Some(self.inhibit_suspend(reason)?),
            Lock::Lid => self.lid = Some(self.inhibit_lid(reason)?),
        }
        Ok(())
    }

    fn release(&mut self, lock: Lock) -> Result<(), InhibitError> {
        match lock {
            Lock::Suspend => {
                let Some(handle) = self.suspend.take() else {
                    return Ok(());
                };
                self.session
                    .call_method(Some(PORTAL), handle.as_str(), Some(REQUEST), "Close", &())
                    .map(|_| ())
                    .map_err(err)
            }
            Lock::Lid => {
                // Fechar o descritor solta a trava do logind.
                drop(self.lid.take());
                Ok(())
            }
        }
    }
}
