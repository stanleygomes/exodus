//! Shared helpers: throwaway repositories with a hermetic git setup.
#![allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use exodus_core::git::{GitRunner, LocalRunner, Repo};
use tempfile::TempDir;

/// True when `git` runs; tests skip with a clear message otherwise.
pub fn git_available() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok()
}

/// Returns from the test with a warning when git is not installed.
#[macro_export]
macro_rules! require_git {
    () => {
        if !common::git_available() {
            eprintln!("SKIPPED: `git` not found in PATH, test not run");
            return;
        }
    };
}

/// A runner that never reads the user's global or system git config.
pub fn runner() -> Arc<LocalRunner> {
    runner_with_global("/dev/null")
}

/// A runner whose "global" git config is the file at `global`.
pub fn runner_with_global(global: &str) -> Arc<LocalRunner> {
    Arc::new(
        LocalRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", global)
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_config("user.name=Exodus Test")
            .with_config("user.email=test@example.com")
            .with_config("commit.gpgsign=false")
            .with_config("core.autocrlf=false")
            .with_config("protocol.file.allow=always"),
    )
}

/// A repository inside a temporary folder that is removed on drop.
pub struct Sandbox {
    pub dir: TempDir,
    pub repo: Repo,
    /// Holds the hostile global config, when there is one.
    pub config: Option<TempDir>,
}

/// Which global git config the sandbox runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Config {
    /// None at all (`/dev/null`).
    Clean,
    /// Every setting known to change diff output or paths, as a user
    /// with an exotic `~/.gitconfig` would have.
    Hostile,
}

/// Settings that break naive diff parsing and patch building.
const HOSTILE: &str = "[diff]\n\tnoprefix = true\n\tmnemonicPrefix = true\n\
\tsrcPrefix = x/\n\tdstPrefix = y/\n\texternal = echo EXTERNAL\n\
[color]\n\tui = always\n\tdiff = always\n\tstatus = always\n\
[status]\n\tshowUntrackedFiles = no\n\
[diff \"up\"]\n\ttextconv = tr a-z A-Z\n\
[apply]\n\twhitespace = fix\n";

/// `git init` on branch `main` in a fresh temporary folder.
pub fn init() -> Sandbox {
    init_with(Config::Clean)
}

/// Like [`init`] with the chosen global config.
pub fn init_with(config: Config) -> Sandbox {
    let dir = TempDir::new().expect("tempdir");
    let (r, config) = match config {
        Config::Clean => (runner(), None),
        Config::Hostile => {
            let cfg = TempDir::new().expect("config dir");
            let attrs = cfg.path().join("attributes");
            std::fs::write(&attrs, "* diff=up\n").expect("attributes");
            let text = format!("{HOSTILE}[core]\n\tattributesFile = {}\n", attrs.display());
            let file = cfg.path().join("gitconfig");
            std::fs::write(&file, text).expect("gitconfig");
            (runner_with_global(&file.display().to_string()), Some(cfg))
        }
    };
    let out = r
        .run(dir.path(), &["init", "-q", "-b", "main"], None)
        .expect("git init");
    assert!(out.success(), "{}", out.stderr);
    let repo = Repo::open(r, dir.path()).expect("open repo");
    Sandbox { dir, repo, config }
}

impl Sandbox {
    pub fn write(&self, rel: &str, content: &str) {
        let path = self.dir.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, content).expect("write file");
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(rel)).expect("read file")
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Runs git and panics on failure; returns stdout.
    pub fn git(&self, args: &[&str]) -> String {
        self.repo.run(args).expect("git command").stdout_string()
    }

    /// The staged diff, immune to any config (plain `a/` `b/` text).
    pub fn cached(&self, extra: &[&str]) -> String {
        let mut args = vec![
            "diff",
            "--cached",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ];
        args.extend_from_slice(extra);
        self.git(&args)
    }

    /// The unstaged diff, immune to any config.
    pub fn unstaged(&self) -> String {
        self.git(&[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ])
    }

    /// Raw content of `rel` in the index.
    pub fn index_blob(&self, rel: &str) -> String {
        self.git(&["cat-file", "blob", &format!(":{rel}")])
    }

    /// Stages everything and commits.
    pub fn commit_all(&self, message: &str) {
        self.git(&["add", "--all"]);
        self.repo.commit(message, false).expect("commit");
    }

    pub fn commit_file(&self, rel: &str, content: &str, message: &str) {
        self.write(rel, content);
        self.commit_all(message);
    }
}

/// `n` numbered lines: "line 1\n" ... "line n\n".
pub fn numbered(n: u32) -> String {
    (1..=n).map(|i| format!("line {i}\n")).collect()
}

/// Same as [`numbered`] with some lines replaced.
pub fn numbered_with(n: u32, edits: &[(u32, &str)]) -> String {
    (1..=n)
        .map(|i| {
            let text = edits
                .iter()
                .find(|(l, _)| *l == i)
                .map_or_else(|| format!("line {i}"), |(_, t)| (*t).to_string());
            format!("{text}\n")
        })
        .collect()
}

/// Builds a real merge conflict on `a.txt` (two regions) plus a clean
/// `x.txt`/`y.txt`. Leaves the merge in progress on `main`.
pub fn make_conflict(sb: &Sandbox) {
    sb.write("a.txt", &numbered(12));
    sb.write("x.txt", "x\n");
    sb.write("y.txt", "y\n");
    sb.commit_all("base");
    sb.git(&["switch", "-q", "-c", "other"]);
    sb.commit_file(
        "a.txt",
        &numbered_with(12, &[(2, "other 2"), (11, "other 11")]),
        "other",
    );
    sb.git(&["switch", "-q", "main"]);
    sb.commit_file(
        "a.txt",
        &numbered_with(12, &[(2, "main 2"), (11, "main 11")]),
        "main",
    );
    let out = sb
        .repo
        .run_raw(&["merge", "other"], None)
        .expect("merge runs");
    assert_eq!(
        out.code,
        1,
        "merge must stop on conflicts: {}",
        out.stdout_string()
    );
}
