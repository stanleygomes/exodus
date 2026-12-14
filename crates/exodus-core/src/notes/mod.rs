//! Global notes: Markdown files in one folder (`~/.config/exodus/notes/`).
//!
//! The root is injected, so tests use temporary folders. Pieces:
//!
//! - [`NoteStore`]: list, create, rename, delete, search and atomic writes.
//! - [`NoteSession`]: one open note with debounced autosave, detection of
//!   external edits (ignoring the echo of our own save) and conflict state.
//! - [`Clock`]: injectable time source for the autosave debounce.
//!
//! Delete moves the file to `<root>/.trash/` (not the freedesktop trash):
//! it stays on the same filesystem as the notes, so the move is an atomic
//! rename, it needs no `.trashinfo` bookkeeping and it travels with the
//! config backup. Hidden entries are never listed as notes.

mod clock;
mod name;
mod session;
mod store;

pub use clock::{Clock, ManualClock, SystemClock};
pub use session::{AUTOSAVE_DELAY, External, NoteSession, Resolution, SaveOutcome};
pub use store::{NoteStore, NoteSummary, title_of};

use std::io;

/// Errors from note operations.
#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    /// Filesystem failure.
    #[error("disk error in notes: {0}")]
    Io(#[from] io::Error),
    /// The id or title cannot name a note file.
    #[error("invalid note name: {0:?}")]
    InvalidName(String),
    /// No note with this id.
    #[error("note not found: {0}")]
    NotFound(String),
    /// Another note already has this name.
    #[error("a note named {0:?} already exists")]
    AlreadyExists(String),
    /// The note changed on disk and there are unsaved local edits.
    #[error("the note changed on disk and there are unsaved edits")]
    Conflict,
}
