use std::collections::BTreeMap;

use super::*;
use crate::config::{Config, Paths, Section};
use crate::keymap::EditorAction as E;

/// A realistic user file: JSONC, `when` of all kinds, key sequences,
/// removals, `cmd`, args and unknown commands.
const VSCODE: &str = r#"// Place your key bindings in this file to override the defaults
[
    // editor
    { "key": "ctrl+shift+y", "command": "editor.action.copyLinesDownAction",
      "when": "editorTextFocus && !editorReadonly" },
    { "key": "ctrl+alt+s", "command": "workbench.action.files.save" },
    { "key": "cmd+/", "command": "editor.action.commentLine", "when": "editorTextFocus" },
    { "key": "ctrl+d", "command": "-editor.action.addSelectionToNextFindMatch",
      "when": "editorFocus" },
    { "key": "ctrl+e", "command": "workbench.action.quickOpen" },
    /* terminal */
    { "key": "ctrl+shift+alt+f", "command": "workbench.action.terminal.find",
      "when": "terminalFocus" },
    { "key": "ctrl+r", "command": "workbench.action.togglePanel" },
    { "key": "ctrl+alt+1", "command": "workbench.action.openEditorAtIndex1" },
    // skipped
    { "key": "ctrl+k ctrl+c", "command": "editor.action.addCommentLine",
      "when": "editorTextFocus" },
    { "key": "ctrl+alt+m", "command": "editor.action.formatDocument",
      "when": "editorHasDocumentFormattingProvider && editorTextFocus" },
    { "key": "ctrl+alt+n", "command": "workbench.action.debug.start" },
    { "key": "ctrl+shift+u", "command": "-workbench.action.output.toggleOutput" },
    { "key": "ctrl+alt+u", "command": "-workbench.action.files.save" },
    { "key": "ctrl+alt+j", "command": "workbench.action.terminal.sendSequence",
      "args": { "text": "ls\n" } },
    { "key": "ctrl+alt+w", "command": "workbench.action.files.save",
      "when": "terminalFocus" },
    { "key": "ctrl+alt+q", "command": "workbench.action.quickOpen",
      "when": "editorTextFocus" },
    // conflicts with Exodus defaults
    { "key": "ctrl+shift+t", "command": "workbench.action.reopenClosedEditor" },
    { "key": "ctrl+shift+b", "command": "workbench.action.toggleSidebarVisibility" },
]
"#;

fn plan_of(text: &str) -> ImportPlan {
    plan(text, &Keymap::defaults()).unwrap()
}

fn key(text: &str) -> Key {
    Key::parse(text).unwrap()
}

fn skip_reason(plan: &ImportPlan, written: &str) -> SkipReason {
    plan.skipped
        .iter()
        .find(|s| s.key == written)
        .unwrap_or_else(|| panic!("{written} not skipped: {plan:#?}"))
        .reason
        .clone()
}

#[test]
fn maps_compatible_bindings() {
    let plan = plan_of(VSCODE);
    let ready: Vec<String> = plan.ready.iter().map(Entry::to_toml).collect();
    for line in [
        "\"ctrl+shift+y\" = \"editor.copy_line_down\"",
        "\"ctrl+alt+s\" = \"editor.save\"",
        "\"super+/\" = \"editor.toggle_comment\"",
        "\"ctrl+d\" = \"none\"",
        "\"ctrl+e\" = \"session.switch\"",
        "\"ctrl+alt+shift+f\" = \"terminal.find\"",
        "\"ctrl+r\" = \"panel.toggle\"",
        "\"ctrl+alt+1\" = \"tab.goto.1\"",
    ] {
        assert!(
            ready.contains(&line.to_owned()),
            "{line} missing: {ready:#?}"
        );
    }
    let editor = plan.ready.iter().find(|e| e.key == key("ctrl+shift+y"));
    assert_eq!(editor.unwrap().context, Context::Editor);
    let term = plan.ready.iter().find(|e| e.key == key("ctrl+alt+shift+f"));
    assert_eq!(term.unwrap().context, Context::Terminal);
}

