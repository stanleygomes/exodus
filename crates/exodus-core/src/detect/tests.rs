use std::cell::Cell;
use std::collections::HashMap;

use super::*;

struct Fs {
    dirs: HashMap<String, Vec<DirItem>>,
    calls: Cell<usize>,
}

impl Fs {
    fn new(entries: &[(&str, &[&str])]) -> Self {
        let dirs = entries
            .iter()
            .map(|(path, names)| {
                let items = names
                    .iter()
                    .map(|n| match n.strip_suffix('/') {
                        Some(d) => DirItem::dir(d),
                        None => DirItem::file(n),
                    })
                    .collect();
                ((*path).to_owned(), items)
            })
            .collect();
        Self {
            dirs,
            calls: Cell::new(0),
        }
    }
}

impl DirLister for Fs {
    fn list(&self, path: &str) -> Option<Vec<DirItem>> {
        self.calls.set(self.calls.get() + 1);
        self.dirs.get(path).cloned()
    }
}

fn proc(name: &str, script: Option<&str>, argv: &[&str]) -> ForegroundProcess {
    ForegroundProcess {
        name: name.to_owned(),
        argv0: argv.first().map(|s| (*s).to_owned()),
        script: script.map(str::to_owned),
        argv: argv.iter().map(|s| (*s).to_owned()).collect(),
        cwd: None,
        pid: None,
    }
}

fn input(process: Option<ForegroundProcess>, cwd: &str) -> DetectInput {
    DetectInput {
        host: "desktop".into(),
        process,
        app: None,
        cwd: Some(cwd.into()),
        home: Some("/home/u".into()),
    }
}

fn icon_of(p: ForegroundProcess) -> &'static str {
    let fs = Fs::new(&[]);
    Detector::new().detect(&input(Some(p), "/home/u"), &fs).icon
}

#[test]
fn folder_table() {
    let cases: &[(&[&str], &str)] = &[
        (&["Cargo.toml", "src/"], "lang.rust"),
        (&["package.json", "node_modules/"], "lang.node"),
        (&["package.json", "next.config.mjs"], "fw.nextjs"),
        (&["package.json", "vite.config.ts"], "fw.vite"),
        (&["package.json", "nest-cli.json"], "fw.nest"),
        (&["go.mod", "main.go"], "lang.go"),
        (&["composer.json"], "lang.php"),
        (&["composer.json", "artisan"], "fw.laravel"),
        (&["pom.xml"], "lang.java"),
        (&["pyproject.toml"], "lang.python"),
        (&["Gemfile"], "lang.ruby"),
        (&["App.csproj"], "lang.dotnet"),
        (&["mix.exs"], "lang.elixir"),
        (&["pubspec.yaml"], "fw.flutter"),
        (&["Dockerfile"], "tool.docker"),
        (&["main.tf"], "tool.terraform"),
        (&["bun.lock", "package.json"], "lang.bun"),
    ];
    for (names, want) in cases {
        let fs = Fs::new(&[("/p", names)]);
        let got = Detector::new().detect(&input(Some(proc("zsh", None, &["zsh"])), "/p"), &fs);
        assert_eq!(got.icon, *want, "{names:?}");
        assert_eq!(got.source, Source::Folder);
        assert_eq!(got.title, "zsh");
    }
}

#[test]
fn empty_folder_is_terminal_with_path() {
    let fs = Fs::new(&[("/home/u/docs", &[])]);
    let got = Detector::new().detect(&input(None, "/home/u/docs"), &fs);
    assert_eq!(got.icon, "terminal");
    assert_eq!(got.source, Source::Terminal);
    assert_eq!(got.path, "~/docs");
    assert_eq!(got.color, icons::TERMINAL_COLOR);
}

