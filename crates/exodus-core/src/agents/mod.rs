//! Agent state, attention, notifications and run history.
//!
//! The app feeds Rex block events into an [`AgentTracker`] (OSC 7501
//! `program_status_changed`/`removed`, `bell`, `desktop_notification`, plus
//! focus and window activity). The tracker is a pure state machine with an
//! injectable [`Clock`]. Each call returns an [`Update`]: the notification to
//! show (if any) and the history events to record. History goes to SQLite
//! through a [`HistoryWriter`] (channel plus thread, batched), off the hot
//! path; [`HistoryStore`] answers "running now" and "recent".
//!
//! Only the root status record (empty id) drives the tab state; sub-task
//! records (Claude Code sends some with ids) are ignored.

mod clock;
mod history;
mod tracker;
mod types;
mod writer;

pub use clock::{Clock, ManualClock, SystemClock};
pub use history::{HistoryError, HistoryStore, default_history_path};
pub use tracker::{AgentTracker, TabView};
pub use types::{
    Attention, BlockKind, HistoryEvent, Notification, NotifyKind, Phase, Run, StatusReport, TabKey,
    Update,
};
pub use writer::HistoryWriter;

#[cfg(test)]
mod tests_history;
#[cfg(test)]
mod tests_tracker;
