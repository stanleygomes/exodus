//! Writes of the app: only the sections that changed, over the file on
//! disk, keeping invalid values written by hand and symlinks.

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::*;

/// Two invalid values written by hand (out of range, typo).
const INVALID: &str = "[terminal]\nfont_size = 80 # huge\ncursor_style = \"Bloc\"\n";

fn paths(dir: &Path) -> Paths {
    let p = Paths::under(dir);
    std::fs::create_dir_all(p.config_dir()).unwrap();
    p
}

fn read(p: &Paths) -> String {
    std::fs::read_to_string(p.config_file()).unwrap()
}

fn wait(rx: &Receiver<ConfigChange>) -> ConfigChange {
    rx.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn invalid_values_survive_a_save_of_their_own_section() {
    let loaded = Config::parse(INVALID).unwrap();
    assert_eq!(loaded.warnings.len(), 2);
    let mut config = loaded.config;
    config.terminal.font_family = "Mono X".into();
    let text = config
        .render_sections(INVALID, &[Section::Terminal])
        .unwrap();
    assert!(text.contains("font_size = 80 # huge"), "{text}");
    assert!(text.contains("cursor_style = \"Bloc\""), "{text}");
    assert!(text.contains("font_family = \"Mono X\""), "{text}");
    // Changed in the app: the new value wins.
    config.terminal.font_size = 16.0;
    let text = config.render_sections(&text, &[Section::Terminal]).unwrap();
    assert!(text.contains("font_size = 16"), "{text}");
    assert!(text.contains("cursor_style = \"Bloc\""), "{text}");
}

#[test]
fn invalid_values_survive_saves_of_other_sections() {
    let config = Config::parse(INVALID).unwrap().config;
    let mut next = config.clone();
    next.panel.card = CardSide::Bottom;
    next.sessions.sort_tabs = SortMode::Name;
    next.hosts.hash = Some("abc".into());
    let sections = config.changed_sections(&next);
    assert_eq!(
        sections,
        [Section::Hosts, Section::Sessions, Section::Panel]
    );
    let text = next.render_sections(INVALID, &sections).unwrap();
    assert!(text.starts_with(INVALID), "{text}");
    assert!(text.contains("card = \"bottom\"") && text.contains("hash = \"abc\""));
}

#[test]
fn bad_keybinding_entries_are_kept() {
    let text = "[keybindings]\n\"alt+1\" = 3\n\"alt+2\" = \"none\"\n";
    let mut config = Config::parse(text).unwrap().config;
    config.keybindings.clear();
    config.keybindings.insert("alt+3".into(), "tab.new".into());
    let saved = config
        .render_sections(text, &[Section::Keybindings])
        .unwrap();
    assert!(saved.contains("\"alt+1\" = 3"), "{saved}");
    assert!(!saved.contains("alt+2"), "{saved}");
    assert!(saved.contains("\"alt+3\" = \"tab.new\""), "{saved}");
}

#[test]
fn primary_is_reported_and_left_in_the_file() {
    let text = "[hosts]\nprimary = \"home.example.ts.net\"\n";
    let loaded = Config::parse(text).unwrap();
    assert_eq!(loaded.warnings.len(), 1);
    assert_eq!(loaded.warnings[0].path, "hosts.primary");
    let mut config = loaded.config;
    config.hosts.hash = Some("h".into());
    let saved = config.render_sections(text, &[Section::Hosts]).unwrap();
    assert!(
        saved.contains("primary = \"home.example.ts.net\""),
        "{saved}"
    );
}

#[test]
fn watcher_save_writes_only_its_sections_and_keeps_a_fresh_hand_edit() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    std::fs::write(p.config_file(), INVALID).unwrap();
    let loaded = Config::load(&p).unwrap().config;
    let (watcher, rx) = ConfigWatcher::start(&p, loaded.clone()).unwrap();
    // A hand edit of another section, saved right before the app saves
    // (the watcher has not reported it yet).
    let hand = format!("{INVALID}\n[power]\ninhibit_lid = true\n");
    std::fs::write(p.config_file(), &hand).unwrap();
    let mut next = loaded;
    next.panel.card = CardSide::Bottom;
    watcher.save(&next, &[Section::Panel]).unwrap();
    let text = read(&p);
    assert!(text.starts_with(&hand), "{text}");
    assert!(text.contains("card = \"bottom\""), "{text}");
    // The hand edit is still reported (not swallowed by our save).
    let change = loop {
        let c = wait(&rx);
        if c.config.power.inhibit_lid {
            break c;
        }
    };
    assert_eq!(change.changed, [Section::Power]);
    assert_eq!(change.config.panel.card, CardSide::Bottom);
}

#[test]
fn save_through_a_symlink_writes_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(&dir.path().join("home"));
    let dotfiles = dir.path().join("dotfiles");
    std::fs::create_dir_all(&dotfiles).unwrap();
    let real = dotfiles.join("exodus.toml");
    std::fs::write(&real, INVALID).unwrap();
    std::os::unix::fs::symlink(&real, p.config_file()).unwrap();
    let mut config = Config::load(&p).unwrap().config;
    config.panel.card = CardSide::Bottom;
    config.save_sections(&p, &[Section::Panel]).unwrap();
    let meta = std::fs::symlink_metadata(p.config_file()).unwrap();
    assert!(meta.file_type().is_symlink(), "link kept");
    let text = std::fs::read_to_string(&real).unwrap();
    assert!(text.starts_with(INVALID) && text.contains("card = \"bottom\""));
    assert!(!dotfiles.join("exodus.toml.tmp").exists());
}

#[test]
fn relative_and_dangling_links_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    std::os::unix::fs::symlink("real.toml", p.config_file()).unwrap();
    let mut config = Config::default();
    config.panel.card = CardSide::Bottom;
    config.save_sections(&p, &[Section::Panel]).unwrap();
    let real = p.config_dir().join("real.toml");
    assert!(std::fs::read_to_string(real).unwrap().contains("card"));
    assert!(
        std::fs::symlink_metadata(p.config_file())
            .unwrap()
            .is_symlink()
    );
}
