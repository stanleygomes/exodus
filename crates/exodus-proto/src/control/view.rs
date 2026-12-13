//! Session layout snapshot types (`session.view`).

use serde::Deserialize;

use super::session::null_vec;
use crate::ids::{BlockId, ClientId, LayerId, SessionId, WindowId};

/// A session's layout snapshot (`session.view`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SessionView {
    /// Monotonic revision; compare before applying `session_view_changed`.
    pub revision: u64,
    /// Session ID.
    pub session_id: Option<SessionId>,
    /// Label.
    #[serde(default)]
    pub label: String,
    /// Active window (tab).
    pub active_window_id: Option<WindowId>,
    /// Windows in tab order.
    #[serde(default, deserialize_with = "null_vec")]
    pub windows: Vec<WindowView>,
}

/// One window (tab) of a view.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WindowView {
    /// Window ID.
    pub window_id: Option<WindowId>,
    /// Label.
    #[serde(default)]
    pub label: String,
    /// Block that receives typing.
    pub focused_block_id: Option<BlockId>,
    /// Zoomed block, if any.
    pub zoomed_block_id: Option<BlockId>,
    /// Layers back to front; the first is tiled.
    #[serde(default, deserialize_with = "null_vec")]
    pub layers: Vec<LayerView>,
}

/// A layer of a window.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LayerView {
    /// Layer ID.
    pub layer_id: Option<LayerId>,
    /// `tiled` or `floating` (unknown: draw as floating).
    #[serde(default)]
    pub kind: String,
    /// `[x, y, w, h]` fractions of the window.
    #[serde(default)]
    pub bounds: [f64; 4],
    /// `minimized` or absent.
    pub state: Option<String>,
    /// Split tree; `None` when empty.
    pub layout: Option<LayoutNode>,
    /// Blocks in layout order.
    #[serde(default, deserialize_with = "null_vec")]
    pub blocks: Vec<BlockInfo>,
}

/// Node of the split tree: either a block or a split.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LayoutNode {
    /// `[x, y, w, h]` fractions of the window.
    #[serde(default)]
    pub rect: [f64; 4],
    /// Block at this leaf.
    pub block_id: Option<BlockId>,
    /// Split at this node.
    pub split: Option<Box<Split>>,
}

/// A split of a layout node.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Split {
    /// Stable split ID.
    pub split_id: Option<String>,
    /// `horizontal` (left/right) or `vertical` (top/bottom).
    #[serde(default)]
    pub direction: String,
    /// Share of `before`.
    #[serde(default)]
    pub ratio: f64,
    /// Left or top.
    pub before: LayoutNode,
    /// Right or bottom.
    pub after: LayoutNode,
}

/// A block as listed in a view.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockInfo {
    /// Block ID.
    pub block_id: Option<BlockId>,
    /// Label.
    #[serde(default)]
    pub label: String,
    /// Creator, such as `com.superlogical.terminal`.
    pub creator_name: Option<String>,
    /// Flavor.
    pub flavor: Option<String>,
    /// Machine/account the block runs as.
    pub host_id: Option<String>,
    /// Owner client.
    pub owner: Option<ClientId>,
}
