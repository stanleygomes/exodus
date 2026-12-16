use std::ffi::OsString;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::*;
use crate::hosts::{Host, HostCache, HostList};

const HAND_WRITTEN: &str = "\
# my settings
[appearance]
mode = \"dark\"   # always dark
glass_intensity = 7

[terminal]
font_size = 15
mystery = 1

[future]
x = 1
";

fn paths(dir: &Path) -> Paths {
    Paths::under(dir)
}

#[test]
fn missing_file_is_all_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = Config::load(&paths(dir.path())).unwrap();
    assert_eq!(loaded.config, Config::default());
    assert!(loaded.warnings.is_empty());
}

#[test]
fn defaults_match_the_plan() {
    let c = Config::default();
    assert_eq!(c.appearance.glass, GlassMode::Off);
    assert_eq!(c.appearance.glass_intensity, 12);
    assert_eq!(c.power.inhibit_suspend, InhibitSuspend::Never);
    assert!(!c.power.inhibit_lid);
    assert_eq!(c.sessions.sort_sessions, SortMode::Manual);
}

#[test]
fn unknown_fields_warn_and_values_load() {
    let loaded = Config::parse(HAND_WRITTEN).unwrap();
    assert_eq!(loaded.config.appearance.mode, ThemeMode::Dark);
    assert_eq!(loaded.config.appearance.glass_intensity, 7);
    assert_eq!(loaded.config.terminal.font_size, 15.0);
    let paths: Vec<_> = loaded.warnings.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(paths, ["terminal.mystery", "future"]);
    assert!(
        loaded
            .warnings
            .iter()
            .all(|w| w.kind == WarningKind::UnknownField)
    );
}

#[test]
fn invalid_values_become_defaults_with_warnings() {
    let text = "[appearance]\nmode = \"purple\"\nglass_intensity = 90\n\
                [terminal]\nfont_size = \"big\"\ncursor_blink = 3\n";
    let loaded = Config::parse(text).unwrap();
    assert_eq!(loaded.config, Config::default());
    let paths: Vec<_> = loaded.warnings.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "appearance.mode",
            "appearance.glass_intensity",
            "terminal.font_size",
            "terminal.cursor_blink"
        ]
    );
    assert!(
        matches!(
            &loaded.warnings[0].kind,
            WarningKind::InvalidValue(Invalid::ExpectedOneOf(all)) if all.contains(&"dark".to_owned())
        ),
        "{:?}",
        loaded.warnings[0]
    );
}

#[test]
fn broken_syntax_loads_defaults_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    std::fs::create_dir_all(p.config_dir()).unwrap();
    std::fs::write(p.config_file(), "[appearance\nmode =").unwrap();
    let loaded = Config::load(&p).unwrap();
    assert_eq!(loaded.config, Config::default());
    assert!(matches!(loaded.warnings[0].kind, WarningKind::Syntax(_)));
    // A broken file is never overwritten by a save.
    assert!(Config::default().save_sections(&p, &Section::ALL).is_err());
}

#[test]
fn saving_defaults_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    let text = Config::default().save_sections(&p, &Section::ALL).unwrap();
    assert_eq!(text, "");
    assert!(!p.config_file().exists());
}

#[test]
fn round_trip_writes_only_the_difference() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    let mut config = Config::default();
    config.appearance.glass = GlassMode::On;
    config.terminal.font_size = 16.0;
    config.hosts.hosts = vec![Host {
        id: "host:1".into(),
        label: "vps".into(),
        endpoints: vec!["vps.example.ts.net".into()],
        ..Host::default()
    }];
    config.keybindings.insert("alt+1".into(), "none".into());
    let text = config.save_sections(&p, &Section::ALL).unwrap();
    assert!(!text.contains("mode"), "{text}");
    assert!(!text.contains("[tabs]"), "{text}");
    assert!(text.contains("glass = \"on\""));
    let loaded = Config::load(&p).unwrap();
    assert_eq!(loaded.config, config);
    assert!(loaded.warnings.is_empty());
    // Back to defaults: the keys disappear again.
    let back = Config::default().save_sections(&p, &Section::ALL).unwrap();
    assert!(!back.contains("glass"), "{back}");
    assert!(!back.contains("vps"), "{back}");
}

