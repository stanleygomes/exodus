//! Arrastar uma linha da aba Arquivos para o terminal cola o caminho
//! (dono, 2026-12-28). O arrasto leva o mesmo `ExternalPaths` de um
//! arquivo vindo do gerenciador de arquivos, então o terminal trata igual:
//! escapa para o shell no host local e manda pelo Rex num remoto.

use std::path::PathBuf;

use gpui::{
    Context, ExternalPaths, IntoElement, ParentElement, Render, SharedString, Styled, Window, div,
    px,
};

use crate::app::theme::{self, TEXT};

/// O que o arrasto carrega: o caminho da linha.
#[must_use]
pub fn payload(path: PathBuf) -> ExternalPaths {
    ExternalPaths(vec![path].into())
}

/// O nome que acompanha o mouse durante o arrasto.
pub struct FileGhost(pub SharedString);

impl Render for FileGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(theme::with_alpha(theme::FLOAT_TINT, theme::FLOAT_OPACITY))
            .border_1()
            .border_color(theme::color(theme::FLOAT_BORDER))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .child(self.0.clone())
    }
}
