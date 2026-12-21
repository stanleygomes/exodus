//! The process boundary: [`GitRunner`] runs `git <args>` in a folder.
//!
//! [`LocalRunner`] spawns the real `git`. A remote runner (a hidden Rex
//! block on the terminal's machine) can implement the same trait later.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;

use super::error::GitError;

/// Result of one git invocation, whatever the exit code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitOutput {
    /// Raw standard output.
    pub stdout: Vec<u8>,
    /// Standard error, lossily decoded.
    pub stderr: String,
    /// Exit code (`-1` when killed by a signal).
    pub code: i32,
}

impl GitOutput {
    /// True for exit code 0.
    pub fn success(&self) -> bool {
        self.code == 0
    }

    /// Standard output, lossily decoded as UTF-8.
    pub fn stdout_string(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

/// Runs `git <args>` in `cwd`, optionally feeding `stdin`.
///
/// `Err` means git could not run at all; a non-zero exit is an `Ok` with
/// `code != 0` so callers can treat codes like `diff --no-index`'s 1.
pub trait GitRunner: Send + Sync {
    /// Executes one git command and waits for it.
    fn run(&self, cwd: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<GitOutput, GitError>;
}

/// Runs the `git` found in `PATH` with a hermetic, non-interactive setup.
///
/// Sets `GIT_OPTIONAL_LOCKS=0`, `LC_ALL=C`, no pager, no prompts and no
/// editor, and clears `GIT_DIR`, `GIT_WORK_TREE` and `GIT_INDEX_FILE`.
///
/// Pathspecs are always literal (`GIT_LITERAL_PATHSPECS=1`): a file named
/// `x*` or `[ab].txt` only ever means that file, so discarding or
/// cleaning it can never touch its neighbours. `git stash` is the one
/// exception: with `--include-untracked` it cleans through a `:/` magic
/// pathspec that literal mode breaks (the files would stay behind), so it
/// gets `GIT_NOGLOB_PATHSPECS=1` instead (globs off, magic on).
#[derive(Debug, Clone, Default)]
pub struct LocalRunner {
    program: Option<OsString>,
    config: Vec<String>,
    env: Vec<(OsString, OsString)>,
}

impl LocalRunner {
    /// A runner with the default environment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses another executable instead of `git` (tests, custom builds).
    pub fn with_program(mut self, program: &str) -> Self {
        self.program = Some(program.into());
        self
    }

    /// Adds `-c key=value` to every command (for example `user.name=T`).
    pub fn with_config(mut self, key_value: &str) -> Self {
        self.config.push(key_value.to_string());
        self
    }

    /// Sets an extra environment variable for every command.
    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(self.program.as_deref().unwrap_or("git".as_ref()));
        cmd.arg("--no-pager").args(["-c", "core.quotepath=false"]);
        // The panel runs git by itself in whatever folder the terminal is
        // in: a repository's own config must not get to run a program
        // (`core.fsmonitor` is a command that `git status` executes).
        cmd.args(["-c", "core.fsmonitor=false"]);
        for kv in &self.config {
            cmd.args(["-c", kv]);
        }
        cmd.args(args).current_dir(cwd);
        for var in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            cmd.env_remove(var);
        }
        let pathspecs = if subcommand(args) == Some("stash") {
            "GIT_NOGLOB_PATHSPECS"
        } else {
            "GIT_LITERAL_PATHSPECS"
        };
        cmd.env(pathspecs, "1");
        cmd.env("GIT_OPTIONAL_LOCKS", "0")
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_PAGER", "cat")
            .env("GIT_EDITOR", "true");
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        cmd
    }
}

/// The git subcommand in `args`, skipping leading `-c key=value` pairs.
fn subcommand<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if *arg == "-c" {
            rest.next();
        } else {
            return Some(arg);
        }
    }
    None
}

impl GitRunner for LocalRunner {
    fn run(&self, cwd: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<GitOutput, GitError> {
        if !cwd.is_dir() {
            return Err(GitError::NotARepository(cwd.display().to_string()));
        }
        let mut cmd = self.command(cwd, args);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => GitError::GitMissing,
            _ => GitError::Io(e),
        })?;
        // Feed stdin from a thread so a big patch cannot deadlock on a
        // full stdout pipe.
        let writer = match (stdin, child.stdin.take()) {
            (Some(data), Some(mut pipe)) => {
                let data = data.to_vec();
                Some(std::thread::spawn(move || pipe.write_all(&data)))
            }
            _ => None,
        };
        let out = child.wait_with_output()?;
        if let Some(handle) = writer {
            // A broken pipe just means git exited before reading it all.
            let _ = handle.join();
        }
        Ok(GitOutput {
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status.code().unwrap_or(-1),
        })
    }
}

/// Handle to an operation running on a worker thread (fetch, push...).
///
/// The UI thread polls [`try_take`](Self::try_take) and never blocks.
#[derive(Debug)]
pub struct GitTask<T> {
    rx: mpsc::Receiver<Result<T, GitError>>,
    done: bool,
}

impl<T: Send + 'static> GitTask<T> {
    /// Runs `job` on a new thread.
    pub fn spawn(job: impl FnOnce() -> Result<T, GitError> + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // The receiver may be gone if the caller dropped the handle.
            let _ = tx.send(job());
        });
        Self { rx, done: false }
    }

    /// The result if the job finished; `None` while running (and after the
    /// result was already taken).
    pub fn try_take(&mut self) -> Option<Result<T, GitError>> {
        if self.done {
            return None;
        }
        match self.rx.try_recv() {
            Ok(result) => {
                self.done = true;
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.done = true;
                Some(Err(worker_lost()))
            }
        }
    }

    /// Blocks until the job finishes.
    pub fn wait(self) -> Result<T, GitError> {
        self.rx.recv().unwrap_or_else(|_| Err(worker_lost()))
    }
}

fn worker_lost() -> GitError {
    GitError::Io(std::io::Error::other(
        "git worker thread ended without a result",
    ))
}