#[test]
fn save_preserves_comments_order_and_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    std::fs::create_dir_all(p.config_dir()).unwrap();
    std::fs::write(p.config_file(), HAND_WRITTEN).unwrap();
    let mut config = Config::load(&p).unwrap().config;
    config.appearance.glass_intensity = 3;
    config.appearance.mode = ThemeMode::Auto;
    config.save_sections(&p, &Section::ALL).unwrap();
    let text = std::fs::read_to_string(p.config_file()).unwrap();
    assert!(text.starts_with("# my settings\n[appearance]\n"), "{text}");
    assert!(text.contains("glass_intensity = 3"));
    assert!(!text.contains("always dark"), "default key removed: {text}");
    assert!(text.contains("mystery = 1"));
    assert!(text.contains("[future]\nx = 1"));
    assert!(text.find("[terminal]") < text.find("[future]"));
}

#[test]
fn editing_a_value_keeps_its_trailing_comment() {
    let mut config = Config::parse("[appearance]\nglass_intensity = 7 # mine\n")
        .unwrap()
        .config;
    config.appearance.glass_intensity = 9;
    let text = config
        .render_sections("[appearance]\nglass_intensity = 7 # mine\n", &Section::ALL)
        .unwrap();
    assert_eq!(text, "[appearance]\nglass_intensity = 9 # mine\n");
}

#[test]
fn xdg_variables_are_honored() {
    let env = |name: &str| -> Option<OsString> {
        match name {
            "HOME" => Some("/h".into()),
            "XDG_CONFIG_HOME" => Some("/x/cfg".into()),
            "XDG_STATE_HOME" => Some("relative".into()),
            _ => None,
        }
    };
    let p = Paths::resolve(env).unwrap();
    assert_eq!(p.config_file(), Path::new("/x/cfg/exodus/config.toml"));
    assert_eq!(p.themes_dir(), Path::new("/x/cfg/exodus/themes"));
    assert_eq!(p.notes_dir(), Path::new("/x/cfg/exodus/notes"));
    assert_eq!(p.state_dir(), Path::new("/h/.local/state/exodus"));
    assert_eq!(p.cache_dir(), Path::new("/h/.cache/exodus"));
    assert!(matches!(Paths::resolve(|_| None), Err(ConfigError::NoHome)));
}

#[test]
fn changed_sections_lists_only_differences() {
    let a = Config::default();
    let mut b = a.clone();
    b.power.inhibit_lid = true;
    b.keybindings.insert("alt+1".into(), "none".into());
    assert_eq!(
        a.changed_sections(&b),
        [Section::Power, Section::Keybindings]
    );
}

fn wait(rx: &Receiver<ConfigChange>) -> ConfigChange {
    rx.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn watcher_reports_external_edits_and_ignores_its_own_saves() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    let (watcher, rx) = ConfigWatcher::start(&p, Config::default()).unwrap();

    let mut mine = Config::default();
    mine.terminal.font_size = 20.0;
    watcher.save(&mine, &[Section::Terminal]).unwrap();

    std::fs::write(p.config_file(), "[power]\ninhibit_lid = true\nwat = 1\n").unwrap();
    let change = wait(&rx);
    // The first change is the external edit: our own save made no event.
    assert_eq!(change.changed, [Section::Terminal, Section::Power]);
    assert!(change.config.power.inhibit_lid);
    assert_eq!(change.warnings.len(), 1);

    // A broken file keeps the previous config and warns.
    std::fs::write(p.config_file(), "[power\n").unwrap();
    let broken = wait(&rx);
    assert!(broken.changed.is_empty());
    assert!(broken.config.power.inhibit_lid);
    assert!(matches!(broken.warnings[0].kind, WarningKind::Syntax(_)));

    // An editor-style replace (write temp, rename) is also seen.
    let tmp = p.config_dir().join("swap.tmp");
    std::fs::write(&tmp, "[appearance]\nmode = \"light\"\n").unwrap();
    std::fs::rename(&tmp, p.config_file()).unwrap();
    let swapped = wait(&rx);
    assert_eq!(swapped.config.appearance.mode, ThemeMode::Light);
    assert!(swapped.changed.contains(&Section::Appearance));
}

const HOSTS: &str = r#"{
  "hosts": [{
    "id": "host:0199abcd-1234-7abc-8def-0123456789ab",
    "label": "studio",
    "endpoints": ["studio.example.ts.net", "192.168.1.20:7297"],
    "icon": "server",
    "updated_at": "2026-10-03T12:00:00Z",
    "future": {"k": [1, 2.5, "x"], "on": true, "none": null}
  }],
  "hash": "9f2c4e1a"
}"#;

