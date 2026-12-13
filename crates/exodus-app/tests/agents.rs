//! Agentes contra um rex server isolado (nunca o do dono): OSC 7501 e
//! OSC 9 escritos num terminal viram estado na lateral, linha no
//! histórico (SQLite numa pasta temporária) e chamada D-Bus (dublê; nada
//! de notificação de verdade). Ctrl+Shift+J percorre as bloqueadas.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use exodus_app::connection;
use exodus_app::notify::{self, BusError, BusNote, Cmd, DesktopBus, NotifyCenter};
use exodus_app::workspace::agents::core_key;
use exodus_app::workspace::net;
use exodus_app::workspace::order::SortPrefs;
use exodus_app::workspace::{AgentOutput, AgentState, Effect, TabKey, Workspace};
use exodus_core::agents::{BlockKind, HistoryStore, HistoryWriter, Phase};
use exodus_proto::{BlockId, Control, ControlEvent, EventScope, SessionId, shell_layout};
use serde_json::json;
use support::{RexServer, TIMEOUT, block_on};

const H: &str = "local";
/// "Posso rodar rm?" em base64.
const MSG_B64: &str = "UG9zc28gcm9kYXIgcm0/";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Notify(BusNote),
    Close(u32),
    Count(usize),
}

#[derive(Default)]
struct Mock {
    calls: Arc<Mutex<Vec<Call>>>,
    next: u32,
}

