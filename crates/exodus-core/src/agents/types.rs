//! Plain data types of the agent tracker.

/// Identifies one tab (window) of a session on a host.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabKey {
    /// Host id.
    pub host: String,
    /// Session id.
    pub session: String,
    /// Tab (window) id.
    pub tab: String,
}

impl TabKey {
    /// Builds a key from its three ids.
    pub fn new(host: &str, session: &str, tab: &str) -> Self {
        Self {
            host: host.into(),
            session: session.into(),
            tab: tab.into(),
        }
    }
}

/// State of an agent as OSC 7501 reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing going on (also: no record).
    #[default]
    Idle,
    /// Working.
    Working,
    /// Waiting for the user.
    Blocked,
    /// Finished.
    Done,
    /// Failed.
    Error,
}

impl Phase {
    /// Parses the OSC 7501 `state`; unknown means idle.
    pub fn parse(s: &str) -> Self {
        match s {
            "working" => Self::Working,
            "blocked" => Self::Blocked,
            "done" => Self::Done,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }

    /// Name stored in the history.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Error => "error",
        }
    }

    /// True while a run is in progress.
    pub fn is_running(self) -> bool {
        matches!(self, Self::Working | Self::Blocked)
    }
}

/// What a blocked program waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// Permission to do something.
    Permission,
    /// An answer to a question.
    Question,
    /// A login.
    Auth,
    /// Unknown or missing kind.
    Other,
}

impl BlockKind {
    /// Parses the OSC 7501 `kind`.
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("permission") => Self::Permission,
            Some("question") => Self::Question,
            Some("auth") => Self::Auth,
            _ => Self::Other,
        }
    }
}

/// The fields of a `program_status` record the tracker uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusReport {
    /// Record id; empty for the root record.
    pub id: String,
    /// `idle`, `working`, `blocked`, `done` or `error`.
    pub state: String,
    /// `permission`, `question` or `auth` for blocked records.
    pub kind: Option<String>,
    /// Program that reported it.
    pub app: Option<String>,
    /// One-line message.
    pub msg: Option<String>,
}

/// One execution of an agent in a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Tab where it ran.
    pub key: TabKey,
    /// Agent or program name.
    pub app: Option<String>,
    /// Start, Unix ms.
    pub started_ms: i64,
    /// End, Unix ms; `None` while running.
    pub ended_ms: Option<i64>,
    /// Final state (or the current one while running).
    pub state: Phase,
    /// Last message.
    pub msg: Option<String>,
    /// Folder of the tab when the run started, if known.
    pub cwd: Option<String>,
}

impl Run {
    /// Duration in ms; `None` while running.
    pub fn duration_ms(&self) -> Option<i64> {
        self.ended_ms.map(|e| (e - self.started_ms).max(0))
    }
}

/// A change the history must record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryEvent {
    /// A run started.
    Started(Run),
    /// A run ended (or its data changed).
    Finished(Run),
    /// A run found already in progress when the app opened (or after a
    /// reconnect). If the last session of the app left an open run of
    /// the same agent in that tab, the history continues that row
    /// instead of starting a new one.
    Resumed(Run),
}

impl HistoryEvent {
    /// The run the event is about.
    pub fn run(&self) -> &Run {
        match self {
            Self::Started(run) | Self::Finished(run) | Self::Resumed(run) => run,
        }
    }
}

/// Why a notification fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyKind {
    /// Agent blocked.
    Blocked(BlockKind),
    /// Agent finished.
    Done,
    /// Agent failed.
    Error,
    /// Terminal bell.
    Bell,
    /// OSC 9 or OSC 777 notification.
    Desktop,
}

/// A native notification to show. Clicking it should focus `key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Tab to focus on click.
    pub key: TabKey,
    /// Reason.
    pub kind: NotifyKind,
    /// Title (the app name, or the one the program sent).
    pub title: String,
    /// Body text (may be empty).
    pub body: String,
}

/// What a tab asks of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    /// Nothing.
    None,
    /// Blocked: needs you.
    Blocked,
    /// Failed.
    Error,
    /// Finished and not seen yet.
    DoneUnseen,
}

/// Result of feeding an event to the tracker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Update {
    /// Notification to show, if any.
    pub notification: Option<Notification>,
    /// Events for the history, in order.
    pub history: Vec<HistoryEvent>,
}