#[test]
fn host_cache_round_trips_with_hash_and_unknown_fields() {
    let list: HostList = serde_json::from_str(HOSTS).unwrap();
    let config = Config {
        hosts: HostCache {
            hosts: list.hosts,
            hash: Some(list.hash),
            this_machine_label: "desktop".into(),
        },
        ..Config::default()
    };
    let text = config.render_sections("", &Section::ALL).unwrap();
    assert!(text.contains("[[hosts.cached]]"), "{text}");
    assert!(text.contains("this_machine_label = \"desktop\""), "{text}");
    assert!(text.contains("hash = \"9f2c4e1a\""), "{text}");
    let loaded = Config::parse(&text).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.config.hosts.this_machine_label, "desktop");
    let host = &loaded.config.hosts.hosts[0];
    assert_eq!(host.extra["future"]["k"], serde_json::json!([1, 2.5, "x"]));
    assert!(
        host.extra["future"].get("none").is_none(),
        "TOML has no null"
    );
    let mut expected = config.clone();
    expected.hosts.hosts[0].extra = host.extra.clone();
    assert_eq!(loaded.config, expected);
    assert_eq!(
        expected.render_sections(&text, &Section::ALL).unwrap(),
        text,
        "stable rewrite"
    );
}

#[test]
fn bad_cached_hosts_are_skipped_with_a_warning() {
    let text = "[hosts]\n[[hosts.cached]]\nlabel = \"a\"\nendpoints = [\"a\"]\n\
                [[hosts.cached]]\nicon = \"x\"\n";
    let loaded = Config::parse(text).unwrap();
    assert_eq!(loaded.config.hosts.hosts.len(), 1);
    assert_eq!(loaded.warnings.len(), 1);
    assert_eq!(loaded.warnings[0].path, "hosts.cached");
}

#[test]
fn save_section_keeps_hand_edits_made_after_load() {
    let dir = tempfile::tempdir().unwrap();
    let p = paths(dir.path());
    // The app loaded an empty file (all defaults)...
    let mut config = Config::load(&p).unwrap().config;
    // ...then the user edited the file by hand...
    std::fs::create_dir_all(p.config_dir()).unwrap();
    let hand = "[terminal]\nfont_size = 17.0 # bigger\n\n[keybindings]\n\"ctrl+shift+t\" = \"tab.close\"\n";
    std::fs::write(p.config_file(), hand).unwrap();
    // ...and only the session sort changed in the app.
    config.sessions.sort_sessions = SortMode::Name;
    let text = config.save_sections(&p, &[Section::Sessions]).unwrap();
    let loaded = Config::load(&p).unwrap().config;
    assert!((loaded.terminal.font_size - 17.0).abs() < 1e-9, "{text}");
    assert!(text.contains("# bigger"), "{text}");
    assert_eq!(
        loaded.keybindings.get("ctrl+shift+t").map(String::as_str),
        Some("tab.close")
    );
    assert_eq!(loaded.sessions.sort_sessions, SortMode::Name);
}

#[test]
fn old_sessions_order_is_ignored_with_a_warning() {
    // The manual session order moved to the server (`session.move`).
    let text = "[sessions]\nsort_tabs = \"name\"\norder = [\"b\", \"a\"]\n";
    let loaded = Config::parse(text).unwrap();
    assert_eq!(loaded.config.sessions.sort_tabs, SortMode::Name);
    assert_eq!(loaded.warnings.len(), 1);
    assert_eq!(loaded.warnings[0].path, "sessions.order");
    // Saving keeps the line as the user left it.
    let saved = loaded
        .config
        .render_sections(text, &[Section::Sessions])
        .unwrap();
    assert!(saved.contains("order = [\"b\", \"a\"]"), "{saved}");
}

#[test]
fn panel_section_round_trips_and_drops_the_old_width() {
    let mut config = Config::default();
    config.panel.tab = super::PanelTab::Git;
    config.panel.card = super::CardSide::Bottom;
    let text = config.render_sections("", &[Section::Panel]).unwrap();
    assert!(text.contains("[panel]"), "{text}");
    assert!(text.contains("tab = \"git\""), "{text}");
    assert!(text.contains("card = \"bottom\""), "{text}");
    assert_eq!(Config::parse(&text).unwrap().config.panel, config.panel);
    // A largura do antigo painel direito: aceita sem aviso, some no save.
    let old = "[panel]\nwidth = 480\n";
    let loaded = Config::parse(old).unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let text = loaded
        .config
        .render_sections(old, &[Section::Panel])
        .unwrap();
    assert!(!text.contains("width"), "{text}");
}