#[test]
fn agents_from_processes() {
    let cases = [
        (proc("claude", None, &["claude"]), "agent.claude"),
        (
            proc(
                "node",
                Some("/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js"),
                &["node", "/x/cli.js"],
            ),
            "agent.claude",
        ),
        (proc("codex", None, &["codex"]), "agent.codex"),
        (
            proc(
                "node",
                Some("/home/u/.bun/install/global/node_modules/@openai/codex/bin/codex.js"),
                &[],
            ),
            "agent.codex",
        ),
        (proc("gemini", None, &["gemini"]), "agent.gemini"),
        (
            proc("node", None, &["node", "/usr/bin/gemini"]),
            "agent.gemini",
        ),
        (proc("agy", None, &["agy"]), "agent.antigravity"),
        (
            proc("antigravity", None, &["antigravity"]),
            "agent.antigravity",
        ),
        (proc("grok", None, &["grok"]), "agent.grok"),
        (
            proc(
                "python3",
                Some("/usr/bin/aider"),
                &["python3", "/usr/bin/aider"],
            ),
            "agent.aider",
        ),
        (
            proc("bun", None, &["bun", "x", "opencode"]),
            "agent.opencode",
        ),
        (proc("opencode", None, &["opencode"]), "agent.opencode"),
        (
            proc("cursor-agent", None, &["cursor-agent"]),
            "agent.cursor",
        ),
        (proc("copilot", None, &["copilot"]), "agent.copilot"),
        (
            proc(
                "node",
                Some("/lib/node_modules/@github/copilot/index.js"),
                &[],
            ),
            "agent.copilot",
        ),
    ];
    for (p, want) in cases {
        assert_eq!(icon_of(p.clone()), want, "{p:?}");
    }
}

#[test]
fn agent_beats_runtime_and_folder() {
    let fs = Fs::new(&[("/p", &["Cargo.toml"])]);
    let mut i = input(Some(proc("claude", None, &["claude"])), "/p");
    let got = Detector::new().detect(&i, &fs);
    assert_eq!((got.icon, got.source), ("agent.claude", Source::Agent));
    assert_eq!(got.title, "Claude Code");
    // `app` alone also identifies the agent (process is only a node).
    i.process = Some(proc("node", None, &["node"]));
    i.app = Some("claude".into());
    assert_eq!(Detector::new().detect(&i, &fs).icon, "agent.claude");
}

#[test]
fn runtimes() {
    let cases = [
        ("node", "lang.node"),
        ("bun", "lang.bun"),
        ("deno", "lang.deno"),
        ("python3.12", "lang.python"),
        ("php", "lang.php"),
        ("java", "lang.java"),
        ("gradle", "lang.java"),
        ("mvn", "lang.java"),
        ("go", "lang.go"),
        ("cargo", "lang.rust"),
        ("rustc", "lang.rust"),
        ("ruby", "lang.ruby"),
        ("docker", "tool.docker"),
        ("vim", "tool.vim"),
        ("nvim", "tool.neovim"),
        ("ssh", "tool.ssh"),
        ("git", "tool.git"),
        ("psql", "tool.postgres"),
    ];
    for (name, want) in cases {
        assert_eq!(icon_of(proc(name, None, &[name])), want, "{name}");
    }
}

#[test]
fn runtime_beats_folder_and_shell_does_not() {
    let fs = Fs::new(&[("/p", &["Cargo.toml"])]);
    let got = Detector::new().detect(&input(Some(proc("node", None, &["node"])), "/p"), &fs);
    assert_eq!((got.icon, got.source), ("lang.node", Source::Runtime));
    let got = Detector::new().detect(&input(Some(proc("-zsh", None, &["-zsh"])), "/p"), &fs);
    assert_eq!(got.source, Source::Folder);
}

#[test]
fn project_folder_named_like_an_agent_is_not_an_agent() {
    let p = proc(
        "node",
        Some("/home/u/projects/aider/server.js"),
        &["node", "server.js"],
    );
    assert_eq!(icon_of(p), "lang.node");
}

#[test]
fn folder_cache_lists_once() {
    let fs = Fs::new(&[("/p", &["go.mod"])]);
    let mut d = Detector::new();
    let i = input(None, "/p");
    assert_eq!(d.detect(&i, &fs).icon, "lang.go");
    assert_eq!(d.detect(&i, &fs).icon, "lang.go");
    assert_eq!(fs.calls.get(), 1);
    d.invalidate("desktop", "/p");
    d.detect(&i, &fs);
    assert_eq!(fs.calls.get(), 2);
    // Unlistable folders are not cached.
    let i = input(None, "/nope");
    d.detect(&i, &fs);
    d.detect(&i, &fs);
    assert_eq!(fs.calls.get(), 4);
}

#[test]
fn short_path_cases() {
    assert_eq!(short_path("/home/u", Some("/home/u")), "~");
    assert_eq!(short_path("/home/u/a", Some("/home/u/")), "~/a");
    assert_eq!(short_path("/home/user2", Some("/home/u")), "/home/user2");
    assert_eq!(short_path("/etc", None), "/etc");
}

#[test]
fn every_referenced_icon_has_a_color() {
    for id in all_ids() {
        assert!(color_of(id).is_some());
    }
    let used = process::referenced_icons()
        .into_iter()
        .chain(folder::referenced_icons());
    for icon in used {
        assert!(color_of(icon).is_some(), "{icon}");
    }
}
