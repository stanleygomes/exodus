use std::collections::BTreeMap;

use super::*;
use crate::config::{Config, Paths};

fn key(text: &str) -> Key {
    Key::parse(text).unwrap()
}

fn overrides(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, a)| ((*k).to_owned(), (*a).to_owned()))
        .collect()
}

#[test]
fn defaults_follow_the_plan() {
    let map = Keymap::defaults();
    assert!(map.issues().is_empty());
    assert_eq!(map.lookup(&key("ctrl+shift+t")), Some(Action::TabNew));
    assert_eq!(
        map.lookup(&key("ctrl+shift+pagedown")),
        Some(Action::TabNext)
    );
    assert_eq!(map.lookup(&key("alt+9")), Some(Action::TabGoto(9)));
    assert_eq!(map.lookup(&key("ctrl+,")), Some(Action::Settings));
    assert_eq!(map.lookup(&key("ctrl+k")), Some(Action::SessionSwitch));
    assert_eq!(map.lookup(&key("ctrl+alt+k")), None);
    assert!(map.bindings().iter().all(|b| !b.customized));
}

#[test]
fn defaults_have_no_duplicate_keys() {
    let keys: Vec<Key> = default_bindings().into_iter().map(|(k, _)| k).collect();
    let mut sorted: Vec<String> = keys.iter().map(Key::to_string).collect();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), keys.len());
}

#[test]
fn override_replaces_and_marks_customized() {
    let map = Keymap::from_overrides(&overrides(&[
        ("Ctrl+Shift+K", "tab.reopen"),
        ("ctrl+alt+k", "session.switch"),
    ]));
    assert_eq!(map.lookup(&key("ctrl+shift+k")), Some(Action::TabReopen));
    assert_eq!(map.lookup(&key("ctrl+alt+k")), Some(Action::SessionSwitch));
    let custom: Vec<_> = map.bindings().iter().filter(|b| b.customized).collect();
    assert_eq!(custom.len(), 2);
    let added = custom.iter().find(|b| b.key == key("ctrl+alt+k")).unwrap();
    assert_eq!(added.default, None);
    assert_eq!(added.to_toml(), "\"ctrl+alt+k\" = \"session.switch\"");
    assert!(map.issues().is_empty());
}

#[test]
fn same_as_default_is_not_customized() {
    let map = Keymap::from_overrides(&overrides(&[("ctrl+shift+t", "tab.new")]));
    assert!(map.bindings().iter().all(|b| !b.customized));
}

#[test]
fn none_frees_a_default_key() {
    let map = Keymap::from_overrides(&overrides(&[("alt+1", "none")]));
    assert_eq!(map.lookup(&key("alt+1")), None);
    let binding = map
        .bindings()
        .iter()
        .find(|b| b.key == key("alt+1"))
        .unwrap();
    assert_eq!(binding.action, Action::None);
    assert_eq!(binding.default, Some(Action::TabGoto(1)));
    assert!(binding.customized);
    assert!(map.keys_for(Action::TabGoto(1)).is_empty());
}

#[test]
fn conflict_keeps_the_default_and_is_reported() {
    let map = Keymap::from_overrides(&overrides(&[
        ("ctrl+shift+t", "copy"),
        ("Ctrl+Shift+T", "paste"),
    ]));
    assert_eq!(map.lookup(&key("ctrl+shift+t")), Some(Action::TabNew));
    assert_eq!(
        map.issues(),
        [Issue::Conflict {
            key: key("ctrl+shift+t"),
            actions: vec![Action::Paste, Action::Copy]
        }]
    );
}

#[test]
fn invalid_entries_are_reported_and_ignored() {
    let map = Keymap::from_overrides(&overrides(&[
        ("hyper+t", "copy"),
        ("ctrl+j", "tab.fly"),
        ("ctrl+j2", "copy"),
    ]));
    assert_eq!(map.bindings().len(), Keymap::defaults().bindings().len());
    assert_eq!(map.issues().len(), 3);
    assert!(map.issues().iter().any(|i| matches!(
        i,
        Issue::InvalidKey {
            error: KeyError::UnknownModifier(_),
            ..
        }
    )));
    assert!(
        map.issues()
            .iter()
            .any(|i| matches!(i, Issue::UnknownAction { action, .. } if action == "tab.fly"))
    );
}

#[test]
fn reference_file_matches_the_default_map() {
    let text = reference_text();
    let parsed = Config::parse(&text).unwrap();
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    let from_file = Keymap::from_overrides(&parsed.config.keybindings);
    assert_eq!(from_file, Keymap::defaults());
    assert_eq!(parsed.config.keybindings.len(), default_bindings().len());
    for action in Action::all() {
        assert!(text.contains(&format!("# {action}:")), "{action} missing");
    }
    assert!(text.contains("DO NOT EDIT"));
}

#[test]
fn reference_is_written_only_when_changed() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::under(dir.path());
    assert!(write_reference(&paths).unwrap());
    assert!(!write_reference(&paths).unwrap());
    std::fs::write(paths.keybindings_reference(), "stale").unwrap();
    assert!(write_reference(&paths).unwrap());
    let on_disk = std::fs::read_to_string(paths.keybindings_reference()).unwrap();
    assert_eq!(on_disk, reference_text());
}
