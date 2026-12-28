//! What `.gitignore` hides: the Files tab dims it.

use super::error::GitError;
use super::repo::Repo;

impl Repo {
    /// Ignored paths relative to the root. A whole ignored folder comes
    /// once, ending in `/` (`target/`), without what is inside it.
    pub fn ignored(&self) -> Result<Vec<String>, GitError> {
        let args = [
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ];
        let out = self.run(&args)?.stdout_string();
        Ok(out
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect())
    }
}
