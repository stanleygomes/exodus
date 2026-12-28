//! Stable action names.

use std::fmt;

use super::editor::EditorAction;

/// A bindable action. The string names (`tab.new`...) are a public contract:
/// they appear in users' `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// `tab.new`
    TabNew,
    /// `tab.close`
    TabClose,
    /// `pane.split_right`
    PaneSplitRight,
    /// `pane.split_down`
    PaneSplitDown,
    /// `pane.close`
    PaneClose,
    /// `pane.zoom`
    PaneZoom,
    /// `pane.focus_left`
    PaneFocusLeft,
    /// `pane.focus_right`
    PaneFocusRight,
    /// `pane.focus_up`
    PaneFocusUp,
    /// `pane.focus_down`
    PaneFocusDown,
    /// `pane.resize_left`
    PaneResizeLeft,
    /// `pane.resize_right`
    PaneResizeRight,
    /// `pane.resize_up`
    PaneResizeUp,
    /// `pane.resize_down`
    PaneResizeDown,
    /// `tab.reopen`
    TabReopen,
    /// `tab.next`
    TabNext,
    /// `tab.prev`
    TabPrev,
    /// `tab.goto.N`, with `N` in `1..=9`.
    TabGoto(u8),
    /// `session.new`
    SessionNew,
    /// `session.switch`
    SessionSwitch,
    /// `file.quick_open`: open a file of the focused terminal's folder.
    FileQuickOpen,
    /// `terminal.find`
    TerminalFind,
    /// `sidebar.toggle`
    SidebarToggle,
    /// `agent.next_waiting`: the next tab whose agent waits for you.
    AgentNextWaiting,
    /// `panel.toggle`
    PanelToggle,
    /// `copy`
    Copy,
    /// `paste`
    Paste,
    /// `font.bigger`
    FontBigger,
    /// `font.smaller`
    FontSmaller,
    /// `font.reset`
    FontReset,
    /// `settings`
    Settings,
    /// An `editor.*` action: only while a file editor has the focus.
    Editor(super::editor::EditorAction),
    /// `none`: frees the key for the terminal.
    None,
}

const SIMPLE: [(Action, &str, &str); 30] = [
    (Action::TabNew, "tab.new", "Open a new tab"),
    (Action::TabClose, "tab.close", "Close the current tab"),
    (
        Action::PaneSplitRight,
        "pane.split_right",
        "Split the focused pane to the right",
    ),
    (
        Action::PaneSplitDown,
        "pane.split_down",
        "Split the focused pane downward",
    ),
    (
        Action::PaneClose,
        "pane.close",
        "Close the focused pane (the last one closes the tab)",
    ),
    (
        Action::PaneZoom,
        "pane.zoom",
        "Maximize the focused pane or restore the layout",
    ),
    (
        Action::PaneFocusLeft,
        "pane.focus_left",
        "Focus the pane on the left",
    ),
    (
        Action::PaneFocusRight,
        "pane.focus_right",
        "Focus the pane on the right",
    ),
    (Action::PaneFocusUp, "pane.focus_up", "Focus the pane above"),
    (
        Action::PaneFocusDown,
        "pane.focus_down",
        "Focus the pane below",
    ),
    (
        Action::PaneResizeLeft,
        "pane.resize_left",
        "Move the pane border left",
    ),
    (
        Action::PaneResizeRight,
        "pane.resize_right",
        "Move the pane border right",
    ),
    (
        Action::PaneResizeUp,
        "pane.resize_up",
        "Move the pane border up",
    ),
    (
        Action::PaneResizeDown,
        "pane.resize_down",
        "Move the pane border down",
    ),
    (
        Action::TabReopen,
        "tab.reopen",
        "Reopen the last closed tab",
    ),
    (Action::TabNext, "tab.next", "Go to the next tab"),
    (Action::TabPrev, "tab.prev", "Go to the previous tab"),
    (Action::SessionNew, "session.new", "Create a new session"),
    (
        Action::SessionSwitch,
        "session.switch",
        "Global search and quick switch",
    ),
    (
        Action::FileQuickOpen,
        "file.quick_open",
        "Open a file of the current folder",
    ),
    (
        Action::TerminalFind,
        "terminal.find",
        "Search in the current terminal",
    ),
    (
        Action::SidebarToggle,
        "sidebar.toggle",
        "Show or hide the sidebar",
    ),
    (
        Action::AgentNextWaiting,
        "agent.next_waiting",
        "Go to the next tab whose agent waits for you",
    ),
    (
        Action::PanelToggle,
        "panel.toggle",
        "Show or hide the right panel",
    ),
    (Action::Copy, "copy", "Copy the selection"),
    (Action::Paste, "paste", "Paste from the clipboard"),
    (
        Action::FontBigger,
        "font.bigger",
        "Increase the terminal font",
    ),
    (
        Action::FontSmaller,
        "font.smaller",
        "Decrease the terminal font",
    ),
    (
        Action::FontReset,
        "font.reset",
        "Reset the terminal font size",
    ),
    (Action::Settings, "settings", "Open the settings"),
];

