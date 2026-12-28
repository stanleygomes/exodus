//! VS Code commands with an Exodus equivalent. Commands not listed here
//! are skipped and listed in the import report.

use super::when::Context;
use crate::keymap::{Action, EditorAction as E};

const EDITOR: [(&str, E); 31] = [
    ("workbench.action.files.save", E::Save),
    ("undo", E::Undo),
    ("redo", E::Redo),
    ("actions.find", E::Find),
    ("editor.action.startFindReplaceAction", E::Replace),
    ("workbench.action.gotoLine", E::GotoLine),
    ("editor.action.addSelectionToNextFindMatch", E::SelectNext),
    ("editor.action.commentLine", E::ToggleComment),
    ("editor.action.moveLinesUpAction", E::MoveLineUp),
    ("editor.action.moveLinesDownAction", E::MoveLineDown),
    ("editor.action.copyLinesUpAction", E::CopyLineUp),
    ("editor.action.copyLinesDownAction", E::CopyLineDown),
    ("editor.action.duplicateSelection", E::CopyLineDown),
    ("outdent", E::Outdent),
    ("editor.action.outdentLines", E::Outdent),
    ("editor.action.toggleWordWrap", E::ToggleWrap),
    ("editor.action.formatDocument", E::Format),
    ("markdown.showPreview", E::MarkdownPreview),
    ("cursorTop", E::DocStart),
    ("cursorBottom", E::DocEnd),
    ("cursorWordLeft", E::WordLeft),
    ("cursorWordStartLeft", E::WordLeft),
    ("cursorWordRight", E::WordRight),
    ("cursorWordEndRight", E::WordRight),
    ("cursorHome", E::LineStart),
    ("cursorLineStart", E::LineStart),
    ("cursorEnd", E::LineEnd),
    ("cursorLineEnd", E::LineEnd),
    ("cursorPageUp", E::PageUp),
    ("cursorPageDown", E::PageDown),
    ("editor.action.blockComment", E::ToggleComment),
];

const GLOBAL: [(&str, Action); 25] = [
    ("workbench.action.quickOpen", Action::SessionSwitch),
    ("workbench.action.showAllEditors", Action::SessionSwitch),
    ("workbench.action.togglePanel", Action::PanelToggle),
    ("workbench.action.toggleAuxiliaryBar", Action::PanelToggle),
    (
        "workbench.action.toggleSidebarVisibility",
        Action::SidebarToggle,
    ),
    ("workbench.action.nextEditor", Action::TabNext),
    ("workbench.action.nextEditorInGroup", Action::TabNext),
    ("workbench.action.previousEditor", Action::TabPrev),
    ("workbench.action.previousEditorInGroup", Action::TabPrev),
    ("workbench.action.terminal.new", Action::TabNew),
    ("workbench.action.closeActiveEditor", Action::TabClose),
    ("workbench.action.reopenClosedEditor", Action::TabReopen),
    ("workbench.action.terminal.find", Action::TerminalFind),
    ("workbench.action.terminal.focusFind", Action::TerminalFind),
    ("workbench.action.terminal.copySelection", Action::Copy),
    ("workbench.action.terminal.paste", Action::Paste),
    ("workbench.action.zoomIn", Action::FontBigger),
    ("editor.action.fontZoomIn", Action::FontBigger),
    ("workbench.action.terminal.fontZoomIn", Action::FontBigger),
    ("workbench.action.zoomOut", Action::FontSmaller),
    ("editor.action.fontZoomOut", Action::FontSmaller),
    ("workbench.action.terminal.fontZoomOut", Action::FontSmaller),
    ("workbench.action.zoomReset", Action::FontReset),
    ("editor.action.fontZoomReset", Action::FontReset),
    ("workbench.action.openSettings", Action::Settings),
];

const OPEN_AT_INDEX: &str = "workbench.action.openEditorAtIndex";

/// The Exodus action of a VS Code command.
pub(super) fn action_of(command: &str) -> Option<Action> {
    if let Some(n) = command.strip_prefix(OPEN_AT_INDEX) {
        return Action::parse(&format!("tab.goto.{n}"));
    }
    if command == "workbench.action.openSettings2" {
        return Some(Action::Settings);
    }
    let editor = EDITOR
        .iter()
        .find(|(c, _)| *c == command)
        .map(|(_, e)| Action::Editor(*e));
    editor.or_else(|| GLOBAL.iter().find(|(c, _)| *c == command).map(|(_, a)| *a))
}

/// Whether `action` can act in `context`: editor actions only exist in
/// the editor; global ones also act with the terminal focused, but never
/// only inside the editor.
pub(super) fn fits(action: Action, context: Context) -> bool {
    matches!(
        (action.is_editor(), context),
        (true, Context::Editor | Context::Global) | (false, Context::Global | Context::Terminal)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_editor_action_has_a_vscode_command() {
        for e in E::ALL {
            assert!(EDITOR.iter().any(|(_, a)| *a == e), "{}", e.name());
        }
    }

    #[test]
    fn maps_known_commands() {
        assert_eq!(action_of("undo"), Some(Action::Editor(E::Undo)));
        assert_eq!(
            action_of("workbench.action.openEditorAtIndex3"),
            Some(Action::TabGoto(3))
        );
        assert_eq!(action_of("workbench.action.openEditorAtIndex0"), None);
        assert_eq!(
            action_of("workbench.action.openSettings2"),
            Some(Action::Settings)
        );
        assert_eq!(action_of("workbench.action.debug.start"), None);
    }

    #[test]
    fn contexts_must_fit() {
        let save = Action::Editor(E::Save);
        assert!(fits(save, Context::Editor) && fits(save, Context::Global));
        assert!(!fits(save, Context::Terminal));
        assert!(fits(Action::Copy, Context::Terminal));
        assert!(!fits(Action::Copy, Context::Editor));
    }
}
