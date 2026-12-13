//! M13 sem janela: importar do VS Code grava só o `[keybindings]` (o resto
//! do `config.toml` intacto), "Editar atalhos" cria a seção e salvar pelo
//! editor do Exodus (o mesmo `file::save` da aba) recarrega o mapa pelo
//! `ConfigWatcher`, com os erros indo para a tela e para a aba. Tudo em
//! pastas temporárias: nunca o `~/.config` real.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::path::PathBuf;
use std::time::Duration;

use exodus_app::editor::file;
use exodus_app::settings::import::{ImportState, List};
use exodus_app::settings::shortcuts::file_notice;
use exodus_app::settings::store::Store;
use exodus_core::config::{Paths, Section};
use exodus_core::keymap::import::{ensure_keybindings_section, find_sources, read_plan};
use exodus_core::keymap::{Action, EditorAction, Key};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("exodus-m13-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const HAND: &str = "# meu config\n[terminal]\nfont_size = 15 # grande\n\n\
                    [panel]\nwidth = 400\n";

const VSCODE: &str = r#"// keybindings.json de verdade tem comentário
[
    { "key": "ctrl+alt+s", "command": "workbench.action.files.save" },
    { "key": "ctrl+k", "command": "workbench.action.togglePanel" },
    { "key": "ctrl+shift+t", "command": "workbench.action.reopenClosedEditor" },
    { "key": "ctrl+k ctrl+c", "command": "editor.action.addCommentLine" },
]"#;

#[test]
fn importar_grava_so_keybindings_e_protege_o_terminal() {
    let dir = temp_dir("import");
    let paths = Paths::under(&dir);
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), HAND).unwrap();
    let user = dir.join("config/Code/User");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("keybindings.json"), VSCODE).unwrap();
    let (mut store, _rx) = Store::open(Some(paths.clone()));
    let sources = find_sources(paths.config_dir().parent().unwrap());
    assert_eq!(sources.len(), 1);
    let mut state = ImportState::new(sources.clone());
    state.set_plan(0, Ok(read_plan(&sources[0], store.keymap()).unwrap()));
    state.set_all(List::Conflicts, true);
    state.set_all(List::Ready, true);
    let merged = state.merged(&store.config().keybindings);
    assert!(
        !merged.contains_key("ctrl+k"),
        "Ctrl+K sem confirmação: fora"
    );
    let changed = store.edit(|c| c.keybindings = merged);
    assert_eq!(changed, vec![Section::Keybindings]);
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(text.starts_with(HAND), "{text}");
    assert!(text.contains("\"ctrl+alt+s\" = \"editor.save\""), "{text}");
    assert!(text.contains("\"ctrl+shift+t\" = \"tab.reopen\""), "{text}");
    let key = |k: &str| Key::parse(k).unwrap();
    assert_eq!(store.keymap().lookup(&key("ctrl+k")), None);
    assert_eq!(
        store.keymap().lookup(&key("ctrl+alt+s")),
        Some(Action::Editor(EditorAction::Save))
    );
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn salvar_pelo_editor_recarrega_o_mapa() {
    let dir = temp_dir("edit");
    let paths = Paths::under(&dir);
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), HAND).unwrap();
    let (mut store, rx) = Store::open(Some(paths.clone()));
    let rx = rx.unwrap();
    let line = ensure_keybindings_section(&paths).unwrap();
    let created = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(created.starts_with(HAND));
    assert_eq!(
        created.lines().nth(line as usize - 1),
        Some("[keybindings]")
    );
    // A aba grava como o Ctrl+S dela (temporário + rename).
    let stamp = match file::load(&paths.config_file()).unwrap() {
        file::Loaded::Text { stamp, .. } => stamp,
        other => panic!("{other:?}"),
    };
    let edited = format!("{created}\"ctrl+alt+y\" = \"tab.new\"\n\"ctrl+alt+z\" = \"voar\"\n");
    file::save(&paths.config_file(), &edited, Some(&stamp), false).unwrap();
    let key = Key::parse("ctrl+alt+y").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while store.keymap().lookup(&key).is_none() {
        assert!(std::time::Instant::now() < deadline, "não recarregou");
        if let Ok(change) = rx.recv_timeout(Duration::from_millis(200)) {
            store.external(change);
        }
    }
    assert_eq!(store.keymap().lookup(&key), Some(Action::TabNew));
    let notice = file_notice(store.issues(), store.warnings()).unwrap();
    assert!(notice.contains("\"voar\""), "{notice}");
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}
