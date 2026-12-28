//! File editor actions (`editor.*`). They only fire while an editor tab has
//! the focus, so their default keys (`ctrl+s`, `ctrl+d`, `home`...) never
//! reach the terminal. Global shortcuts stay on `ctrl+shift`.
//!
//! Navigation actions also work with `shift` held: the app looks the key up
//! without `shift` and extends the selection.

/// An action of the file editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorAction {
    /// `editor.save`
    Save,
    /// `editor.undo`
    Undo,
    /// `editor.redo`
    Redo,
    /// `editor.find`
    Find,
    /// `editor.replace`
    Replace,
    /// `editor.goto_line`
    GotoLine,
    /// `editor.select_next`: add the next occurrence to the selection.
    SelectNext,
    /// `editor.toggle_comment`
    ToggleComment,
    /// `editor.move_line_up`
    MoveLineUp,
    /// `editor.move_line_down`
    MoveLineDown,
    /// `editor.copy_line_up`
    CopyLineUp,
    /// `editor.copy_line_down`
    CopyLineDown,
    /// `editor.outdent`
    Outdent,
    /// `editor.toggle_wrap`
    ToggleWrap,
    /// `editor.format`: format the document by its extension.
    Format,
    /// `editor.markdown_preview`: show the Markdown file formatted.
    MarkdownPreview,
    /// `editor.doc_start`
    DocStart,
    /// `editor.doc_end`
    DocEnd,
    /// `editor.word_left`
    WordLeft,
    /// `editor.word_right`
    WordRight,
    /// `editor.line_start`
    LineStart,
    /// `editor.line_end`
    LineEnd,
    /// `editor.page_up`
    PageUp,
    /// `editor.page_down`
    PageDown,
}

use EditorAction as E;

const TABLE: [(EditorAction, &str, &str); 24] = [
    (E::Save, "editor.save", "Save the file"),
    (E::Undo, "editor.undo", "Undo"),
    (E::Redo, "editor.redo", "Redo"),
    (E::Find, "editor.find", "Find in the file"),
    (E::Replace, "editor.replace", "Find and replace in the file"),
    (E::GotoLine, "editor.goto_line", "Go to line"),
    (
        E::SelectNext,
        "editor.select_next",
        "Add the next occurrence to the selection",
    ),
    (
        E::ToggleComment,
        "editor.toggle_comment",
        "Comment or uncomment lines",
    ),
    (E::MoveLineUp, "editor.move_line_up", "Move lines up"),
    (E::MoveLineDown, "editor.move_line_down", "Move lines down"),
    (
        E::CopyLineUp,
        "editor.copy_line_up",
        "Duplicate lines above",
    ),
    (
        E::CopyLineDown,
        "editor.copy_line_down",
        "Duplicate lines below",
    ),
    (E::Outdent, "editor.outdent", "Remove one indent level"),
    (
        E::ToggleWrap,
        "editor.toggle_wrap",
        "Turn line wrapping on or off",
    ),
    (E::Format, "editor.format", "Format the document"),
    (
        E::MarkdownPreview,
        "editor.markdown_preview",
        "Show or hide the Markdown preview",
    ),
    (
        E::DocStart,
        "editor.doc_start",
        "Go to the start of the file",
    ),
    (E::DocEnd, "editor.doc_end", "Go to the end of the file"),
    (E::WordLeft, "editor.word_left", "Go to the previous word"),
    (E::WordRight, "editor.word_right", "Go to the next word"),
    (
        E::LineStart,
        "editor.line_start",
        "Go to the start of the line",
    ),
    (E::LineEnd, "editor.line_end", "Go to the end of the line"),
    (E::PageUp, "editor.page_up", "Scroll one page up"),
    (E::PageDown, "editor.page_down", "Scroll one page down"),
];