const GOTO_PREFIX: &str = "tab.goto.";

impl Action {
    /// Every action in display order (`none` last).
    pub fn all() -> Vec<Action> {
        let mut all: Vec<Action> = SIMPLE.iter().map(|(a, _, _)| *a).collect();
        all.extend((1..=9).map(Action::TabGoto));
        all.extend(EditorAction::ALL.iter().map(|e| Action::Editor(*e)));
        all.push(Action::None);
        all
    }

    /// Parse the stable name; `None` for an unknown one.
    pub fn parse(name: &str) -> Option<Action> {
        if name == "none" {
            return Some(Action::None);
        }
        if let Some(n) = name.strip_prefix(GOTO_PREFIX) {
            let n: u8 = n.parse().ok().filter(|n| (1..=9).contains(n))?;
            // Rejects spellings such as "tab.goto.01".
            return (n.to_string() == name[GOTO_PREFIX.len()..]).then_some(Action::TabGoto(n));
        }
        if let Some(e) = EditorAction::parse(name) {
            return Some(Action::Editor(e));
        }
        SIMPLE
            .iter()
            .find(|(_, n, _)| *n == name)
            .map(|(a, _, _)| *a)
    }

    /// Whether the action belongs to the file editor (`editor.*`).
    pub fn is_editor(self) -> bool {
        matches!(self, Action::Editor(_))
    }

    /// The stable name.
    pub fn name(self) -> String {
        match self {
            Action::TabGoto(n) => format!("{GOTO_PREFIX}{n}"),
            Action::None => "none".to_owned(),
            Action::Editor(e) => e.name().to_owned(),
            other => SIMPLE
                .iter()
                .find(|(a, _, _)| *a == other)
                .map(|(_, n, _)| (*n).to_owned())
                .unwrap_or_default(),
        }
    }

    /// One-line English description (used in the reference file).
    pub fn description(self) -> String {
        match self {
            Action::TabGoto(n) => format!("Go to tab {n}"),
            Action::None => "Disable the key (it goes to the terminal)".to_owned(),
            Action::Editor(e) => e.description().to_owned(),
            other => SIMPLE
                .iter()
                .find(|(a, _, _)| *a == other)
                .map(|(_, _, d)| (*d).to_owned())
                .unwrap_or_default(),
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for action in Action::all() {
            assert_eq!(Action::parse(&action.name()), Some(action), "{action}");
        }
        assert_eq!(Action::all().len(), 40 + EditorAction::ALL.len());
    }

    #[test]
    fn rejects_bad_names() {
        for bad in [
            "",
            "tab.goto.0",
            "tab.goto.10",
            "tab.goto.01",
            "tab.go",
            "Copy",
        ] {
            assert_eq!(Action::parse(bad), None, "{bad}");
        }
    }
}
