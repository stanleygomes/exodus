use super::*;

fn proc(name: &str, argv: &[&str], pid: u32) -> ForegroundProcess {
    ForegroundProcess {
        name: name.to_owned(),
        argv0: argv.first().map(|s| (*s).to_owned()),
        argv: argv.iter().map(|s| (*s).to_owned()).collect(),
        pid: Some(pid),
        ..ForegroundProcess::default()
    }
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// `~/.claude/sessions/<pid>.json` como o Claude Code grava.
fn claude_home(pid: u32, session: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude").join("sessions");
    std::fs::create_dir_all(&dir).unwrap();
    let body =
        format!(r#"{{"pid":{pid},"sessionId":"{session}","cwd":"/p","kind":"interactive"}}"#);
    std::fs::write(dir.join(format!("{pid}.json")), body).unwrap();
    home
}

#[test]
fn claude_volta_com_as_flags_e_a_conversa_dele() {
    let home = claude_home(4_000_000_042, "8a4e-uuid");
    let p = proc(
        "claude",
        &[
            "claude",
            "--dangerously-skip-permissions",
            "--model",
            "opus",
            "-r",
            "velha",
            "conserta o bug",
        ],
        4_000_000_042,
    );
    assert_eq!(
        command_for(home.path(), &p),
        Some(strings(&[
            "claude",
            "--dangerously-skip-permissions",
            "--model",
            "opus",
            "--resume",
            "8a4e-uuid"
        ]))
    );
}

#[test]
fn claude_sem_arquivo_do_pid_nao_retoma() {
    let home = claude_home(4_000_000_042, "x");
    assert_eq!(
        command_for(home.path(), &proc("claude", &["claude"], 4_000_000_007)),
        None
    );
}

#[test]
fn codex_retoma_a_mais_recente_da_pasta() {
    let home = tempfile::tempdir().unwrap();
    let p = proc(
        "codex",
        &["codex", "-m", "o3", "--full-auto", "faz x"],
        4_000_000_009,
    );
    assert_eq!(
        command_for(home.path(), &p),
        Some(strings(&[
            "codex",
            "resume",
            "-m",
            "o3",
            "--full-auto",
            "--last"
        ]))
    );
}

#[test]
fn programa_comum_nao_retoma() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(
        command_for(home.path(), &proc("vim", &["vim", "a.rs"], 4_000_000_003)),
        None
    );
    assert_eq!(
        command_for(home.path(), &proc("zsh", &["zsh"], 4_000_000_003)),
        None
    );
}

#[test]
fn flags_do_agy_tiram_a_conversa_e_o_prompt() {
    let r = RECIPES.iter().find(|r| r.program == "agy").unwrap();
    let args = strings(&[
        "--dangerously-skip-permissions",
        "-r",
        "abc",
        "-i",
        "oi",
        "--mode",
        "plan",
        "--continue",
    ]);
    assert_eq!(
        kept_flags(&args, r),
        strings(&["--dangerously-skip-permissions", "--mode", "plan"])
    );
}

#[test]
fn linha_do_shell_cita_so_o_que_precisa() {
    let line = shell_line(&strings(&[
        "claude",
        "--model",
        "opus 4",
        "--resume",
        "8a4e-uuid",
    ]));
    assert_eq!(
        line.as_deref(),
        Some("claude --model 'opus 4' --resume 8a4e-uuid\n")
    );
    assert_eq!(shell_line(&strings(&["claude", "it's"])), None);
    assert_eq!(shell_line(&strings(&["claude", "a\nb"])), None);
}

#[test]
fn so_retoma_depois_de_reiniciar() {
    let mut s = ResumeStore::default();
    let e = Entry {
        argv: strings(&["claude", "--resume", "x"]),
        boot: "boot-1".into(),
    };
    assert!(s.set("block:a", e.clone()));
    assert!(!s.set("block:a", e), "igual não muda");
    assert_eq!(
        s.pending("block:a", "boot-1"),
        None,
        "mesmo boot: o agente saiu"
    );
    assert_eq!(
        s.pending("block:a", "boot-2"),
        Some(strings(&["claude", "--resume", "x"]).as_slice())
    );
    assert!(s.remove("block:a"));
    assert_eq!(s.pending("block:a", "boot-2"), None);
}

#[test]
fn grava_e_le_o_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let path = ResumeStore::path(dir.path());
    assert_eq!(ResumeStore::load(&path), ResumeStore::default());
    let mut s = ResumeStore::default();
    s.set(
        "block:a",
        Entry {
            argv: strings(&["agy", "--conversation", "c1"]),
            boot: "b".into(),
        },
    );
    s.save(&path).unwrap();
    assert_eq!(ResumeStore::load(&path), s);
    std::fs::write(&path, "{").unwrap();
    assert_eq!(ResumeStore::load(&path), ResumeStore::default());
}

