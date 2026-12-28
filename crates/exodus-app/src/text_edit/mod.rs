//! Editor de texto reutilizável (notas agora; o editor de arquivos do M12
//! parte dele). Camadas separadas, de baixo para cima:
//!
//! - [`buffer`]: o texto numa rope (`ropey`), posições em bytes UTF-8,
//!   grafemas, palavras, linhas e UTF-16 para o IME. Sem GPUI.
//! - [`model`]: seleções (várias: Ctrl+D, Alt+clique), o diário de trocas,
//!   desfazer/refazer ([`history`]); `edit` (digitar, apagar, mover, IME) e
//!   [`ops`] (comentar, mover/duplicar linha, recuo, Ctrl+D, ir para
//!   linha). Sem GPUI.
//! - [`search`]: buscar no texto. Sem GPUI.
//! - [`layout`]: quebra de linha visual **incremental por linha** e
//!   posições x/linha, com as larguras vindas de fora ([`measure`]: mono
//!   caractere a caractere; proporcional moldada por linha, com cache).
//!   Sem GPUI.
//! - [`highlight`]: a trait do realce (quem usa diz as cores).
//! - [`keys`]: tecla → comando. Sem estado.
//! - `view`, `commands`, `input`, `ime`, `element`, `gutter`: a parte GPUI
//!   ([`TextEditor`]): teclado, mouse, IME e desenho (só as linhas
//!   visíveis são moldadas e realçadas). Com [`CodeOptions`] vira editor
//!   de código: números de linha, marcas do git, linha atual, recuo
//!   automático, sem quebra por padrão.
//!
//! Uso: `cx.new(|cx| TextEditor::new(texto, estilo, Box::new(realce), cx))`,
//! assine [`EditorEvent`] para saber quando o texto muda.

mod blink;
pub mod brackets;
pub mod buffer;
mod commands;
mod edit;
mod element;
mod guides;
mod gutter;
pub mod highlight;
pub mod history;
mod ime;
pub mod indent;
mod input;
pub mod keys;
pub mod layout;
pub mod measure;
pub mod model;
pub mod ops;
pub mod search;
mod view;

pub use view::{CodeOptions, EditorEvent, EditorStyle, LineMark, TextEditor};

/// Cor `0xRRGGBBAA` do GPUI.
#[must_use]
pub fn rgba_color(hex: u32) -> gpui::Hsla {
    gpui::rgba(hex).into()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ops;
