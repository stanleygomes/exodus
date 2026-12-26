//! Events sent by terminal blocks (`block_event` with creator
//! `com.superlogical.terminal`). Shapes come from `block_creator.list`.

use serde::Deserialize;
use serde_json::Value;

/// Creator name of terminal blocks.
pub const TERMINAL_CREATOR: &str = "com.superlogical.terminal";

/// A block event. Unknown names (and other creators) become `Unknown`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum BlockEvent {
    /// The program rang the bell (BEL).
    Bell {},
    /// OSC 9 (body only) or OSC 777 notification.
    DesktopNotification(DesktopNotification),
    /// An OSC 7501 status report created or replaced a record.
    ProgramStatusChanged(Box<ProgramStatusChanged>),
    /// Status records were removed.
    ProgramStatusRemoved(ProgramStatusRemoved),
    /// The foreground process changed.
    ProcessChanged(Box<ProcessChanged>),
    /// The working directory changed (OSC 7 or similar).
    PwdChanged(PwdChanged),
    /// The window title changed.
    TitleChanged(TitleChanged),
    /// OSC 9;4 progress report.
    ProgressReport(ProgressReport),
    /// The PTY size changed.
    SizeChanged(SizeChanged),
    /// The terminal's program exited.
    ChildExited(ChildExited),
    /// The listening TCP ports changed (the whole new list).
    PortsChanged(Box<super::ports::TerminalPorts>),
    /// An event this client doesn't type (yet).
    #[serde(skip)]
    Unknown {
        /// Event name.
        name: String,
        /// Raw `payload` (null when absent).
        raw: Value,
    },
}

impl BlockEvent {
    /// Parses an event by name; never fails (falls back to `Unknown`).
    pub fn parse(creator: Option<&str>, name: &str, payload: Option<&Value>) -> Self {
        let raw = payload.cloned().unwrap_or(Value::Null);
        if creator.is_some_and(|c| c != TERMINAL_CREATOR) {
            return Self::Unknown {
                name: name.to_owned(),
                raw,
            };
        }
        let content = if raw.is_null() {
            Value::Object(Default::default())
        } else {
            raw.clone()
        };
        let tagged = serde_json::json!({ "type": name, "payload": content });
        serde_json::from_value(tagged).unwrap_or_else(|_| Self::Unknown {
            name: name.to_owned(),
            raw,
        })
    }
}

/// Fields of `desktop_notification`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DesktopNotification {
    /// Title; empty for OSC 9.
    #[serde(default)]
    pub title: String,
    /// Body text.
    #[serde(default)]
    pub body: String,
}

/// Fields of `program_status_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgramStatusChanged {
    /// Record ID; empty string for the root record.
    #[serde(default)]
    pub id: String,
    /// The whole new record.
    pub record: ProgramStatusRecord,
    /// Why it changed (today always `report`).
    #[serde(default)]
    pub reason: String,
}

/// One OSC 7501 status record (also returned by `program_status`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ProgramStatusRecord {
    /// Record ID (absent for the root record).
    pub id: Option<String>,
    /// `idle`, `working`, `done`, `blocked`, `error`; unknown means idle.
    pub state: String,
    /// What a blocked program waits for: `permission`, `question`, `auth`.
    pub kind: Option<String>,
    /// Percentage 0..=100, for working/blocked records.
    pub progress: Option<u8>,
    /// Program name as reported.
    pub app: Option<String>,
    /// App of this record or nearest parent.
    pub effective_app: Option<String>,
    /// Short label (plain text).
    pub title: Option<String>,
    /// One-line status message (plain text).
    pub msg: Option<String>,
    /// Server time of the report (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// Foreground process when the report arrived.
    pub owner: Option<ProcessRef>,
}

/// Process identified by pid and name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcessRef {
    /// Process ID.
    pub pid: u32,
    /// Process name.
    #[serde(default)]
    pub name: String,
}

/// Fields of `program_status_removed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgramStatusRemoved {
    /// Removed record IDs; root is the empty string.
    pub ids: Vec<String>,
    /// `clear`, `child_exited`, ...
    #[serde(default)]
    pub reason: String,
}

/// Fields of `process_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcessChanged {
    /// Counter of these events, from 1.
    #[serde(default)]
    pub generation: u64,
    /// Foreground process, if any.
    pub foreground: Option<ProcessInfo>,
    /// Ancestors of the foreground process.
    #[serde(default)]
    pub ancestors: Option<Vec<ProcessInfo>>,
}

/// A process as the terminal reports it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcessInfo {
    /// Process ID.
    pub pid: u32,
    /// User ID.
    #[serde(default)]
    pub user_id: u32,
    /// Account name.
    pub user: Option<String>,
    /// Executable file name (Linux may cut it to 15 bytes).
    #[serde(default)]
    pub name: String,
    /// Resolved executable path.
    pub path: Option<String>,
    /// Path the program was started through.
    pub invoked_path: Option<String>,
    /// First argument as the process shows it.
    pub argv0: Option<String>,
    /// Script run by an interpreter (node, python...).
    pub script: Option<String>,
    /// Working directory.
    pub cwd: Option<String>,
}

impl ProcessInfo {
    /// Best label: first of `script`, `argv0`, `name` (as the API advises).
    pub fn label(&self) -> &str {
        self.script
            .as_deref()
            .or(self.argv0.as_deref())
            .unwrap_or(&self.name)
    }
}

/// Fields of `pwd_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PwdChanged {
    /// `file://host/path` URL (OSC 7) or a plain path.
    pub pwd: String,
    /// Process that reported it.
    pub owner: Option<ProcessRef>,
}

/// Fields of `title_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TitleChanged {
    /// New title.
    #[serde(default)]
    pub title: String,
    /// Process that set it.
    pub owner: Option<ProcessRef>,
}

/// Fields of `progress_report`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgressReport {
    /// `set`, `indeterminate`, `remove`, `error`, `pause`...
    pub state: String,
    /// Percentage, when known.
    pub progress: Option<u8>,
}

/// Fields of `size_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SizeChanged {
    /// Columns.
    pub columns: u16,
    /// Rows.
    pub rows: u16,
    /// Cell width in pixels (0 unknown).
    #[serde(default)]
    pub cell_width_px: u16,
    /// Cell height in pixels (0 unknown).
    #[serde(default)]
    pub cell_height_px: u16,
}

/// Fields of `child_exited`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChildExited {
    /// Exit code, -1 when killed by a signal.
    pub exit_code: i32,
    /// Failure text, absent on success.
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bell_without_payload() {
        assert_eq!(BlockEvent::parse(None, "bell", None), BlockEvent::Bell {});
    }

    #[test]
    fn other_creator_is_unknown() {
        let e = BlockEvent::parse(Some("com.superlogical.onboarding"), "bell", None);
        assert!(matches!(e, BlockEvent::Unknown { .. }));
    }

    #[test]
    fn malformed_known_event_is_unknown() {
        let p = json!({"columns": "wide"});
        let e = BlockEvent::parse(Some(TERMINAL_CREATOR), "size_changed", Some(&p));
        assert!(matches!(e, BlockEvent::Unknown { name, .. } if name == "size_changed"));
    }
}
