//! The default key map (PLAN §9).

use super::action::Action;
use super::key::Key;

/// Defaults as `(key text, action)`, in display order.
const TABLE: [(&str, Action); 30] = [
    ("ctrl+t", Action::TabNew),
    ("ctrl+shift+t", Action::TabReopen),
    ("ctrl+shift+w", Action::PaneClose),
    ("ctrl+shift+d", Action::PaneSplitRight),
    ("ctrl+alt+shift+d", Action::PaneSplitDown),
    ("ctrl+shift+enter", Action::PaneZoom),
    ("ctrl+alt+left", Action::PaneFocusLeft),
    ("ctrl+alt+right", Action::PaneFocusRight),
    ("ctrl+alt+up", Action::PaneFocusUp),
    ("ctrl+alt+down", Action::PaneFocusDown),
    ("ctrl+alt+shift+left", Action::PaneResizeLeft),
    ("ctrl+alt+shift+right", Action::PaneResizeRight),
    ("ctrl+alt+shift+up", Action::PaneResizeUp),
    ("ctrl+alt+shift+down", Action::PaneResizeDown),
    ("ctrl+shift+pageup", Action::TabPrev),
    ("ctrl+shift+pagedown", Action::TabNext),
    ("ctrl+shift+n", Action::SessionNew),
    // Como o Ctrl+T: o curto vem antes (é o que a dica mostra) e tira o
    // "apagar até o fim" do readline (dono, 2026-12-16).
    ("ctrl+k", Action::SessionSwitch),
    ("ctrl+shift+k", Action::SessionSwitch),
    // O "Open Quickly" do Xcode; o Ctrl+P fica com o shell (histórico).
    ("ctrl+shift+o", Action::FileQuickOpen),
    ("ctrl+shift+f", Action::TerminalFind),
    ("ctrl+shift+b", Action::SidebarToggle),
    ("ctrl+shift+j", Action::AgentNextWaiting),
    ("ctrl+shift+e", Action::PanelToggle),
    ("ctrl+shift+c", Action::Copy),
    ("ctrl+shift+v", Action::Paste),
    ("ctrl+shift+=", Action::FontBigger),
    ("ctrl+shift+-", Action::FontSmaller),
    ("ctrl+shift+0", Action::FontReset),
    ("ctrl+,", Action::Settings),
];

/// All default chords with their actions, in display order. `tab.reopen` has
/// no default key (the plan assigns none); bind it in `[keybindings]`.
pub fn default_bindings() -> Vec<(Key, Action)> {
    let rest = (1..=9).map(|n| (format!("alt+{n}"), Action::TabGoto(n)));
    let fixed = TABLE.iter().map(|(k, a)| ((*k).to_owned(), *a));
    let editor = super::editor::DEFAULTS
        .iter()
        .map(|(k, e)| ((*k).to_owned(), Action::Editor(*e)));
    fixed
        .chain(rest)
        .chain(editor)
        .filter_map(|(text, action)| Key::parse(&text).ok().map(|k| (k, action)))
        .collect()
}
