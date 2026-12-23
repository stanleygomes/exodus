//! Changing `[keybindings]` from the Shortcuts screen: record a key for an
//! action, free a key and go back to the defaults. Every function takes the
//! raw table and returns the new one, keeping only what differs from the
//! defaults (the same rule as the VS Code import).

use std::collections::BTreeMap;

use super::{Action, Key, default_bindings};

/// The raw table with `key` doing `action`: other spellings of the same
/// key are dropped, and an entry equal to the key's default only removes
/// the override. [`Action::None`] frees the key.
#[must_use]
pub fn put(raw: &BTreeMap<String, String>, key: Key, action: Action) -> BTreeMap<String, String> {
    let mut out = raw.clone();
    out.retain(|text, _| Key::parse(text).ok() != Some(key));
    if action != default_of(key) {
        out.insert(key.to_string(), action.name());
    }
    out
}

/// `action` moves from `old` (or from no key) to `new`. The old key is
/// freed; whatever `new` did before is replaced.
#[must_use]
pub fn rebind(
    raw: &BTreeMap<String, String>,
    action: Action,
    old: Option<Key>,
    new: Key,
) -> BTreeMap<String, String> {
    let freed = match old {
        Some(old) if old != new => put(raw, old, Action::None),
        _ => raw.clone(),
    };
    put(&freed, new, action)
}

/// `action` back to its default keys: its own overrides go away, and so do
/// the ones on its default keys (freed or taken by another action).
#[must_use]
pub fn reset(raw: &BTreeMap<String, String>, action: Action) -> BTreeMap<String, String> {
    let defaults: Vec<Key> = default_bindings()
        .into_iter()
        .filter(|(_, a)| *a == action)
        .map(|(k, _)| k)
        .collect();
    let name = action.name();
    let mut out = raw.clone();
    out.retain(|text, value| {
        let on_default = Key::parse(text).is_ok_and(|k| defaults.contains(&k));
        *value != name && !on_default
    });
    out
}

fn default_of(key: Key) -> Action {
    default_bindings()
        .into_iter()
        .find(|(k, _)| *k == key)
        .map_or(Action::None, |(_, a)| a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Keymap;

    fn key(text: &str) -> Key {
        Key::parse(text).unwrap()
    }

    fn raw(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, a)| ((*k).to_owned(), (*a).to_owned()))
            .collect()
    }

    #[test]
    fn trocar_a_tecla_libera_a_antiga_e_grava_so_a_diferenca() {
        let out = rebind(
            &BTreeMap::new(),
            Action::TabNew,
            Some(key("ctrl+t")),
            key("ctrl+shift+y"),
        );
        assert_eq!(out, raw(&[("ctrl+shift+y", "tab.new"), ("ctrl+t", "none")]));
        let map = Keymap::from_overrides(&out);
        assert!(map.issues().is_empty());
        assert_eq!(map.lookup(&key("ctrl+shift+y")), Some(Action::TabNew));
        assert_eq!(map.lookup(&key("ctrl+t")), None);
    }

    #[test]
    fn voltar_para_a_tecla_padrao_limpa_o_arquivo() {
        let start = raw(&[("ctrl+shift+y", "tab.new"), ("ctrl+t", "none")]);
        let out = rebind(
            &start,
            Action::TabNew,
            Some(key("ctrl+shift+y")),
            key("ctrl+t"),
        );
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn tecla_ocupada_passa_para_a_nova_acao() {
        let out = rebind(&BTreeMap::new(), Action::TabReopen, None, key("ctrl+t"));
        assert_eq!(out, raw(&[("ctrl+t", "tab.reopen")]));
        let map = Keymap::from_overrides(&out);
        assert_eq!(map.lookup(&key("ctrl+t")), Some(Action::TabReopen));
    }

    #[test]
    fn outra_grafia_da_mesma_tecla_nao_vira_conflito() {
        let start = raw(&[("Ctrl+Shift+Y", "copy")]);
        let out = put(&start, key("ctrl+shift+y"), Action::Paste);
        assert_eq!(out, raw(&[("ctrl+shift+y", "paste")]));
    }

    #[test]
    fn liberar_tecla_sem_padrao_so_apaga_a_entrada() {
        let start = raw(&[("ctrl+shift+y", "tab.new")]);
        assert!(put(&start, key("ctrl+shift+y"), Action::None).is_empty());
    }

    #[test]
    fn restaurar_tira_so_o_que_mexe_na_acao() {
        let start = raw(&[
            ("ctrl+shift+y", "tab.new"),
            ("ctrl+t", "copy"),
            ("alt+1", "none"),
        ]);
        let out = reset(&start, Action::TabNew);
        assert_eq!(out, raw(&[("alt+1", "none")]));
        assert_eq!(
            Keymap::from_overrides(&out).lookup(&key("ctrl+t")),
            Some(Action::TabNew)
        );
    }
}
