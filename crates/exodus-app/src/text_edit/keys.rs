//! Tecla → comando do editor, sem estado (testado sem janela). Texto comum
//! não passa por aqui: vem pelo input handler (IME).

use gpui::Keystroke;

/// O que uma tecla pede ao editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// ←, com Shift (`extend`) e/ou Ctrl (`word`).
    Left {
        /// Estende a seleção.
        extend: bool,
        /// Pula palavra.
        word: bool,
    },
    /// →.
    Right {
        /// Estende a seleção.
        extend: bool,
        /// Pula palavra.
        word: bool,
    },
    /// ↑ (linha da tela).
    Up {
        /// Estende a seleção.
        extend: bool,
    },
    /// ↓.
    Down {
        /// Estende a seleção.
        extend: bool,
    },
    /// Home (`doc` = Ctrl: começo do texto).
    Home {
        /// Estende a seleção.
        extend: bool,
        /// Começo do texto.
        doc: bool,
    },
    /// End (`doc` = Ctrl: fim do texto).
    End {
        /// Estende a seleção.
        extend: bool,
        /// Fim do texto.
        doc: bool,
    },
    /// Page Up.
    PageUp {
        /// Estende a seleção.
        extend: bool,
    },
    /// Page Down.
    PageDown {
        /// Estende a seleção.
        extend: bool,
    },
    /// Backspace (`word` = Ctrl).
    Backspace {
        /// A palavra anterior.
        word: bool,
    },
    /// Delete (`word` = Ctrl).
    Delete {
        /// Até o fim da palavra.
        word: bool,
    },
    /// Enter.
    Newline,
    /// Tab.
    Indent,
    /// Ctrl+A.
    SelectAll,
    /// Ctrl+C.
    Copy,
    /// Ctrl+X.
    Cut,
    /// Ctrl+V.
    Paste,
    /// Ctrl+Z.
    Undo,
    /// Ctrl+Shift+Z ou Ctrl+Y.
    Redo,
    /// Esc.
    Escape,
    /// Shift+Tab: tira um nível de recuo.
    Outdent,
    /// Alt+↑/↓: move as linhas.
    MoveLines {
        /// Para cima.
        up: bool,
    },
    /// Shift+Alt+↑/↓: duplica as linhas.
    CopyLines {
        /// Acima.
        up: bool,
    },
    /// Ctrl+/: comenta ou descomenta.
    ToggleComment,
    /// Ctrl+D: próxima ocorrência.
    SelectNext,
    /// Alt+Z: quebra de linha.
    ToggleWrap,
}

impl Command {
    /// Muda o texto (não vale em só leitura).
    #[must_use]
    pub const fn edits(self) -> bool {
        matches!(
            self,
            Self::Backspace { .. }
                | Self::Delete { .. }
                | Self::Newline
                | Self::Indent
                | Self::Outdent
                | Self::Cut
                | Self::Paste
                | Self::Undo
                | Self::Redo
                | Self::MoveLines { .. }
                | Self::CopyLines { .. }
                | Self::ToggleComment
        )
    }

    /// Vem do mapa de atalhos redefinível no editor de código (lá a
    /// tecla fixa não vale, para o usuário poder trocar ou liberar).
    #[must_use]
    pub const fn from_keymap(self) -> bool {
        matches!(
            self,
            Self::Undo
                | Self::Redo
                | Self::PageUp { .. }
                | Self::PageDown { .. }
                | Self::Home { .. }
                | Self::End { .. }
                | Self::Left { word: true, .. }
                | Self::Right { word: true, .. }
        )
    }
}

/// O comando da tecla, se ela for do editor.
#[must_use]
pub fn command(k: &Keystroke) -> Option<Command> {
    let m = &k.modifiers;
    if m.alt || m.platform {
        return None;
    }
    let (extend, ctrl) = (m.shift, m.control);
    if ctrl && let Some(c) = ctrl_command(&k.key, extend) {
        return Some(c);
    }
    Some(match k.key.as_str() {
        "left" => Command::Left { extend, word: ctrl },
        "right" => Command::Right { extend, word: ctrl },
        "up" if !ctrl => Command::Up { extend },
        "down" if !ctrl => Command::Down { extend },
        "home" => Command::Home { extend, doc: ctrl },
        "end" => Command::End { extend, doc: ctrl },
        "pageup" if !ctrl => Command::PageUp { extend },
        "pagedown" if !ctrl => Command::PageDown { extend },
        "backspace" => Command::Backspace { word: ctrl },
        "delete" => Command::Delete { word: ctrl },
        "enter" if !ctrl => Command::Newline,
        "tab" if !ctrl && !extend => Command::Indent,
        "escape" => Command::Escape,
        _ => return None,
    })
}

fn ctrl_command(key: &str, shift: bool) -> Option<Command> {
    Some(match (key, shift) {
        ("a", false) => Command::SelectAll,
        ("c", false) | ("insert", false) => Command::Copy,
        ("x", false) => Command::Cut,
        ("v", false) => Command::Paste,
        ("z", false) => Command::Undo,
        ("z", true) | ("y", false) => Command::Redo,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(text: &'static str) -> Option<Command> {
        command(&Keystroke::parse(text).unwrap())
    }

    #[test]
    fn teclas_do_editor() {
        assert_eq!(
            cmd("shift-left"),
            Some(Command::Left {
                extend: true,
                word: false
            })
        );
        assert_eq!(
            cmd("ctrl-shift-right"),
            Some(Command::Right {
                extend: true,
                word: true
            })
        );
        assert_eq!(
            cmd("ctrl-home"),
            Some(Command::Home {
                extend: false,
                doc: true
            })
        );
        assert_eq!(
            cmd("ctrl-backspace"),
            Some(Command::Backspace { word: true })
        );
        assert_eq!(cmd("ctrl-z"), Some(Command::Undo));
        assert_eq!(cmd("ctrl-shift-z"), Some(Command::Redo));
        assert_eq!(cmd("ctrl-y"), Some(Command::Redo));
        assert_eq!(cmd("enter"), Some(Command::Newline));
    }

    #[test]
    fn texto_e_atalhos_de_fora_nao_sao_do_editor() {
        assert_eq!(cmd("a"), None, "texto vem pelo IME");
        assert_eq!(cmd("ctrl-shift-e"), None);
        assert_eq!(cmd("alt-left"), None);
        assert_eq!(cmd("ctrl-enter"), None);
    }
}
