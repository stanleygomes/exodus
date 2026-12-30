//! O agente num host "remoto" (um Rex isolado com `HOME` próprio): a pasta
//! sobe pelo bloco fs sem apagar o que é dele, as regras acham a CLI do
//! Exodus lá, e o perfil lê uma cópia com as saídas apontando para lá.

use crate::support;

use std::path::{Path, PathBuf};

use exodus_app::connection;
use exodus_app::moses::remote::{self, Place, Prepared};
use exodus_core::config::Moses;
use exodus_proto::{Control, EventScope, SessionId, shell_layout};
use serde_json::json;
use support::{RexServer, block_on};

fn agent() -> Moses {
    Moses {
        name: "Aarão".into(),
        command: "claude --model opus".into(),
        ..Moses::default()
    }
}

/// Como o app vê um host: conectado e com `attach_all`.
fn connect(server: &RexServer) -> Control {
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    block_on(control.attach_all(EventScope::All)).unwrap();
    control
}

/// A pasta lá, com uma alma que já é dele e uma CLI do Exodus no lugar de
/// sempre; depois, a sessão do agente e a preparação.
fn prepared(server: &RexServer) -> (SessionId, Prepared) {
    let home = server.home();
    let dir = home.join(".config/exodus/moses");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SOUL.md"), "minha alma").unwrap();
    std::fs::create_dir_all(home.join(".local/bin")).unwrap();
    std::fs::write(home.join(".local/bin/exodus"), "").unwrap();
    let control = connect(server);
    let sh = shell_layout(Some(json!({ "shell": "/bin/sh", "login": false })));
    let created = block_on(control.create_session("Moses", vec![sh])).unwrap();
    let place = Place {
        control,
        session: created.session_id.clone(),
        block: created.initial_windows[0].block_ids[0].clone(),
    };
    let prepared = block_on(remote::prepare(place, agent())).unwrap();
    (created.session_id, prepared)
}

#[test]
fn a_pasta_sobe_para_o_host_sem_apagar_o_que_e_dele() {
    let server = RexServer::start_with_home();
    let (_, prepared) = prepared(&server);
    let dir = server.home().join(".config/exodus/moses");
    assert_eq!(prepared.dir, dir);
    let exodus = server
        .home()
        .join(".local/bin/exodus")
        .display()
        .to_string();
    assert_eq!(prepared.exodus.as_deref(), Some(exodus.as_str()));
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(read("SOUL.md"), "minha alma");
    assert!(read("AGENTS.md").starts_with("# Aarão\n"));
    assert!(read("AGENTS.md").contains(&format!("{exodus} moses routine add")));
    assert!(read("agent.toml").contains("claude --model opus"));
    assert!(read("MEMORY.md").starts_with('#'));
    assert!(dir.join("routines").is_dir() && dir.join("runs").is_dir());
}

/// Uma rotina que rodou uma vez e uma que nunca rodou.
fn routines(dir: &Path) {
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "routines/backup.toml",
        "name = \"Backup\"\ncron = \"0 3 * * *\"\nprompt = \"p\"",
    );
    write(
        "routines/nova.toml",
        "name = \"Nova\"\ncron = \"0 9 * * 1\"\nprompt = \"p\"",
    );
    std::fs::create_dir_all(dir.join("runs/backup")).unwrap();
    write(
        "runs/backup/100.json",
        r#"{"started":100,"finished":160,"code":0}"#,
    );
}

#[test]
fn o_perfil_le_a_copia_da_pasta_de_la() {
    let server = RexServer::start_with_home();
    let (session, prepared) = prepared(&server);
    let dir = prepared.dir.clone();
    routines(&dir);
    let copy: PathBuf = server.home().with_file_name("copy");
    let read = |session: SessionId| {
        let fetched = block_on(remote::fetch(connect(&server), session, dir.clone())).unwrap();
        remote::open(&fetched, &copy, &dir).unwrap()
    };
    let snap = read(session.clone());
    let names: Vec<_> = snap.routines.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Backup", "Nova"]);
    let backup = &snap.routines[0];
    assert!(backup.last.as_ref().is_some_and(|r| r.ok()));
    assert_eq!(
        backup.log.as_deref(),
        Some(dir.join("runs/backup/100.log").as_path())
    );
    assert!(snap.routines[1].last.is_none());
    assert!(copy.join("SOUL.md").is_file());

    // O dono apagou as rotinas e a memória lá: o perfil ainda lê.
    std::fs::remove_dir_all(dir.join("routines")).unwrap();
    std::fs::remove_file(dir.join("MEMORY.md")).unwrap();
    assert!(read(session).routines.is_empty());
}
