//! Host por SSH contra um rex server isolado (nunca o do dono). Sem `sshd`
//! na máquina de teste, um `ssh` de mentira faz os dois papéis que o Exodus
//! usa: responde o caminho do socket e, com `-N -L`, encaminha o socket
//! pelo `socat`. O resto é o código de verdade: achar o socket, abrir o
//! túnel, conectar pelo socket local, ver as sessões e soltar o túnel.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use crate::support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use exodus_app::fleet::Problem;
use exodus_app::fleet::endpoints::connect_remote;
use exodus_app::fleet::ssh::Target;
use exodus_proto::Endpoint;
use support::{RexServer, block_on};

/// Escreve o `ssh` de mentira: `find` é o que ele faz sem `-N` (o shell que
/// acha o socket), `-N` encaminha com o socat.
fn fake_ssh(dir: &Path, find: &str) -> PathBuf {
    let path = dir.join("ssh");
    let script = format!(
        "#!/bin/sh\n\
         for a; do [ \"$a\" = -N ] && tunnel=1; done\n\
         if [ -n \"$tunnel\" ]; then\n\
           while [ $# -gt 0 ]; do [ \"$1\" = -L ] && spec=$2; shift; done\n\
           exec socat UNIX-LISTEN:\"${{spec%%:*}}\",fork UNIX-CONNECT:\"${{spec#*:}}\"\n\
         fi\n\
         {find}\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn target(program: &Path) -> Target {
    let mut t = Target::parse("eu@maquina").unwrap();
    t.program = program.to_string_lossy().into_owned();
    t
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("exodus-ssh-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn conecta_pelo_tunel_e_solta_o_socket() {
    let server = RexServer::start();
    let Endpoint::Unix(sock) = &server.endpoint else {
        panic!("server isolado sem socket");
    };
    let dir = tmp("ok");
    let ssh = fake_ssh(&dir, &format!("printf %s '{}'", sock.display()));
    let local = dir.join("run").join("host.sock");
    let done = block_on(connect_remote(
        Vec::new(),
        Some((target(&ssh), local.clone())),
        None,
    ))
    .unwrap_or_else(|p| panic!("túnel falhou: {}", p.human()));
    assert_eq!(done.url, "ssh://eu@maquina");
    assert_eq!(done.control.endpoint(), &Endpoint::Unix(local.clone()));
    // O Rex do outro lado responde pelo túnel.
    block_on(done.control.request("session.list", serde_json::json!({}))).unwrap();
    let mode = std::fs::metadata(local.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700, "pasta do socket só do usuário");
    drop(done);
    assert!(!local.exists(), "solto, o túnel apaga o socket");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sem_rex_do_outro_lado_diz_isso() {
    let dir = tmp("norex");
    let ssh = fake_ssh(&dir, "exit 3");
    let local = dir.join("host.sock");
    let Err(problem) = block_on(connect_remote(
        Vec::new(),
        Some((target(&ssh), local)),
        None,
    )) else {
        panic!("conectou sem Rex");
    };
    assert!(matches!(problem, Problem::Other(_)), "{problem:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chave_recusada_vira_problema_de_login() {
    let dir = tmp("auth");
    let ssh = fake_ssh(
        &dir,
        "echo 'eu@maquina: Permission denied (publickey).' >&2; exit 255",
    );
    let local = dir.join("host.sock");
    let Err(problem) = block_on(connect_remote(
        Vec::new(),
        Some((target(&ssh), local)),
        None,
    )) else {
        panic!("conectou sem chave");
    };
    let Problem::Other(text) = problem else {
        panic!("{problem:?}");
    };
    assert!(text.contains("SSH") || text.contains("ssh"), "{text}");
}
