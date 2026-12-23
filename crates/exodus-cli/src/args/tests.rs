//! Os argumentos de cada comando.

use super::*;

fn parse(v: &[&str]) -> Result<Cli, ArgsError> {
    Cli::parse(v.iter().map(|s| (*s).to_owned()))
}

fn cmd(v: &[&str]) -> Command {
    parse(v).unwrap().command
}

#[test]
fn janela_com_endpoint_e_sessao() {
    let want = Command::Window {
        endpoint: Some("unix:///tmp/r.sock".into()),
        session: Some("dev".into()),
    };
    assert_eq!(
        cmd(&["--endpoint", "unix:///tmp/r.sock", "--session=dev"]),
        want
    );
    assert_eq!(
        parse(&["--session"]),
        Err(ArgsError::NoValue("--session".into()))
    );
    assert!(matches!(
        parse(&["--nada"]),
        Err(ArgsError::UnknownOption(_))
    ));
    assert!(matches!(
        parse(&["nada"]),
        Err(ArgsError::UnknownCommand(_))
    ));
}

#[test]
fn help_version_e_json() {
    for h in ["help", "--help", "-h"] {
        assert_eq!(cmd(&[h]), Command::Help);
    }
    assert_eq!(cmd(&["-V"]), Command::Version);
    let cli = parse(&["status", "--json"]).unwrap();
    assert_eq!(
        (cli.command, cli.json),
        (Command::App(AppCall::Status), true)
    );
    assert_eq!(
        parse(&["status", "x"]),
        Err(ArgsError::Usage("exodus status"))
    );
}

#[test]
fn diff_pede_dois_arquivos_que_existem() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let s = f.path().to_string_lossy().into_owned();
    let want = AppCall::Diff {
        old: f.path().into(),
        new: f.path().into(),
    };
    assert_eq!(cmd(&["diff", &s, &s]), Command::App(want));
    assert!(matches!(parse(&["diff", &s]), Err(ArgsError::Usage(_))));
    assert!(matches!(
        parse(&["diff", &s, "/nao/existe"]),
        Err(ArgsError::NotAFile(_))
    ));
}

#[test]
fn ferramentas_e_call() {
    let fmt = |input, lang: Option<&str>, minify| Command::Format {
        input,
        lang: lang.map(Into::into),
        minify,
    };
    assert_eq!(cmd(&["format"]), fmt(Input::Stdin, None, false));
    assert_eq!(
        cmd(&["minify", "-", "--lang=json"]),
        fmt(Input::Stdin, Some("json"), true)
    );
    assert_eq!(
        cmd(&["format", "-l", "yaml", "-m"]),
        fmt(Input::Stdin, Some("yaml"), true)
    );
    assert!(matches!(
        parse(&["format", "/nao/existe"]),
        Err(ArgsError::NotAFile(_))
    ));
    assert_eq!(
        cmd(&["jwt", "eyJ"]),
        Command::Jwt(Input::Text("eyJ".into()))
    );
    assert_eq!(cmd(&["peek", "-"]), Command::Peek(Input::Stdin));
    let Command::Call(m, p) = cmd(&["call", "status", r#"{"a":1}"#]) else {
        panic!("não é call");
    };
    assert_eq!((m.as_str(), p.len()), ("status", 1));
    assert_eq!(parse(&["call", "x", "[1]"]), Err(ArgsError::BadParams));
}

#[test]
fn open_show_e_notify() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let s = f.path().to_string_lossy().into_owned();
    let want = AppCall::Open {
        path: f.path().into(),
        line: Some(4),
        col: Some(2),
    };
    assert_eq!(cmd(&["open", &format!("{s}:4:2")]), Command::App(want));
    assert!(matches!(
        parse(&["open", "/nao/existe:3"]),
        Err(ArgsError::NotAFile(_))
    ));
    let show = Command::Show {
        input: Input::Stdin,
        name: Some("r.json".into()),
        format: true,
    };
    assert_eq!(cmd(&["show", "--name", "r.json", "-f"]), show);
    let note = AppCall::Notify {
        title: Some("CI".into()),
        body: "build ok".into(),
    };
    assert_eq!(
        cmd(&["notify", "build", "ok", "--title=CI"]),
        Command::App(note)
    );
    assert!(matches!(parse(&["notify"]), Err(ArgsError::Usage(_))));
}

#[test]
fn tabs_agents_focus_e_events() {
    assert_eq!(cmd(&["tabs"]), Command::App(AppCall::Tabs));
    assert_eq!(cmd(&["sessions"]), Command::App(AppCall::Tabs));
    assert_eq!(cmd(&["agents", "--json"]), Command::App(AppCall::Agents));
    assert_eq!(cmd(&["events"]), Command::App(AppCall::Events));
    let focus = |h: Option<&str>, s: Option<&str>, t: Option<&str>| {
        Command::App(AppCall::Focus {
            host: h.map(Into::into),
            session: s.map(Into::into),
            tab: t.map(Into::into),
        })
    };
    assert_eq!(cmd(&["focus"]), focus(None, None, None));
    assert_eq!(
        cmd(&["focus", "dev", "logs", "--host=pc"]),
        focus(Some("pc"), Some("dev"), Some("logs"))
    );
    assert!(matches!(
        parse(&["focus", "a", "b", "c"]),
        Err(ArgsError::Usage(_))
    ));
    assert!(matches!(parse(&["tabs", "x"]), Err(ArgsError::Usage(_))));
}

