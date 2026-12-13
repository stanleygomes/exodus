//! Travas pedidas e soltas conforme a opção, com um dublê do D-Bus.

use std::sync::{Arc, Mutex};

use exodus_core::config::{InhibitSuspend, Power as PowerConfig};

use super::*;

/// Dublê: grava as chamadas e pode recusar a tampa.
#[derive(Clone, Default)]
struct FakeBus {
    calls: Arc<Mutex<Vec<String>>>,
    deny_lid: bool,
}

impl FakeBus {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl InhibitBus for FakeBus {
    fn acquire(&mut self, lock: Lock, reason: &str) -> Result<(), InhibitError> {
        if lock == Lock::Lid && self.deny_lid {
            return Err(InhibitError("recusado".into()));
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("acquire {lock:?} {reason}"));
        Ok(())
    }

    fn release(&mut self, lock: Lock) -> Result<(), InhibitError> {
        self.calls.lock().unwrap().push(format!("release {lock:?}"));
        Ok(())
    }
}

fn cfg(mode: InhibitSuspend, lid: bool) -> PowerConfig {
    PowerConfig {
        inhibit_suspend: mode,
        inhibit_lid: lid,
    }
}

#[test]
fn opcao_decide_as_travas() {
    use InhibitSuspend::*;
    let none = Want::default();
    assert_eq!(wanted(&cfg(Never, true), true), none);
    assert_eq!(wanted(&cfg(AgentWorking, false), false), none);
    let suspend = Want {
        suspend: true,
        lid: false,
    };
    assert_eq!(wanted(&cfg(AgentWorking, false), true), suspend);
    assert_eq!(wanted(&cfg(Always, false), false), suspend);
    let both = Want {
        suspend: true,
        lid: true,
    };
    assert_eq!(wanted(&cfg(Always, true), false), both);
    assert_eq!(wanted(&PowerConfig::default(), true), none, "padrão: Nunca");
}

#[test]
fn agente_trabalhando_pede_e_solta() {
    let bus = FakeBus::default();
    let mut guard = Guard::new(bus.clone());
    let c = cfg(InhibitSuspend::AgentWorking, false);
    for working in [false, true, true, false] {
        guard.set(wanted(&c, working), reason(&c));
    }
    assert_eq!(
        bus.calls(),
        [
            "acquire Suspend Exodus: agente trabalhando",
            "release Suspend"
        ]
    );
    assert_eq!(guard.held(), Want::default());
}

#[test]
fn sempre_com_tampa_e_soltar_ao_fechar() {
    let bus = FakeBus::default();
    {
        let mut guard = Guard::new(bus.clone());
        let c = cfg(InhibitSuspend::Always, true);
        guard.set(wanted(&c, false), reason(&c));
        assert!(guard.held().suspend && guard.held().lid);
    }
    assert_eq!(
        bus.calls(),
        [
            "acquire Suspend Exodus aberto",
            "acquire Lid Exodus aberto",
            "release Suspend",
            "release Lid"
        ],
        "o guarda solta tudo ao sair (app fechando)"
    );
}

#[test]
fn tampa_recusada_nao_derruba_a_suspensao() {
    let bus = FakeBus {
        deny_lid: true,
        ..FakeBus::default()
    };
    let mut guard = Guard::new(bus.clone());
    let c = cfg(InhibitSuspend::Always, true);
    guard.set(wanted(&c, false), reason(&c));
    assert!(guard.held().suspend && !guard.held().lid);
    guard.set(wanted(&cfg(InhibitSuspend::Never, true), false), "");
    assert_eq!(
        bus.calls(),
        ["acquire Suspend Exodus aberto", "release Suspend"]
    );
}

#[test]
fn thread_solta_quando_o_canal_fecha() {
    let bus = FakeBus::default();
    let probe = bus.clone();
    let (tx, handle) = spawn(move || Ok(bus));
    let c = cfg(InhibitSuspend::Always, false);
    tx.send((wanted(&c, false), reason(&c))).unwrap();
    drop(tx);
    handle.unwrap().join().unwrap();
    assert_eq!(
        probe.calls(),
        ["acquire Suspend Exodus aberto", "release Suspend"]
    );
}

#[test]
fn trocar_o_modo_com_a_trava_pedida_pede_de_novo_com_o_motivo_novo() {
    let bus = FakeBus::default();
    let mut guard = Guard::new(bus.clone());
    let agent = cfg(InhibitSuspend::AgentWorking, false);
    let always = cfg(InhibitSuspend::Always, false);
    guard.set(wanted(&agent, true), reason(&agent));
    guard.set(wanted(&always, true), reason(&always));
    guard.set(wanted(&always, false), reason(&always));
    assert_eq!(
        bus.calls(),
        [
            "acquire Suspend Exodus: agente trabalhando",
            "release Suspend",
            "acquire Suspend Exodus aberto"
        ]
    );
    assert!(guard.held().suspend);
}

#[test]
fn power_so_fala_com_a_thread_quando_trava_ou_motivo_mudam() {
    let mut power = Power::default();
    let agent = cfg(InhibitSuspend::AgentWorking, false);
    let always = cfg(InhibitSuspend::Always, false);
    assert_eq!(power.changed(&agent, false), None, "nada pedido");
    assert!(power.changed(&agent, true).is_some());
    assert_eq!(power.changed(&agent, true), None);
    let next = power.changed(&always, true).expect("motivo novo");
    assert_eq!(next.1, "Exodus aberto");
    assert_eq!(power.changed(&always, false), None);
}