#[test]
fn lists_skipped_with_the_reason() {
    let plan = plan_of(VSCODE);
    assert_eq!(skip_reason(&plan, "ctrl+k ctrl+c"), SkipReason::Chord);
    assert!(matches!(
        skip_reason(&plan, "ctrl+alt+m"),
        SkipReason::UnsupportedWhen(w) if w.contains("FormattingProvider")
    ));
    assert_eq!(skip_reason(&plan, "ctrl+alt+n"), SkipReason::UnknownCommand);
    assert_eq!(
        skip_reason(&plan, "ctrl+shift+u"),
        SkipReason::RemovalWithoutPair
    );
    assert_eq!(
        skip_reason(&plan, "ctrl+alt+u"),
        SkipReason::RemovalWithoutPair,
        "editor.save is not on ctrl+alt+u in Exodus"
    );
    assert_eq!(skip_reason(&plan, "ctrl+alt+j"), SkipReason::HasArgs);
    assert_eq!(
        skip_reason(&plan, "ctrl+alt+w"),
        SkipReason::WrongContext(Context::Terminal)
    );
    assert_eq!(
        skip_reason(&plan, "ctrl+alt+q"),
        SkipReason::WrongContext(Context::Editor)
    );
    assert_eq!(skip_reason(&plan, "ctrl+shift+b"), SkipReason::AlreadyBound);
}

#[test]
fn detects_conflicts_with_current_bindings() {
    let plan = plan_of(VSCODE);
    assert_eq!(plan.conflicts.len(), 1, "{:#?}", plan.conflicts);
    let c = &plan.conflicts[0];
    assert_eq!(c.key, key("ctrl+shift+t"));
    assert_eq!(c.action, Action::TabReopen);
    assert_eq!(c.current, Some(Action::TabNew));
    // Against the user's overrides too.
    let raw: BTreeMap<String, String> = [("Ctrl+E".to_owned(), "tab.new".to_owned())].into();
    let mine = super::plan(VSCODE, &Keymap::from_overrides(&raw)).unwrap();
    let e = mine.conflicts.iter().find(|e| e.key == key("ctrl+e"));
    assert_eq!(e.unwrap().current, Some(Action::TabNew));
}

#[test]
fn guards_terminal_control_keys() {
    let plan = plan_of(VSCODE);
    let k = plan.ready.iter().find(|e| e.key == key("ctrl+r")).unwrap();
    assert!(
        k.guarded,
        "global ctrl+r takes the terminal's history search"
    );
    let free = plan.ready.iter().find(|e| e.key == key("ctrl+d")).unwrap();
    assert!(!free.guarded, "none gives ctrl+d back to the terminal");
    for (text, action, guarded) in [
        ("ctrl+c", Action::Copy, true),
        ("ctrl+z", Action::TabClose, true),
        ("ctrl+l", Action::PanelToggle, true),
        ("ctrl+r", Action::TabNew, true),
        ("ctrl+z", Action::Editor(E::Undo), false),
        ("ctrl+shift+c", Action::Copy, false),
        ("ctrl+alt+k", Action::Copy, false),
        ("ctrl+x", Action::Copy, false),
    ] {
        assert_eq!(takes_terminal_key(&key(text), action), guarded, "{text}");
    }
}

#[test]
fn same_key_for_several_actions_and_cancelled_removals() {
    let text = r#"[
        { "key": "ctrl+alt+f", "command": "actions.find", "when": "editorTextFocus" },
        { "key": "ctrl+alt+f", "command": "workbench.action.terminal.find",
          "when": "terminalFocus" },
        { "key": "ctrl+alt+p", "command": "workbench.action.quickOpen" },
        { "key": "ctrl+alt+p", "command": "-workbench.action.quickOpen" },
        { "key": "ctrl+alt+o", "command": "workbench.action.quickOpen" },
        { "key": "ctrl+alt+o", "command": "workbench.action.quickOpen",
          "when": "terminalFocus" },
        { "nokey": 1 },
    ]"#;
    let plan = plan_of(text);
    assert!(matches!(
        skip_reason(&plan, "ctrl+alt+f"),
        SkipReason::SameKey(a) if a.len() == 2
    ));
    assert!(!plan.ready.iter().any(|e| e.key == key("ctrl+alt+p")));
    let o: Vec<&Entry> = plan
        .ready
        .iter()
        .filter(|e| e.key == key("ctrl+alt+o"))
        .collect();
    assert_eq!(o.len(), 1, "same action twice = one entry");
    assert_eq!(skip_reason(&plan, ""), SkipReason::Malformed);
}

#[test]
fn bad_files_are_errors() {
    assert!(matches!(
        plan("{ \"key\": 1 }", &Keymap::defaults()),
        Err(ImportError::NotAList)
    ));
    assert!(matches!(
        plan("[ { ", &Keymap::defaults()),
        Err(ImportError::Format(_))
    ));
    assert_eq!(plan_of("// nothing yet\n[]"), ImportPlan::default());
}

