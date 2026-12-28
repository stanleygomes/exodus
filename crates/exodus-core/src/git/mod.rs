//! Git engine for the Source Control panel, without any UI.
//!
//! It drives the real `git` CLI (porcelain v2, `-z`, hooks and credentials
//! behave exactly as in the user's terminal) behind a [`GitRunner`]. The
//! local runner spawns a process; a remote one (a hidden Rex block on the
//! terminal's machine) can implement the same trait later.
//!
//! Start with [`Repo::open`]. Everything is a blocking call on [`Repo`];
//! slow ones (fetch, pull, push) must not run on the UI thread: wrap them
//! with [`Repo::spawn`] and poll the returned [`GitTask`].
//!
//! | Area | Entry points |
//! | --- | --- |
//! | Status | [`Repo::status`] |
//! | Diff | [`Repo::diff_unstaged`], [`Repo::diff_staged`], [`SideBySide`] |
//! | Stage / discard | [`Repo::apply_selection`], [`Repo::stage_paths`] |
//! | Commit | [`Repo::commit`], [`check_message`] |
//! | Sync | [`Repo::fetch`], [`Repo::pull`], [`Repo::push`] |
//! | Branches | [`Repo::branches`], [`Repo::switch_branch`] |
//! | Stash | [`Repo::stashes`], [`Repo::stash_push`] |
//! | History | [`Repo::log_page`], [`GraphState`] |
//! | Conflicts | [`Repo::read_conflicts`], [`Repo::mark_resolved`] |
//!
//! Safety rules every command follows:
//!
//! - Paths are literal (`GIT_LITERAL_PATHSPECS=1`): `x*` or `[ab].txt`
//!   never match other files. Path lists go on stdin
//!   (`--pathspec-from-file`), so any number fits.
//! - Diffs that feed patches pin the format against the user's config
//!   (`a/` `b/` prefixes, no textconv, no external tool, no color) and are
//!   parsed from bytes: text that is not UTF-8 is kept exact in
//!   [`DiffLine::raw`] and written back unchanged.
//! - Parts of binary, renamed, new or deleted files are refused with
//!   [`GitError::WholeFileOnly`].
//! - Stash actions name the stash by hash too; a moved stash is found by
//!   it, a vanished one is [`GitError::Stale`].
//! - [`Repo::status`] follows `status.showUntrackedFiles` (unset = one by
//!   one) and flags hidden untracked files in
//!   [`Status::untracked_hidden`].

mod blame;
mod branch;
mod commit;
mod compare;
mod conflict;
mod diff;
mod diff_parse;
mod error;
mod graph;
mod ignored;
mod log;
mod patch;
mod repo;
mod runner;
mod side_by_side;
mod stage;
mod stash;
mod status;
mod sync;

pub use blame::BlameLine;
pub use branch::Branch;
pub use commit::{MESSAGE_LIMIT, MessageReport, check_message, line_fits, line_length};
pub use compare::{CompareSide, compare};
pub use conflict::{ConflictFile, ConflictRegion, Resolution, Segment};
pub use diff::{DiffLine, FileDiff, FileState, Hunk, LineKind, parse_diff};
pub use diff_parse::parse_diff_bytes;
pub use error::{GitError, classify};
pub use graph::{EdgeKind, GraphEdge, GraphRow, GraphState};
pub use log::{Commit, GraphCommit, LogCursor};
pub use patch::{PatchAction, build_patch};
pub use repo::Repo;
pub use runner::{GitOutput, GitRunner, GitTask, LocalRunner};
pub use side_by_side::{Cell, SideBySide, SideRow};
pub use stash::StashEntry;
pub use status::{
    BranchInfo, ChangeKind, ConflictEntry, ConflictKind, FileChange, Status, parse_status,
};
pub use sync::{InProgress, PullMode, SyncState};
