//! Aparência do editor de arquivos: o editor de texto em modo código com
//! a fonte mono do terminal e as cores do tema do terminal em uso (fundo,
//! texto, cursor e o realce).

use gpui::{App, Context, SharedString};

use super::lang::Lang;
use super::syntax::SyntaxTheme;
use super::tab::{Body, EditorTab};
use crate::settings::live::ActiveLook;
use crate::settings::themes::{TermTheme, exodus_dark, to_u32};
use crate::text_edit::{CodeOptions, EditorStyle};

/// O tema do terminal em uso (sem casca, o escuro embutido).
#[must_use]
pub fn active_theme(cx: &App) -> TermTheme {
    cx.try_global::<ActiveLook>()
        .map_or_else(exodus_dark, |l| l.0.theme.clone())
}

fn rgba(rgb: u32, alpha: u8) -> u32 {
    (rgb << 8) | u32::from(alpha)
}

/// Estilo do editor para a linguagem `lang` no tema `theme`.
#[must_use]
pub fn code_style(mono: &SharedString, theme: &TermTheme, lang: Option<Lang>) -> EditorStyle {
    let fg = to_u32(theme.foreground);
    let ansi = |i: u8, alpha: u8| rgba(theme.color(i).map_or(fg, to_u32), alpha);
    EditorStyle {
        font_family: mono.clone(),
        font_size: 13.0,
        line_height: 20.0,
        padding: 8.0,
        background: rgba(to_u32(theme.background), 0xff),
        text: rgba(fg, 0xff),
        caret: theme
            .cursor
            .map_or(rgba(fg, 0xff), |c| rgba(to_u32(c), 0xff)),
        selection: ansi(4, 0x55),
        placeholder: None,
        placeholder_color: rgba(fg, 0x80),
        indent: indent_for(lang),
        single_line: false,
        code: Some(CodeOptions {
            gutter_text: rgba(fg, 0x55),
            gutter_current: rgba(fg, 0xcc),
            current_line: rgba(fg, 0x0b),
            added: ansi(2, 0xff),
            modified: ansi(4, 0xff),
            removed: ansi(1, 0xff),
            guide: rgba(fg, 0x1c),
            bracket: rgba(fg, 0x70),
            found: ansi(3, 0x40),
            found_current: ansi(3, 0x90),
            comment: lang.and_then(Lang::comment),
            openers: lang.map_or("{([", Lang::openers),
            keymap_driven: true,
        }),
    }
}

/// O Tab de cada linguagem (Go e Makefile pedem tab de verdade).
#[must_use]
pub const fn indent_for(lang: Option<Lang>) -> &'static str {
    match lang {
        Some(Lang::Go) => "\t",
        Some(Lang::Rust | Lang::Python | Lang::Java | Lang::Php | Lang::C | Lang::Cpp) => "    ",
        Some(Lang::Sql | Lang::Dockerfile) => "    ",
        _ => "  ",
    }
}

/// Cores do realce no tema em uso.
#[must_use]
pub fn syntax_theme(cx: &App) -> SyntaxTheme {
    SyntaxTheme::from_term(&active_theme(cx))
}

impl EditorTab {
    /// O tema do terminal mudou com a aba aberta (modo claro/escuro ou
    /// outro tema): cores e realce novos, sem reabrir.
    pub(super) fn follow_theme(&self, theme: &TermTheme, cx: &mut Context<Self>) {
        let Body::Ready(ed) = &self.body else { return };
        let st = code_style(&self.mono, theme, self.lang);
        let old = ed.read(cx).style();
        if (old.background, old.text, old.caret) == (st.background, st.text, st.caret) {
            return;
        }
        ed.update(cx, |e, cx| e.set_style(st, cx));
        self.load_syntax(ed, cx);
    }
}
