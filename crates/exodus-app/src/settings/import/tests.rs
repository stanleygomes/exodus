use std::collections::BTreeMap;

use exodus_core::keymap::Keymap;
use exodus_core::keymap::import::plan;

use super::*;

const FILE: &str = r#"[
    // takes the shell's Ctrl+K and Ctrl+L
    { "key": "ctrl+k", "command": "workbench.action.togglePanel" },
    { "key": "ctrl+l", "command": "workbench.action.quickOpen", "when": "terminalFocus" },
    { "key": "ctrl+alt+s", "command": "workbench.action.files.save" },
    { "key": "ctrl+shift+t", "command": "workbench.action.reopenClosedEditor" },
    { "key": "ctrl+k ctrl+s", "command": "workbench.action.files.saveAll" },
]"#;

fn state() -> ImportState {
    let mut s = ImportState::new(Vec::new());
    s.set_plan(0, Ok(plan(FILE, &Keymap::defaults()).unwrap()));
    s
}

fn index(s: &ImportState, list: List, key: &str) -> usize {
    s.entries(list)
        .iter()
        .position(|e| e.key.to_string() == key)
        .unwrap()
}

#[test]
fn teclas_do_terminal_comecam_desmarcadas_e_pedem_confirmacao() {
    let mut s = state();
    let k = index(&s, List::Ready, "ctrl+k");
    let save = index(&s, List::Ready, "ctrl+alt+s");
    assert_eq!(s.mark(List::Ready, k), Mark::Off);
    assert_eq!(s.mark(List::Ready, save), Mark::On);
    assert_eq!(
        s.mark(List::Conflicts, 0),
        Mark::Off,
        "conflito começa em manter"
    );
    let only_save = s.merged(&BTreeMap::new());
    assert_eq!(only_save.len(), 1);
    assert_eq!(only_save["ctrl+alt+s"], "editor.save");
    s.toggle(List::Ready, k);
    assert_eq!(s.mark(List::Ready, k), Mark::Asking, "só pergunta");
    assert!(!s.merged(&BTreeMap::new()).contains_key("ctrl+k"));
    s.confirm(List::Ready, k);
    assert_eq!(s.merged(&BTreeMap::new())["ctrl+k"], "panel.toggle");
    s.toggle(List::Ready, k);
    assert_eq!(s.mark(List::Ready, k), Mark::Off);
    assert!(guard_text(&s.entries(List::Ready)[k]).contains("Ctrl+K"));
}

#[test]
fn todos_nao_liga_tecla_do_terminal() {
    let mut s = state();
    let k = index(&s, List::Ready, "ctrl+k");
    let l = index(&s, List::Ready, "ctrl+l");
    s.set_all(List::Ready, false);
    assert_eq!(s.chosen_count(), 0);
    s.set_all(List::Ready, true);
    assert_eq!(s.mark(List::Ready, k), Mark::Off);
    assert_eq!(s.mark(List::Ready, l), Mark::Off);
    s.toggle(List::Ready, l);
    s.confirm(List::Ready, l);
    s.set_all(List::Ready, true);
    assert_eq!(s.mark(List::Ready, l), Mark::On, "confirmada fica");
    s.set_all(List::Conflicts, true);
    let merged = s.merged(&BTreeMap::new());
    assert_eq!(merged["ctrl+shift+t"], "tab.reopen");
    assert_eq!(merged["ctrl+l"], "session.switch");
    assert!(!merged.contains_key("ctrl+k"));
}

#[test]
fn textos_da_previa() {
    let s = state();
    let save = &s.entries(List::Ready)[index(&s, List::Ready, "ctrl+alt+s")];
    assert_eq!(entry_text(save), "Ctrl+Alt+S → Salvar o arquivo (global)");
    let conflict = &s.entries(List::Conflicts)[0];
    assert_eq!(current_text(conflict), "hoje: Nova aba");
    let chord = s
        .skipped()
        .iter()
        .find(|x| x.key == "ctrl+k ctrl+s")
        .unwrap();
    assert!(skipped_text(chord).contains("sequência de teclas"));
}

#[test]
fn erro_de_leitura_limpa_a_previa() {
    let mut s = state();
    s.set_plan(1, Err("ruim".into()));
    assert_eq!(s.chosen, Some(1));
    assert!(s.entries(List::Ready).is_empty() && s.skipped().is_empty());
    assert_eq!(s.error.as_deref(), Some("ruim"));
}
