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
    /// An app that opens as a pane (Git, Files, Notes).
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

/// `[panel]`: the apps that open as panes (Git, Files, Notes).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// App that `panel.toggle` opens when the tab has none.
    pub tab: PanelTab,
    /// Side of the file/diff card.
    pub card: CardSide,
}

/// `[editor]`: what saving a file cleans up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Editor {
    /// Remove spaces and tabs at the end of each line.
    pub trim_trailing_whitespace: bool,
    /// End the file with a line break.
    pub insert_final_newline: bool,
}

/// `[moses]`: the agent of the machine (PLAN § 7.9).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Moses {
    /// The agent command (`claude --model opus`); empty = not configured.
    pub command: String,
    /// Start the agent skipping its permission prompts.
    pub skip_permissions: bool,
    /// The name it goes by; empty = [`Moses::DEFAULT_NAME`].
    pub name: String,
    /// Path of its photo; empty = the built-in face.
    pub avatar: String,
    /// The host it runs on (`host:<uuid>` from the host list); empty =
    /// this machine.
    pub host: String,
}

impl Moses {
    /// The name when none is set.
    pub const DEFAULT_NAME: &'static str = "Moses";

    /// The name to show (the default when empty).
    #[must_use]
    pub fn name(&self) -> &str {
        match self.name.trim() {
            "" => Self::DEFAULT_NAME,
            name => name,
        }
    }

    /// The remote host it runs on, if one is set.
    #[must_use]
    pub fn host(&self) -> Option<&str> {
        Some(self.host.trim()).filter(|h| !h.is_empty())
    }

    /// The photo, if one is set.
    #[must_use]
    pub fn avatar(&self) -> Option<std::path::PathBuf> {
        let path = self.avatar.trim();
        (!path.is_empty()).then(|| std::path::PathBuf::from(path))
    }
}

/// The whole `config.toml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    /// Theme and language.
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
    /// Apps as panes and the file/diff card.
    pub panel: Panel,
    /// Cleanup on save.
    pub editor: Editor,
    /// The agent of the machine.
    pub moses: Moses,
    /// Raw `[keybindings]` (`key -> action`); `keymap` interprets it.
    pub keybindings: BTreeMap<String, String>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Auto,
            light_theme: "Exodus Light".into(),
            dark_theme: "Exodus Dark".into(),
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

impl Default for Panel {
    fn default() -> Self {
        Self {
            tab: PanelTab::Notes,
            card: CardSide::Right,
        }
    }
}