#[test]
fn finds_only_existing_sources() {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["Code - OSS", "Cursor"] {
        let user = dir.path().join(folder).join("User");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("keybindings.json"), "[]").unwrap();
    }
    std::fs::create_dir_all(dir.path().join("VSCodium/User")).unwrap();
    let found = find_sources(dir.path());
    let names: Vec<&str> = found.iter().map(|s| s.editor.name()).collect();
    assert_eq!(names, ["Code - OSS", "Cursor"]);
    let plan = read_plan(&found[0], &Keymap::defaults()).unwrap();
    assert_eq!(plan, ImportPlan::default());
}

const HAND: &str = "# my config\n[terminal]\nfont_size = 15 # big\nodd = 1\n\n\
                    [keybindings]\n\"Ctrl+Shift+T\" = \"session.new\" # mine\n\
                    \"alt+2\" = \"none\"\n";

#[test]
fn applying_keeps_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::under(dir.path());
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), HAND).unwrap();
    let mut config = Config::load(&paths).unwrap().config;
    let keymap = Keymap::from_overrides(&config.keybindings);
    let plan = plan(VSCODE, &keymap).unwrap();
    let conflict = plan.conflicts.iter().find(|e| e.key == key("ctrl+shift+t"));
    assert_eq!(conflict.unwrap().current, Some(Action::SessionNew));
    let mut chosen: Vec<&Entry> = plan.ready.iter().filter(|e| !e.guarded).collect();
    chosen.extend(conflict);
    config.keybindings = apply_import(&config.keybindings, &chosen);
    let text = config
        .save_sections(&paths, &[Section::Keybindings])
        .unwrap();
    assert!(text.starts_with("# my config\n[terminal]\nfont_size = 15 # big\nodd = 1\n"));
    assert!(text.contains("\"alt+2\" = \"none\""), "{text}");
    assert!(!text.contains("Ctrl+Shift+T"), "replaced spelling: {text}");
    assert!(text.contains("\"ctrl+shift+t\" = \"tab.reopen\""), "{text}");
    assert!(text.contains("\"ctrl+d\" = \"none\""), "{text}");
    assert!(!text.contains("ctrl+r"), "guarded entry left out: {text}");
    let map = Keymap::from_overrides(&Config::parse(&text).unwrap().config.keybindings);
    assert!(map.issues().is_empty(), "{:?}", map.issues());
    assert_eq!(
        map.lookup(&key("ctrl+alt+s")),
        Some(Action::Editor(E::Save))
    );
}

#[test]
fn entry_equal_to_the_default_only_drops_the_override() {
    let raw: BTreeMap<String, String> = [("ctrl+d".to_owned(), "none".to_owned())].into();
    let keymap = Keymap::from_overrides(&raw);
    let text = r#"[{ "key": "ctrl+d", "command": "editor.action.addSelectionToNextFindMatch",
                     "when": "editorTextFocus" }]"#;
    let plan = plan(text, &keymap).unwrap();
    assert_eq!(plan.ready.len(), 1);
    let chosen: Vec<&Entry> = plan.ready.iter().collect();
    assert!(apply_import(&raw, &chosen).is_empty());
}

#[test]
fn ensures_the_section_once_and_keeps_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::under(dir.path());
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), "# mine\n[terminal]\nfont_size = 15").unwrap();
    let line = ensure_keybindings_section(&paths).unwrap();
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(text.starts_with("# mine\n[terminal]\nfont_size = 15\n\n[keybindings]\n"));
    assert!(text.contains("keybindings.reference.toml"), "{text}");
    assert_eq!(text.lines().nth(line as usize - 1), Some("[keybindings]"));
    assert_eq!(ensure_keybindings_section(&paths).unwrap(), line);
    assert_eq!(std::fs::read_to_string(paths.config_file()).unwrap(), text);
    assert!(Config::parse(&text).unwrap().warnings.is_empty());
    // Missing file: created with just the section.
    let other = Paths::under(&dir.path().join("fresh"));
    assert_eq!(ensure_keybindings_section(&other).unwrap(), 1);
    // Broken TOML: left alone.
    std::fs::write(paths.config_file(), "[tabs\n").unwrap();
    assert!(ensure_keybindings_section(&paths).is_err());
    assert_eq!(
        std::fs::read_to_string(paths.config_file()).unwrap(),
        "[tabs\n"
    );
}
