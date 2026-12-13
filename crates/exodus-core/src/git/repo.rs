//! [`Repo`]: a runner bound to one repository root.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::error::{GitError, classify};
use super::runner::{GitOutput, GitRunner, GitTask};

/// A repository, reached through a [`GitRunner`]. Cheap to clone.
#[derive(Clone)]
pub struct Repo {
    runner: Arc<dyn GitRunner>,
    root: PathBuf,
}

impl std::fmt::Debug for Repo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Repo").field("root", &self.root).finish()
    }
}

impl Repo {
    /// Opens the repository containing `path` (the top level is used).
    pub fn open(runner: Arc<dyn GitRunner>, path: impl AsRef<Path>) -> Result<Self, GitError> {
        let path = path.as_ref();
        let probe = Self {
            runner,
            root: path.to_path_buf(),
        };
        let out = probe.run(&["rev-parse", "--show-toplevel"])?;
        let top = out.stdout_string();
        let root = PathBuf::from(top.trim_end_matches('\n'));
        Ok(Self {
            runner: probe.runner,
            root,
        })
    }

    /// The repository top level.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Runs git and returns the output whatever the exit code.
    pub fn run_raw(&self, args: &[&str], stdin: Option<&[u8]>) -> Result<GitOutput, GitError> {
        self.runner.run(&self.root, args, stdin)
    }

    /// Runs git and maps a non-zero exit to a typed error.
    pub fn run(&self, args: &[&str]) -> Result<GitOutput, GitError> {
        self.run_checked(args, None)
    }

    /// Like [`run`](Self::run) with data on stdin.
    pub fn run_stdin(&self, args: &[&str], stdin: &[u8]) -> Result<GitOutput, GitError> {
        self.run_checked(args, Some(stdin))
    }

    fn run_checked(&self, args: &[&str], stdin: Option<&[u8]>) -> Result<GitOutput, GitError> {
        let out = self.run_raw(args, stdin)?;
        if out.success() {
            Ok(out)
        } else {
            Err(classify(args, &out))
        }
    }

    /// Runs `job` on a worker thread with its own handle to this repo.
    ///
    /// Use it for slow operations: `repo.spawn(|r| r.push(&opts))`.
    pub fn spawn<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Repo) -> Result<T, GitError> + Send + 'static,
    ) -> GitTask<T> {
        let repo = self.clone();
        GitTask::spawn(move || job(&repo))
    }
}
