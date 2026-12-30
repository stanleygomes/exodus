//! Input requests and `com.superlogical.terminal.*` block methods.

use std::future::Future;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Control;
use super::session::{DataTicket, TERMINAL_DATA_REF, TERMINAL_SUBPROTOCOL};
use crate::error::Result;
use crate::event::block::{ProcessInfo, ProcessRef, ProgramStatusRecord};
use crate::ids::{BlockId, SessionId};

const TERMINAL: &str = "com.superlogical.terminal";

/// A key event for `client.key` (the server encodes it per terminal mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyInput {
    /// W3C `code` in snake_case, such as `key_a`, `enter`, `arrow_up`.
    pub key: String,
    /// Held modifiers joined by `+` in the order shift, ctrl, alt, super.
    pub mods: String,
    /// Modifiers the layout used to make `text`.
    pub consumed_mods: String,
    /// Text the key typed (empty for arrows, modifiers...).
    pub text: String,
    /// Code point without shift (0 if none); bindings match on it.
    pub unshifted_codepoint: u32,
    /// True during an unfinished composition (dead key, IME).
    pub composing: bool,
    /// `press`, `repeat` or `release`.
    pub action: String,
}

impl KeyInput {
    /// A plain key press that types `text`.
    pub fn press(key: &str, text: &str) -> Self {
        Self {
            key: key.to_owned(),
            mods: String::new(),
            consumed_mods: String::new(),
            text: text.to_owned(),
            unshifted_codepoint: text.chars().next().map_or(0, u32::from),
            composing: false,
            action: "press".to_owned(),
        }
    }
}

/// Terminal colors for `set_theme` (`#RRGGBB`; empty = built-in).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ThemeColors {
    /// Default text color.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub foreground: String,
    /// Default background color.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub background: String,
    /// Cursor color.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cursor: String,
    /// Palette changes as `index=#RRGGBB`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    /// `light`, `dark` or empty (decide from background).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
}

/// Result of `terminal.process`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProcessState {
    /// How the program exited; `None` while running.
    pub last_exit: Option<crate::event::block::ChildExited>,
    /// Process the terminal started (usually the shell).
    pub child: Option<ProcessInfo>,
    /// Foreground process.
    pub foreground: Option<ProcessInfo>,
    /// Processes between foreground and child, nearest first.
    #[serde(default, deserialize_with = "super::session::null_vec")]
    pub ancestors: Vec<ProcessInfo>,
    /// Home directory of the program.
    pub home: Option<String>,
}

/// Result of `terminal.pwd`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pwd {
    /// `file://` URL or plain path; `None` if nothing reported.
    pub pwd: Option<String>,
    /// Process that reported it.
    pub owner: Option<ProcessRef>,
}

/// Result of `terminal.title`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Title {
    /// Title; empty when unset.
    #[serde(default)]
    pub title: String,
    /// Process that set it.
    pub owner: Option<ProcessRef>,
}

/// Result of `terminal.list_dir`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DirListing {
    /// Absolute path listed.
    #[serde(default)]
    pub path: String,
    /// Home directory of the terminal's program.
    #[serde(default)]
    pub home: String,
    /// `ok`, `missing`, `not_dir`, `denied`.
    #[serde(default)]
    pub status: String,
    /// Entries (unsorted, hidden included).
    #[serde(default, deserialize_with = "super::session::null_vec")]
    pub entries: Vec<DirEntry>,
    /// True if the listing was cut.
    #[serde(default)]
    pub truncated: bool,
}

/// One entry of [`DirListing`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DirEntry {
    /// Name inside the directory.
    pub name: String,
    /// Symbolic link.
    #[serde(default)]
    pub symlink: bool,
    /// Not a directory (only when files were asked for).
    #[serde(default)]
    pub file: bool,
}

#[derive(Deserialize)]
struct Records {
    #[serde(default, deserialize_with = "super::session::null_vec")]
    records: Vec<ProgramStatusRecord>,
}

#[derive(Deserialize)]
struct Handled {
    #[serde(default)]
    handled: bool,
}

impl Control {
    /// `client.key`; `block` `None` = focused block. Resolves to `handled`.
    pub fn key(
        &self,
        session: &SessionId,
        block: Option<&BlockId>,
        key: &KeyInput,
    ) -> impl Future<Output = Result<bool>> + Send + use<> {
        let mut p = json!({ "session_id": session, "key": key });
        if let Some(b) = block {
            p["block_id"] = json!(b);
        }
        let fut = self.call::<Handled>("client.key", p);
        async move { Ok(fut.await?.handled) }
    }

