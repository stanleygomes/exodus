//! Typed configuration model. Every default lives here, in code: the file on
//! disk only carries what differs from it.

use std::collections::BTreeMap;

use crate::hosts::HostCache;

/// Declares a string-backed enum usable as a TOML choice.
macro_rules! choice_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl super::fields::Choice for $name {
            const ALL: &'static [(Self, &'static str)] = &[$((Self::$variant, $text)),+];
        }
    };
}

choice_enum! {
    /// Light/dark selection of the UI.
    ThemeMode {
        /// Follow the system.
        Auto = "auto",
        /// Always light.
        Light = "light",
        /// Always dark.
        Dark = "dark",
    }
}

choice_enum! {
    /// Whether the translucent "glass" look is used.
    GlassMode {
        /// Only when the compositor or a shell extension can blur.
        Auto = "auto",
        /// Forced on.
        On = "on",
        /// Forced off (solid).
        Off = "off",
    }
}

choice_enum! {
    /// Terminal cursor shape.
    CursorStyle {
        /// Filled block.
        Block = "block",
        /// Vertical bar.
        Bar = "bar",
        /// Underline.
        Underline = "underline",
    }
}

choice_enum! {
    /// What closing the last tab of a session does.
    CloseLastTab {
        /// The session is closed too.
        CloseSession = "close-session",
        /// The empty session is kept.
        KeepSession = "keep-session",
    }
}

choice_enum! {
    /// When the app keeps the computer from suspending.
    InhibitSuspend {
        /// Never.
        Never = "never",
        /// While some tab has an agent in the `working` state.
        AgentWorking = "agent-working",
        /// Whenever the app is open.
        Always = "always",
    }
}

choice_enum! {
    /// Sort order of sessions or tabs in the sidebar.
    SortMode {
        /// Manual order (drag to reorder).
        Manual = "manual",
        /// Alphabetical, natural numbers.
        Name = "name",
        /// Needs attention first.
        Activity = "activity",
    }
}

choice_enum! {
    /// Tab shown in the right panel.
    PanelTab {
        /// Source control.
        Git = "git",
        /// Global notes.
        Notes = "notes",
        /// Files of the focused terminal's folder.
        Files = "files",
    }
}

choice_enum! {
    /// Where the file/diff card sits next to the terminals.
    CardSide {
        /// Right of the terminals.
        Right = "right",
        /// Left of the terminals.
        Left = "left",
        /// Below the terminals.
        Bottom = "bottom",
        /// Above the terminals.
        Top = "top",
    }
}

/// `[appearance]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    /// Auto, light or dark.
    pub mode: ThemeMode,
    /// Theme name used in light mode.
    pub light_theme: String,
    /// Theme name used in dark mode.
    pub dark_theme: String,
    /// Glass mode.
    pub glass: GlassMode,
    /// Sidebar transparency in percent, `0..=20`.
    pub glass_intensity: u8,
    /// UI language: `auto` (follow `LANG`) or a catalog tag such as `en`
    /// or `pt-BR`. Kept as text so a new catalog needs no change here.
    pub language: String,
}

/// `[terminal]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Terminal {
    /// Font family.
    pub font_family: String,
    /// Font size in points.
    pub font_size: f64,
    /// Cursor shape.
    pub cursor_style: CursorStyle,
    /// Whether the cursor blinks.
    pub cursor_blink: bool,
}

/// `[tabs]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tabs {
    /// Behavior when the last tab is closed.
    pub close_last: CloseLastTab,
}

/// `[power]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    /// Suspend inhibition policy.
    pub inhibit_suspend: InhibitSuspend,
    /// Also ignore closing the lid.
    pub inhibit_lid: bool,
}

/// `[notifications]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Notifications {
    /// Master switch.
    pub enabled: bool,
    /// Play a sound.
    pub sound: bool,
    /// Only notify while the window is not focused.
    pub only_unfocused: bool,
    /// Check GitHub for a new Exodus release and announce it.
    pub updates: bool,
}

/// `[sessions]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Sessions {
    /// Sort order of sessions.
    pub sort_sessions: SortMode,
    /// Sort order of tabs.
    pub sort_tabs: SortMode,
}

/// `[panel]`: the right panel (Git and notes).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// Width in logical pixels.
    pub width: u16,
    /// Tab shown when the panel opens.
    pub tab: PanelTab,
    /// Side of the file/diff card.
    pub card: CardSide,
}

/// The whole `config.toml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    /// Theme and glass.
    pub appearance: Appearance,
    /// Font and cursor.
    pub terminal: Terminal,
    /// Tab behavior.
    pub tabs: Tabs,
    /// Suspend inhibition.
    pub power: Power,
    /// Desktop notifications.
    pub notifications: Notifications,
    /// `[hosts]`: home server, last known list and its hash.
    pub hosts: HostCache,
    /// Session ordering.
    pub sessions: Sessions,
    /// Right panel width and tab.
    pub panel: Panel,
    /// Raw `[keybindings]` (`key -> action`); `keymap` interprets it.
    pub keybindings: BTreeMap<String, String>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Auto,
            light_theme: "Exodus Light".into(),
            dark_theme: "Exodus Dark".into(),
            glass: GlassMode::Off,
            glass_intensity: 12,
            language: "auto".into(),
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            font_family: "monospace".into(),
            font_size: 14.0,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
        }
    }
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            close_last: CloseLastTab::CloseSession,
        }
    }
}

impl Default for Power {
    fn default() -> Self {
        Self {
            inhibit_suspend: InhibitSuspend::Never,
            inhibit_lid: false,
        }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: true,
            only_unfocused: true,
            updates: true,
        }
    }
}

impl Default for Sessions {
    fn default() -> Self {
        Self {
            sort_sessions: SortMode::Manual,
            sort_tabs: SortMode::Manual,
        }
    }
}

impl Panel {
    /// Narrowest panel width.
    pub const MIN_WIDTH: u16 = 220;
    /// Widest panel width.
    pub const MAX_WIDTH: u16 = 1200;
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            width: 360,
            tab: PanelTab::Notes,
            card: CardSide::Right,
        }
    }
}
