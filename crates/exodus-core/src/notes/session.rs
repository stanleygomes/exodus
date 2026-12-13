//! One open note: debounced autosave, external reload and conflict state.
//!
//! No threads and no file watcher here: the app calls [`NoteSession::edit`]
//! on every keystroke, [`NoteSession::tick`] from a timer, and
//! [`NoteSession::check_external`] when the watcher reports the file. Our own
//! save is not an external change because we compare against the content we
//! last wrote or read, not against timestamps.

use std::fs;
use std::io;
use std::time::Duration;

use super::NoteError;
use super::clock::Clock;
use super::store::{NoteStore, atomic_write};

/// Debounce between the last keystroke and the save (DESIGN.md: ~500 ms).
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

/// What [`NoteSession::tick`] or [`NoteSession::flush`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Nothing to save.
    Idle,
    /// There are edits but the debounce has not elapsed yet.
    Waiting,
    /// The note was written to disk.
    Saved,
    /// Not written: the file changed on disk and there are unsaved edits.
    Conflict,
}

/// Result of [`NoteSession::check_external`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum External {
    /// Disk matches what we know (including the echo of our own save).
    Unchanged,
    /// Changed on disk with no local edits: the session now holds this text.
    Reloaded(String),
    /// Changed on disk while there are unsaved edits: nothing was overwritten.
    Conflict {
        /// What is on disk now.
        disk: String,
    },
    /// The file disappeared; local content is kept.
    Removed,
}

/// How to settle a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Overwrite the disk with the local edits.
    KeepMine,
    /// Drop the local edits and take what is on disk.
    UseDisk,
}

/// An open note with autosave.
#[derive(Debug)]
pub struct NoteSession<C: Clock> {
    store: NoteStore,
    id: String,
    clock: C,
    delay: Duration,
    content: String,
    saved: String,
    due: Option<Duration>,
    conflict: bool,
}

impl<C: Clock> NoteSession<C> {
    /// Opens note `id`, reading its current content.
    pub fn open(store: NoteStore, id: &str, clock: C) -> Result<Self, NoteError> {
        let content = store.read(id)?;
        Ok(Self {
            store,
            id: id.to_owned(),
            clock,
            delay: AUTOSAVE_DELAY,
            saved: content.clone(),
            content,
            due: None,
            conflict: false,
        })
    }

    /// Changes the debounce (default [`AUTOSAVE_DELAY`]).
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Id of the note.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Current text, including unsaved edits.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// True if the text differs from what is on disk.
    pub fn is_dirty(&self) -> bool {
        self.content != self.saved
    }

    /// True while an external change clashes with local edits.
    pub fn has_conflict(&self) -> bool {
        self.conflict
    }

    /// Records an edit and restarts the debounce.
    pub fn edit(&mut self, text: impl Into<String>) {
        self.content = text.into();
        self.due = self.is_dirty().then(|| self.clock.now() + self.delay);
    }

    /// Saves if there are edits and the debounce elapsed. Call from a timer.
    pub fn tick(&mut self) -> Result<SaveOutcome, NoteError> {
        match self.due {
            _ if !self.is_dirty() => Ok(SaveOutcome::Idle),
            _ if self.conflict => Ok(SaveOutcome::Conflict),
            Some(due) if self.clock.now() < due => Ok(SaveOutcome::Waiting),
            _ => self.save(),
        }
    }

    /// Saves now, ignoring the debounce (closing the note or the app).
    pub fn flush(&mut self) -> Result<SaveOutcome, NoteError> {
        match () {
            () if !self.is_dirty() => Ok(SaveOutcome::Idle),
            () if self.conflict => Ok(SaveOutcome::Conflict),
            () => self.save(),
        }
    }

    /// Compares the disk with what we know; call when the watcher fires.
    pub fn check_external(&mut self) -> Result<External, NoteError> {
        let disk = match self.read_disk()? {
            Some(disk) => disk,
            None => return Ok(External::Removed),
        };
        if disk == self.saved {
            return Ok(External::Unchanged);
        }
        if self.is_dirty() {
            self.conflict = true;
            return Ok(External::Conflict { disk });
        }
        self.content.clone_from(&disk);
        self.saved = disk.clone();
        Ok(External::Reloaded(disk))
    }

    /// Settles a conflict.
    pub fn resolve(&mut self, how: Resolution) -> Result<(), NoteError> {
        match how {
            Resolution::KeepMine => {
                self.conflict = false;
                self.write_now()
            }
            Resolution::UseDisk => {
                let disk = self.read_disk()?.unwrap_or_default();
                self.content.clone_from(&disk);
                self.saved = disk;
                self.conflict = false;
                self.due = None;
                Ok(())
            }
        }
    }

    fn save(&mut self) -> Result<SaveOutcome, NoteError> {
        if let Some(disk) = self.read_disk()?
            && disk != self.saved
            && !self.conflict
        {
            self.conflict = true;
            return Ok(SaveOutcome::Conflict);
        }
        self.write_now()?;
        Ok(SaveOutcome::Saved)
    }

    fn write_now(&mut self) -> Result<(), NoteError> {
        atomic_write(&self.store.path(&self.id)?, &self.content)?;
        self.saved.clone_from(&self.content);
        self.due = None;
        Ok(())
    }

    fn read_disk(&self) -> Result<Option<String>, NoteError> {
        match fs::read_to_string(self.store.path(&self.id)?) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}
