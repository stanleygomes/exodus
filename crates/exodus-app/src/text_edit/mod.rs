//! Editor de texto reutilizável (notas agora; o editor de arquivos do M12
//! parte dele). Camadas separadas, de baixo para cima:
//!
//! - [`buffer`]: o texto numa rope (`ropey`), posições em bytes UTF-8,
//!   grafemas, palavras, linhas e UTF-16 para o IME. Sem GPUI.
//! - [`model`]: seleção, edição, desfazer/refazer ([`history`]) e o texto
//!   em composição do IME. Sem GPUI.
//! - [`layout`]: quebra de linha visual e posições x/linha, com as
//!   larguras dos caracteres vindas de fora. Sem GPUI.
//! - [`highlight`]: a trait do realce (quem usa diz as cores).
//! - [`keys`]: tecla → comando. Sem estado.
//! - `view`, `input`, `ime`, `element`: a parte GPUI ([`TextEditor`]):
//!   teclado, mouse, IME e desenho (só as linhas visíveis são moldadas).
//!
//! Uso: `cx.new(|cx| TextEditor::new(texto, estilo, Box::new(realce), cx))`,
//! assine [`EditorEvent`] para saber quando o texto muda.

pub mod buffer;
mod element;
pub mod highlight;
pub mod history;
mod ime;
mod input;
pub mod keys;
pub mod layout;
pub mod model;
mod view;

pub use view::{EditorEvent, EditorStyle, TextEditor};

/// Cor `0xRRGGBBAA` do GPUI.
#[must_use]
pub fn rgba_color(hex: u32) -> gpui::Hsla {
    gpui::rgba(hex).into()
}

#[cfg(test)]
mod tests;