/// `op run -- claude --model opus`: o wrapper fica em primeiro plano, o
/// Claude é filho dele e grava a conversa noutra `CLAUDE_CONFIG_DIR`. A
/// retomada passa pelo wrapper, com a conversa do filho.
#[cfg(target_os = "linux")]
#[test]
fn claude_atras_de_wrapper_volta_pelo_wrapper() {
    wrapper_volta(
        "#!/bin/sh\nd=$(dirname \"$0\")\nshift 2\nagent=$1\nshift\n\
         CLAUDE_CONFIG_DIR=\"$d/cfg\" \"$d/$agent\" \"$@\"\n",
    );
}

/// O wrapper roda o Claude por um `sh -c` (dono, 2026-12-29: voltou só
/// `claude`, sem o wrapper): a subida passa por cima desse shell, que não
/// é o do painel.
#[cfg(target_os = "linux")]
#[test]
fn wrapper_que_passa_por_sh_c_tambem_volta() {
    wrapper_volta(
        "#!/bin/sh\nd=$(dirname \"$0\")\nshift 2\nagent=$1\nshift\n\
         CLAUDE_CONFIG_DIR=\"$d/cfg\" sh -c '\"$0\" \"$@\"; true' \"$d/$agent\" \"$@\"\n",
    );
}

/// Roda `op run -- claude --model opus conserta` com o `op` de `body` e
/// confere que a retomada passa por ele.
#[cfg(target_os = "linux")]
fn wrapper_volta(body: &str) {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path();
    let script = |name: &str, body: &str| {
        let path = bin.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    script("claude", "#!/bin/sh\nsleep 30\n");
    let op = script("op", body);
    let mut child = std::process::Command::new(&op)
        .args(["run", "--", "claude", "--model", "opus", "conserta"])
        .spawn()
        .unwrap();
    let wrapper = child.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let claude = loop {
        let found = procs::agent_below(wrapper, &|p| agent_icon(p).is_some());
        if let Some(pid) = found.and_then(|p| p.pid) {
            break pid;
        }
        assert!(Instant::now() < deadline, "o claude de mentira não subiu");
        std::thread::sleep(Duration::from_millis(20));
    };
    let sessions = bin.join("cfg").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let body = format!(r#"{{"pid":{claude},"sessionId":"da-conversa"}}"#);
    std::fs::write(sessions.join(format!("{claude}.json")), body).unwrap();
    let front = procs::read(wrapper).unwrap();
    let home = tempfile::tempdir().unwrap();
    let got = command_for(home.path(), &front);
    let _ = std::process::Command::new("kill")
        .arg(claude.to_string())
        .status();
    let _ = child.kill();
    let _ = child.wait();
    let op = op.to_string_lossy().into_owned();
    assert_eq!(
        got.unwrap(),
        strings(&[
            &op,
            "run",
            "--",
            "claude",
            "--model",
            "opus",
            "--resume",
            "da-conversa"
        ])
    );
}

/// O wrapper faz `exec` no Claude (dono, 2026-12-29: o `pstree` mostrou o
/// Claude filho direto do zsh): não sobra processo dele, mas o `_` que o
/// shell pôs e a linha do histórico dizem o que foi digitado.
#[cfg(target_os = "linux")]
#[test]
fn wrapper_que_faz_exec_volta_pelo_historico() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = |name: &str, body: &str| {
        let path = bin.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let claude = script("claude", "#!/bin/sh\nexec sleep 30\n");
    let wrap = script(
        "wrap",
        "#!/bin/sh\nshift\nagent=$1\nshift\nexec \"$(dirname \"$0\")/$agent\" \"$@\"\n",
    );
    std::fs::write(
        home.path().join(".zsh_history"),
        ": 1700000000:0;wrap launch claude --model opus\n: 1700000001:0;ls\n",
    )
    .unwrap();
    // O shell põe em `_` o caminho do que roda; o `exec` mantém.
    let mut child = std::process::Command::new(&wrap)
        .args(["launch", "claude", "--model", "opus", "conserta"])
        .env("_", &wrap)
        .spawn()
        .unwrap();
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    while procs::cmdline(pid).is_none_or(|a| !a.iter().any(|w| w.ends_with("sleep"))) {
        assert!(Instant::now() < deadline, "o claude de mentira não subiu");
        std::thread::sleep(Duration::from_millis(20));
    }
    let sessions = home.path().join(".claude").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let body = format!(r#"{{"pid":{pid},"sessionId":"de-antes"}}"#);
    std::fs::write(sessions.join(format!("{pid}.json")), body).unwrap();
    // Como o Rex vê: o processo do agente, com o nome dele.
    let front = ForegroundProcess {
        name: "claude".to_owned(),
        argv0: Some(claude.to_string_lossy().into_owned()),
        argv: strings(&["claude", "--model", "opus", "conserta"]),
        pid: Some(pid),
        ..ForegroundProcess::default()
    };
    let got = command_for(home.path(), &front);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(
        got.unwrap(),
        strings(&[
            "wrap", "launch", "claude", "--model", "opus", "--resume", "de-antes"
        ])
    );
}
