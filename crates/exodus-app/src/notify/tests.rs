use std::sync::{Arc, Mutex};
use std::time::Duration;

use exodus_core::agents::{BlockKind, Notification, NotifyKind, TabKey};

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Notify(BusNote),
    Close(u32),
    Count(usize),
}

#[derive(Debug, Clone, Default)]
struct Mock {
    calls: Arc<Mutex<Vec<Call>>>,
    next: u32,
}

impl DesktopBus for Mock {
    fn notify(&mut self, note: &BusNote) -> Result<u32, BusError> {
        self.calls.lock().unwrap().push(Call::Notify(note.clone()));
        self.next += 1;
        Ok(if note.replaces_id > 0 {
            note.replaces_id
        } else {
            self.next
        })
    }

    fn close(&mut self, id: u32) -> Result<(), BusError> {
        self.calls.lock().unwrap().push(Call::Close(id));
        Ok(())
    }

    fn launcher_count(&mut self, count: usize) -> Result<(), BusError> {
        self.calls.lock().unwrap().push(Call::Count(count));
        Ok(())
    }
}

fn note(tab: &str, kind: NotifyKind) -> Notification {
    Notification {
        key: TabKey::new("local", "s", tab),
        kind,
        title: "claude".into(),
        body: "Posso apagar?".into(),
    }
}

fn calls(c: &NotifyCenter<Mock>) -> Vec<Call> {
    c.bus().calls.lock().unwrap().clone()
}

#[test]
fn blocked_fica_residente_e_sai_quando_desbloqueia() {
    let mut c = NotifyCenter::new(Mock::default());
    let n = note("a", NotifyKind::Blocked(BlockKind::Permission));
    c.show(&n, "zsh · dev");
    let Call::Notify(sent) = &calls(&c)[0] else {
        panic!("sem Notify")
    };
    assert!(sent.resident);
    assert_eq!((sent.expire_ms, sent.urgency, sent.replaces_id), (0, 1, 0));
    assert_eq!(sent.summary, "claude · zsh · dev");
    assert_eq!(sent.body, "Esperando você (permissão): Posso apagar?");
    assert!(
        sent.actions
            .iter()
            .any(|(k, l)| k == "open" && l == "Abrir")
    );
    assert_eq!(c.invoked(1, "open"), Some(n.key.clone()));
    assert_eq!(c.invoked(1, "default"), Some(n.key.clone()));
    assert_eq!(c.invoked(1, "outra"), None);
    c.withdraw(&n.key);
    assert_eq!(calls(&c)[1], Call::Close(1));
    c.withdraw(&n.key);
    assert_eq!(calls(&c).len(), 2, "retirar duas vezes não fecha de novo");
}

#[test]
fn nova_da_mesma_aba_substitui_e_done_nao_e_retirado() {
    let mut c = NotifyCenter::new(Mock::default());
    c.show(&note("a", NotifyKind::Blocked(BlockKind::Question)), "");
    c.show(&note("a", NotifyKind::Done), "");
    let Call::Notify(done) = &calls(&c)[1] else {
        panic!("sem Notify")
    };
    assert_eq!(done.replaces_id, 1);
    assert!(!done.resident);
    assert_eq!(done.expire_ms, -1);
    c.withdraw(&TabKey::new("local", "s", "a"));
    assert_eq!(calls(&c).len(), 2);
    c.closed(1);
    assert_eq!(c.invoked(1, "open"), None);
}

#[test]
fn contador_so_vai_quando_muda() {
    let mut c = NotifyCenter::new(Mock::default());
    c.set_count(0);
    c.set_count(0);
    c.set_count(2);
    assert_eq!(calls(&c), vec![Call::Count(0), Call::Count(2)]);
}