    /// `block.event` with any event object (`{type, payload}`).
    pub fn block_event(
        &self,
        session: &SessionId,
        block: &BlockId,
        event: Value,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let p = json!({ "session_id": session, "block_id": block, "event": event });
        let fut = self.request("block.event", p);
        async move { fut.await.map(|_| ()) }
    }

    /// Pastes text (`block.event` of type `paste`; bracketed paste is applied).
    pub fn paste(
        &self,
        session: &SessionId,
        block: &BlockId,
        text: &str,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        self.block_event(
            session,
            block,
            json!({ "type": "paste", "payload": { "text": text } }),
        )
    }

    /// `data.connect` for a terminal stream ticket.
    pub fn data_connect(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<DataTicket>> + Send + use<> {
        let p = json!({
            "session_id": session,
            "block_id": block,
            "data_ref_id": TERMINAL_DATA_REF,
            "subprotocol": TERMINAL_SUBPROTOCOL,
        });
        self.call("data.connect", p)
    }

    /// Calls any block method `<creator>.<name>` with `args`.
    pub fn block_method(
        &self,
        session: &SessionId,
        block: &BlockId,
        method: &str,
        args: Value,
    ) -> impl Future<Output = Result<Value>> + Send + use<> {
        let args = if args.is_null() { json!({}) } else { args };
        let p = json!({ "session_id": session, "block_id": block, "args": args });
        self.call(method, p)
    }

    fn terminal(
        &self,
        session: &SessionId,
        block: &BlockId,
        name: &str,
        args: Value,
    ) -> impl Future<Output = Result<Value>> + Send + use<> {
        self.block_method(session, block, &format!("{TERMINAL}.{name}"), args)
    }

    /// `terminal.write`: raw bytes to the PTY (no key encoding).
    pub fn write(
        &self,
        session: &SessionId,
        block: &BlockId,
        data: &str,
    ) -> impl Future<Output = Result<Value>> + Send + use<> {
        self.terminal(session, block, "write", json!({ "data": data }))
    }

    /// `terminal.resize`; applies now if this client owns the block (or nobody does).
    pub fn resize(
        &self,
        session: &SessionId,
        block: &BlockId,
        cols: u16,
        rows: u16,
        cell_px: Option<(u16, u16)>,
    ) -> impl Future<Output = Result<Value>> + Send + use<> {
        let mut args = json!({ "columns": cols, "rows": rows });
        if let Some((w, h)) = cell_px {
            args["cell_width_px"] = json!(w);
            args["cell_height_px"] = json!(h);
        }
        self.terminal(session, block, "resize", args)
    }

    /// `terminal.set_theme` (applies if owner, like resize).
    pub fn set_theme(
        &self,
        session: &SessionId,
        block: &BlockId,
        theme: &ThemeColors,
    ) -> impl Future<Output = Result<Value>> + Send + use<> {
        self.terminal(session, block, "set_theme", json!(theme))
    }

    /// `terminal.process`.
    pub fn process(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<ProcessState>> + Send + use<> {
        decode(self.terminal(session, block, "process", Value::Null))
    }

    /// `terminal.pwd`.
    pub fn pwd(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<Pwd>> + Send + use<> {
        decode(self.terminal(session, block, "pwd", Value::Null))
    }

    /// `terminal.title`.
    pub fn title(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<Title>> + Send + use<> {
        decode(self.terminal(session, block, "title", Value::Null))
    }

    /// `terminal.program_status`: every OSC 7501 record.
    pub fn program_status(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<Vec<ProgramStatusRecord>>> + Send + use<> {
        let fut =
            decode::<Records, _>(self.terminal(session, block, "program_status", Value::Null));
        async move { Ok(fut.await?.records) }
    }

    /// `terminal.list_dir` (`path` empty = cwd of the foreground process).
    pub fn list_dir(
        &self,
        session: &SessionId,
        block: &BlockId,
        path: &str,
        files: bool,
    ) -> impl Future<Output = Result<DirListing>> + Send + use<> {
        let args = json!({ "path": path, "files": files });
        decode(self.terminal(session, block, "list_dir", args))
    }

    /// `terminal.list_dir` of the entries (files too) whose name starts
    /// with `prefix`, ignoring case: finds one name in a folder too big
    /// to list whole (`/usr/bin`).
    pub fn list_dir_prefix(
        &self,
        session: &SessionId,
        block: &BlockId,
        path: &str,
        prefix: &str,
    ) -> impl Future<Output = Result<DirListing>> + Send + use<> {
        let args = json!({ "path": path, "files": true, "prefix": prefix });
        decode(self.terminal(session, block, "list_dir", args))
    }
}

async fn decode<T, F>(fut: F) -> Result<T>
where
    T: serde::de::DeserializeOwned,
    F: Future<Output = Result<Value>> + Send + 'static,
{
    Ok(serde_json::from_value(fut.await?)?)
}