#[test]
fn notas() {
    use crate::notes::NotesCmd;
    let notes = |v: &[&str]| -> NotesCmd {
        match cmd(&[&["notes"], v].concat()) {
            Command::Notes(n) => n,
            other => panic!("não é notes: {other:?}"),
        }
    };
    assert_eq!(notes(&[]), NotesCmd::List);
    assert_eq!(
        notes(&["search", "deploy", "prod"]),
        NotesCmd::Search("deploy prod".into())
    );
    assert_eq!(notes(&["show", "Deploy"]), NotesCmd::Show("Deploy".into()));
    let new = NotesCmd::New {
        title: "Ideias".into(),
        body: Some(Input::Stdin),
    };
    assert_eq!(notes(&["new", "Ideias", "-"]), new);
    let append = NotesCmd::Append {
        id: "Ideias".into(),
        text: Input::Text("mais uma".into()),
    };
    assert_eq!(notes(&["append", "Ideias", "mais", "uma"]), append);
    assert!(matches!(
        parse(&["notes", "show"]),
        Err(ArgsError::Usage(_))
    ));
    assert!(matches!(
        parse(&["notes", "nada"]),
        Err(ArgsError::Usage(_))
    ));
}

#[test]
fn theme_e_skill() {
    let file = env!("CARGO_MANIFEST_PATH");
    assert_eq!(cmd(&["theme"]), Command::App(AppCall::Themes));
    assert_eq!(cmd(&["theme", "list"]), Command::App(AppCall::Themes));
    let set = AppCall::SetTheme {
        name: "Dracula".into(),
        show: true,
    };
    assert_eq!(
        cmd(&["theme", "set", "Dracula", "--show"]),
        Command::App(set)
    );
    assert_eq!(
        cmd(&["theme", "check", file]),
        Command::Theme(ThemeCmd::Check(file.into()))
    );
    let install = ThemeCmd::Install {
        file: file.into(),
        name: Some("Night Owl".into()),
    };
    assert_eq!(
        cmd(&["theme", "install", file, "--name=Night Owl"]),
        Command::Theme(install)
    );
    for bad in [
        &["theme", "set"][..],
        &["theme", "list", "x"],
        &["theme", "check", file, "--show"],
        &["skill", "nada"],
    ] {
        assert!(matches!(parse(bad), Err(ArgsError::Usage(_))), "{bad:?}");
    }
    assert!(matches!(
        parse(&["theme", "check", "/nao/existe"]),
        Err(ArgsError::NotAFile(_))
    ));
}

#[test]
fn skill_e_agentes() {
    assert_eq!(cmd(&["skill"]), Command::Skill(SkillCmd::Print));
    assert_eq!(
        cmd(&["skill", "install", "--dir", "/x"]),
        Command::Skill(SkillCmd::Install {
            agents: Vec::new(),
            dir: Some("/x".into())
        })
    );
    use crate::skill::SkillAgent;
    assert_eq!(
        cmd(&["skill", "install", "--agent", "agy,codex", "--agent=claude"]),
        Command::Skill(SkillCmd::Install {
            agents: vec![
                SkillAgent::Antigravity,
                SkillAgent::Codex,
                SkillAgent::Claude
            ],
            dir: None
        })
    );
    assert_eq!(
        parse(&["skill", "install", "--agent", "gpt"]),
        Err(ArgsError::UnknownAgent("gpt".into()))
    );
    assert!(matches!(
        parse(&["skill", "--agent", "all"]),
        Err(ArgsError::Usage(_))
    ));
}

#[test]
fn version_e_update() {
    let up = |c| Command::Update(c);
    assert_eq!(cmd(&["version"]), up(UpdateCmd::Version));
    assert_eq!(cmd(&["--version"]), Command::Version, "o de máquina fica");
    assert_eq!(cmd(&["update"]), up(UpdateCmd::Install(None)));
    assert_eq!(cmd(&["update", "--check"]), up(UpdateCmd::Check));
    assert_eq!(cmd(&["update", "--list", "--json"]), up(UpdateCmd::List));
    assert_eq!(
        cmd(&["update", "v1.4.0"]),
        up(UpdateCmd::Install(Some("1.4.0".into())))
    );
    assert!(matches!(
        parse(&["update", "ontem"]),
        Err(ArgsError::Usage(_))
    ));
    assert!(matches!(
        parse(&["update", "--force"]),
        Err(ArgsError::UnknownOption(_))
    ));
    assert!(matches!(parse(&["version", "x"]), Err(ArgsError::Usage(_))));
}