#[test]
fn thread_aplica_comandos_e_devolve_a_aba_do_abrir() {
    let mock = Mock::default();
    let log = mock.calls.clone();
    let (notifier, opened) = Notifier::spawn(move |_| Ok(mock));
    let n = note("b", NotifyKind::Blocked(BlockKind::Auth));
    notifier.send(Cmd::Show(n.clone(), String::new()));
    notifier.send(Cmd::Invoked(1, "open".into()));
    let key = pollster::block_on(opened.recv()).unwrap();
    assert_eq!(key, n.key);
    notifier.send(Cmd::Withdraw(n.key.clone()));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !log.lock().unwrap().contains(&Call::Close(1)) {
        assert!(std::time::Instant::now() < deadline, "Close não chegou");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bell_nao_substitui_a_de_blocked() {
    let mut c = NotifyCenter::new(Mock::default());
    let key = TabKey::new("local", "s", "a");
    c.show(&note("a", NotifyKind::Blocked(BlockKind::Question)), "");
    c.show(&note("a", NotifyKind::Bell), "");
    let Call::Notify(bell) = &calls(&c)[1] else {
        panic!("sem Notify")
    };
    assert_eq!(bell.replaces_id, 0);
    c.withdraw(&key);
    assert_eq!(calls(&c)[2], Call::Close(1));
}

#[test]
fn abrir_da_bell_em_blocked_leva_a_aba_e_fechar_nao_esquece_a_blocked() {
    let mut c = NotifyCenter::new(Mock::default());
    let key = TabKey::new("local", "s", "a");
    c.show(&note("a", NotifyKind::Blocked(BlockKind::Question)), "");
    c.show(&note("a", NotifyKind::Desktop), "");
    assert_eq!(c.invoked(2, "open"), Some(key.clone()), "Abrir da OSC 9");
    c.closed(2);
    assert_eq!(c.invoked(2, "open"), None);
    assert_eq!(c.invoked(1, "open"), Some(key.clone()));
    c.withdraw(&key);
    assert_eq!(calls(&c)[2], Call::Close(1), "blocked ainda é retirada");
}

#[test]
fn notificacoes_seguem_o_config() {
    let mut cfg = Notifications::default();
    let blocked = NotifyKind::Blocked(BlockKind::Question);
    assert!(allowed(&cfg, NotifyKind::Done, false));
    assert!(!allowed(&cfg, NotifyKind::Done, true), "só sem foco");
    assert!(allowed(&cfg, blocked, true), "esperando avisa sempre");
    assert!(allowed(&cfg, NotifyKind::Error, true), "erro avisa sempre");
    cfg.only_unfocused = false;
    assert!(allowed(&cfg, NotifyKind::Bell, true));
    cfg.enabled = false;
    assert!(!allowed(&cfg, blocked, false));
    assert!(!allowed(&cfg, NotifyKind::Error, false));
}

#[test]
fn comandos_retiram_tocam_mostram_e_contam() {
    let cfg = Notifications::default();
    let out = AgentOutput {
        notifications: vec![note("a", NotifyKind::Error), note("b", NotifyKind::Done)],
        withdrawn: vec![crate::workspace::agents::model_key(&TabKey::new(
            "local", "s", "c",
        ))],
        history: Vec::new(),
    };
    let (_, cmds) = commands(out, 3, &cfg, true, |k| format!("aba {}", k.tab));
    let text: Vec<String> = cmds.iter().map(|c| format!("{c:?}")).collect();
    assert_eq!(cmds.len(), 4, "{text:?}");
    assert!(matches!(&cmds[0], Cmd::Withdraw(k) if k.tab == "c"));
    assert!(matches!(cmds[1], Cmd::Sound(true)));
    assert!(matches!(&cmds[2], Cmd::Show(n, at) if n.kind == NotifyKind::Error && at == "aba a"));
    assert!(
        matches!(cmds[3], Cmd::Count(3)),
        "done com a janela focada não vai"
    );
}

#[test]
fn corpo_escapado_nao_vira_marcacao() {
    let got = super::center::escape_markup(r#"<a href="file:///x">a & b</a>"#);
    assert_eq!(got, "&lt;a href=\"file:///x\"&gt;a &amp; b&lt;/a&gt;");
    assert_eq!(super::center::escape_markup("só texto"), "só texto");
}