impl DesktopBus for Mock {
    fn notify(&mut self, note: &BusNote) -> Result<u32, BusError> {
        self.calls.lock().unwrap().push(Call::Notify(note.clone()));
        self.next += 1;
        Ok(self.next)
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

/// A lateral sem janela, com o caminho de agentes do app: modelo →
/// centro de notificações (dublê) e histórico.
struct Side {
    control: Control,
    ws: Workspace,
    center: NotifyCenter<Mock>,
    history: HistoryWriter,
}

impl Side {
    fn new(server: &RexServer, db: &std::path::Path) -> Self {
        let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
        let store = HistoryStore::open(db).unwrap();
        store.close_stale(0).unwrap();
        let mut side = Self {
            control,
            ws: Workspace::new(),
            center: NotifyCenter::new(Mock::default()),
            history: HistoryWriter::spawn(store).unwrap(),
        };
        side.ws.add_host(H, "local");
        let list = block_on(side.control.attach_all(EventScope::All)).unwrap();
        let fx = side.ws.set_sessions(H, &list);
        side.run(fx);
        side
    }

    fn run(&mut self, mut queue: Vec<Effect>) {
        while let Some(effect) = queue.pop() {
            let outcome = block_on(net::request(&self.control, effect));
            queue.extend(self.ws.apply_outcome(outcome));
        }
        self.dispatch();
    }

    /// O que `Root::agents_changed` faz, com o dublê no lugar do zbus.
    fn dispatch(&mut self) {
        let AgentOutput {
            notifications,
            withdrawn,
            history,
        } = self.ws.take_agent_output();
        self.history.send(history).unwrap();
        for key in withdrawn {
            notify::apply(&mut self.center, Cmd::Withdraw(core_key(&key)));
        }
        for n in notifications {
            notify::apply(&mut self.center, Cmd::Show(n, "sh · dev".into()));
        }
        let waiting = self.ws.waiting(&SortPrefs::default()).len();
        notify::apply(&mut self.center, Cmd::Count(waiting));
    }

    fn until(&mut self, what: &str, cond: impl Fn(&Workspace) -> bool) {
        let rx = self.control.events();
        let deadline = Instant::now() + TIMEOUT;
        while !cond(&self.ws) {
            assert!(Instant::now() < deadline, "tempo esgotado: {what}");
            match rx.try_recv() {
                Ok(ControlEvent::Event(msg)) => {
                    let fx = self.ws.apply_event(H, &msg.event);
                    self.run(fx);
                }
                Ok(ControlEvent::Closed(why)) => panic!("control caiu: {why:?}"),
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    fn calls(&self) -> Vec<Call> {
        self.center.bus().calls.lock().unwrap().clone()
    }

    fn agent(&self, key: &TabKey) -> Option<AgentState> {
        self.ws.tab(key).and_then(|t| t.agent)
    }
}

fn sh() -> serde_json::Value {
    shell_layout(Some(json!({ "shell": "/bin/sh", "login": false })))
}

fn osc7501(fields: &str) -> String {
    format!("printf '\\033]7501;{fields}\\007'\r")
}

/// Sessão `dev` com `n` abas: as chaves e os blocos.
fn session(side: &mut Side, n: usize) -> (SessionId, Vec<(TabKey, BlockId)>) {
    let control = side.control.clone();
    let created = block_on(control.create_session("dev", vec![sh()])).unwrap();
    let id = created.session_id.clone();
    for _ in 1..n {
        block_on(control.new_window(&id, None, sh())).unwrap();
    }
    side.until("abas com bloco", |ws| {
        ws.session(H, &id)
            .is_some_and(|s| s.tabs.len() == n && s.tabs.iter().all(|t| t.block.is_some()))
    });
    let tabs = side.ws.session(H, &id).unwrap().tabs.clone();
    let keys = tabs
        .iter()
        .map(|t| {
            let key = TabKey {
                host: H.into(),
                session: id.clone(),
                window: t.window.clone(),
            };
            (key, t.block.clone().unwrap())
        })
        .collect();
    (id, keys)
}

#[test]
fn osc_7501_e_9_viram_estado_historico_e_dbus() {
    let server = RexServer::start();
    let dir = std::env::temp_dir().join(format!("exodus-agents-{}", std::process::id()));
    let db = dir.join("history.db");
    let mut side = Side::new(&server, &db);
    side.ws.set_focus(None, true);
    let (id, tabs) = session(&mut side, 1);
    let (key, block) = tabs[0].clone();
    let write = |side: &Side, text: &str| block_on(side.control.write(&id, &block, text)).unwrap();

    write(&side, &osc7501("state=working:app=claude"));
    side.until("working", |ws| {
        ws.tab(&key).and_then(|t| t.agent) == Some(AgentState::Working)
    });
    let fields = format!("state=blocked:kind=permission:app=claude:msg={MSG_B64}");
    write(&side, &osc7501(&fields));
    side.until("blocked", |ws| {
        ws.tab(&key).and_then(|t| t.agent) == Some(AgentState::Blocked)
    });
    let info = side.ws.tab(&key).unwrap().agent_info.clone();
    assert_eq!(info.kind, Some(BlockKind::Permission));
    assert_eq!(info.msg.as_deref(), Some("Posso rodar rm?"));
    let blocked = side.calls().into_iter().find_map(|c| match c {
        Call::Notify(n) if n.resident => Some(n),
        _ => None,
    });
    let blocked = blocked.expect("Notify residente do blocked");
    assert!(blocked.body.contains("permissão"), "{}", blocked.body);
    assert!(side.calls().contains(&Call::Count(1)));

    write(&side, &osc7501("state=done:app=claude"));
    side.until("done", |ws| {
        ws.tab(&key).and_then(|t| t.agent) == Some(AgentState::Done)
    });
    let calls = side.calls();
    assert!(
        calls.contains(&Call::Close(1)),
        "blocked retirado: {calls:?}"
    );
    assert!(calls.contains(&Call::Count(0)));

    write(&side, "printf '\\033]9;build ok\\007'\r");
    side.until("osc 9", |ws| ws.tab(&key).is_some_and(|t| t.unseen));
    let osc9 = side.calls().into_iter().any(|c| match c {
        Call::Notify(n) => n.body == "build ok",
        _ => false,
    });
    assert!(osc9, "Notify do OSC 9: {:?}", side.calls());

    side.history.flush().unwrap();
    let store = HistoryStore::open(&db).unwrap();
    let runs = store.recent(5).unwrap();
    let run = runs.first().expect("execução no histórico");
    assert_eq!(
        (run.state, run.app.as_deref()),
        (Phase::Done, Some("claude"))
    );
    assert_eq!(run.key, core_key(&key));
    assert!(store.running().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_shift_j_percorre_as_bloqueadas_do_server() {
    let server = RexServer::start();
    let dir = std::env::temp_dir().join(format!("exodus-agents-j-{}", std::process::id()));
    let mut side = Side::new(&server, &dir.join("history.db"));
    let (id, tabs) = session(&mut side, 3);
    for i in [0, 2] {
        let text = osc7501("state=blocked:kind=question:app=claude");
        block_on(side.control.write(&id, &tabs[i].1, &text)).unwrap();
    }
    side.until("duas bloqueadas", |ws| {
        ws.waiting(&SortPrefs::default()).len() == 2
    });
    let prefs = SortPrefs::default();
    let first = side.ws.next_waiting(&prefs, None).unwrap();
    let second = side.ws.next_waiting(&prefs, Some(&first)).unwrap();
    let third = side.ws.next_waiting(&prefs, Some(&second)).unwrap();
    assert_ne!(first, second);
    assert_eq!(third, first, "repetir volta à primeira");
    assert_eq!(side.agent(&tabs[1].0), None);
    let blocked: Vec<_> = [first, second].into_iter().collect();
    assert!(blocked.contains(&tabs[0].0) && blocked.contains(&tabs[2].0));
    assert!(side.calls().contains(&Call::Count(2)));
    let _ = std::fs::remove_dir_all(&dir);
}
