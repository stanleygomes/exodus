//! What `.gitignore` hides (the Files tab dims it) and the folders it
//! does not (the Git tab watches them).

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

    /// Folders worth watching, relative to the root (`""` is the root):
    /// every folder holding a tracked file plus every untracked folder
    /// that is not ignored, so `target/` and `node_modules/` stay out.
    /// Sorted, without repeats.
    pub fn folders(&self) -> Result<Vec<String>, GitError> {
        let args = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--directory",
        ];
        let out = self.run(&args)?.stdout_string();
        let mut dirs = std::collections::BTreeSet::from([String::new()]);
        for raw in out.split('\0').filter(|s| !s.is_empty()) {
            let entry = raw.trim_end_matches('/');
            // The entry itself when it is a folder (it ends in `/`), then
            // each parent until one is already known.
            if raw.ends_with('/') {
                dirs.insert(entry.to_owned());
            }
            let mut at = entry.len();
            while let Some(i) = entry[..at].rfind('/') {
                if !dirs.insert(entry[..i].to_owned()) {
                    break;
                }
                at = i;
            }
        }
        Ok(dirs.into_iter().collect())
    }
}