/// Default keys, VS Code style.
pub(super) const DEFAULTS: [(&str, EditorAction); 25] = [
    ("ctrl+s", E::Save),
    ("ctrl+z", E::Undo),
    ("ctrl+y", E::Redo),
    ("ctrl+shift+z", E::Redo),
    ("ctrl+f", E::Find),
    ("ctrl+h", E::Replace),
    ("ctrl+g", E::GotoLine),
    ("ctrl+d", E::SelectNext),
    ("ctrl+/", E::ToggleComment),
    ("alt+up", E::MoveLineUp),
    ("alt+down", E::MoveLineDown),
    ("shift+alt+up", E::CopyLineUp),
    ("shift+alt+down", E::CopyLineDown),
    ("shift+tab", E::Outdent),
    ("alt+z", E::ToggleWrap),
    ("ctrl+shift+i", E::Format),
    ("ctrl+shift+m", E::MarkdownPreview),
    ("ctrl+home", E::DocStart),
    ("ctrl+end", E::DocEnd),
    ("ctrl+left", E::WordLeft),
    ("ctrl+right", E::WordRight),
    ("home", E::LineStart),
    ("end", E::LineEnd),
    ("pageup", E::PageUp),
    ("pagedown", E::PageDown),
];

impl EditorAction {
    /// Every editor action, in display order.
    pub const ALL: [EditorAction; 24] = [
        E::Save,
        E::Undo,
        E::Redo,
        E::Find,
        E::Replace,
        E::GotoLine,
        E::SelectNext,
        E::ToggleComment,
        E::MoveLineUp,
        E::MoveLineDown,
        E::CopyLineUp,
        E::CopyLineDown,
        E::Outdent,
        E::ToggleWrap,
        E::Format,
        E::MarkdownPreview,
        E::DocStart,
        E::DocEnd,
        E::WordLeft,
        E::WordRight,
        E::LineStart,
        E::LineEnd,
        E::PageUp,
        E::PageDown,
    ];

    /// Parse `editor.save`...
    pub fn parse(name: &str) -> Option<EditorAction> {
        TABLE
            .iter()
            .find(|(_, n, _)| *n == name)
            .map(|(a, _, _)| *a)
    }

    /// The stable name.
    pub fn name(self) -> &'static str {
        TABLE
            .iter()
            .find(|(a, _, _)| *a == self)
            .map_or("", |(_, n, _)| n)
    }

    /// One-line English description.
    pub fn description(self) -> &'static str {
        TABLE
            .iter()
            .find(|(a, _, _)| *a == self)
            .map_or("", |(_, _, d)| d)
    }

    /// Moves the cursor (so `shift` extends the selection).
    pub fn is_navigation(self) -> bool {
        matches!(
            self,
            E::DocStart
                | E::DocEnd
                | E::WordLeft
                | E::WordRight
                | E::LineStart
                | E::LineEnd
                | E::PageUp
                | E::PageDown
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{Action, Key, Keymap};

    #[test]
    fn every_action_has_a_name_and_a_default_key() {
        for e in EditorAction::ALL {
            assert_eq!(EditorAction::parse(e.name()), Some(e));
            assert!(DEFAULTS.iter().any(|(_, d)| *d == e), "{}", e.name());
        }
    }

    #[test]
    fn editor_keys_do_not_take_global_ones() {
        let map = Keymap::defaults();
        assert!(map.issues().is_empty());
        let find = |k: &str| map.lookup(&Key::parse(k).unwrap());
        assert_eq!(find("ctrl+s"), Some(Action::Editor(E::Save)));
        assert_eq!(find("ctrl+shift+k"), Some(Action::SessionSwitch));
        assert_eq!(find("ctrl+shift+z"), Some(Action::Editor(E::Redo)));
        assert_eq!(find("home"), Some(Action::Editor(E::LineStart)));
    }

    #[test]
    fn editor_keys_can_be_rebound_or_freed() {
        let raw = [
            ("ctrl+alt+s".to_owned(), "editor.save".to_owned()),
            ("ctrl+d".to_owned(), "none".to_owned()),
        ];
        let map = Keymap::from_overrides(&raw.into_iter().collect());
        assert!(map.issues().is_empty());
        let find = |k: &str| map.lookup(&Key::parse(k).unwrap());
        assert_eq!(find("ctrl+alt+s"), Some(Action::Editor(E::Save)));
        assert_eq!(find("ctrl+d"), None);
    }
}
