//! VS Code key text (`ctrl+shift+alt+meta+k`, `cmd+s`, `shift+alt+up`)
//! converted to the core [`Key`]. A chord sequence (`ctrl+k ctrl+c`) has
//! no equivalent: Exodus shortcuts are one chord.

use super::SkipReason;
use crate::keymap::Key;

/// Convert one VS Code key.
pub(super) fn convert(text: &str) -> Result<Key, SkipReason> {
    let text = text.trim();
    if text.split_whitespace().count() > 1 {
        return Err(SkipReason::Chord);
    }
    let mut words = split(&text.to_lowercase());
    if words.iter().any(|w| w.len() > 2 && w.starts_with('[')) {
        // Scan codes such as `ctrl+[KeyA]` depend on the layout.
        return Err(SkipReason::InvalidKey(format!("scan code `{text}`")));
    }
    for word in &mut words {
        if word == "cmd" {
            "super".clone_into(word);
        }
    }
    Key::parse(&words.join("+")).map_err(|e| SkipReason::InvalidKey(e.to_string()))
}

/// Split at `+`, keeping a literal `+` key (`ctrl++`, `ctrl+shift++`).
fn split(text: &str) -> Vec<String> {
    let (head, plus) = match text.strip_suffix("++") {
        Some(head) => (head, true),
        None if text == "+" => ("", true),
        None => (text, false),
    };
    let mut words: Vec<String> = head
        .split('+')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    if plus {
        words.push("+".to_owned());
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(key: &str) -> String {
        match convert(key) {
            Ok(k) => k.to_string(),
            Err(e) => format!("{e:?}"),
        }
    }

    #[test]
    fn converts_vscode_spellings() {
        assert_eq!(text("ctrl+shift+alt+meta+k"), "ctrl+alt+shift+super+k");
        assert_eq!(text("cmd+s"), "super+s");
        assert_eq!(text("shift+alt+up"), "alt+shift+up");
        assert_eq!(text("Ctrl+PageDown"), "ctrl+pagedown");
        assert_eq!(text("ctrl+="), "ctrl+=");
        assert_eq!(text("ctrl++"), "ctrl++");
        assert_eq!(text("ctrl+shift+-"), "ctrl+shift+-");
        assert_eq!(text("escape"), "escape");
        assert_eq!(text("win+e"), "super+e");
        assert_eq!(text("ctrl+f12"), "ctrl+f12");
        assert_eq!(text("ctrl+["), "ctrl+[");
    }

    #[test]
    fn chords_and_bad_keys_are_skipped() {
        assert_eq!(convert("ctrl+k ctrl+c"), Err(SkipReason::Chord));
        assert!(matches!(
            convert("ctrl+[KeyA]"),
            Err(SkipReason::InvalidKey(_))
        ));
        assert!(matches!(convert("shift+/"), Err(SkipReason::InvalidKey(_))));
        assert!(matches!(
            convert("ctrl+numpad_add"),
            Err(SkipReason::InvalidKey(_))
        ));
    }
}
