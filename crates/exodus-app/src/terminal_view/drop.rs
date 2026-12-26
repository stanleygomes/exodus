//! Soltar arquivo no terminal (dono, 2026-12-15): com o arquivo arrastado
//! por cima, o terminal ganha um véu e borda no destaque; ao soltar, o
//! caminho completo entra como texto colado (escapado para o shell, um
//! espaço no fim, como nos outros terminais). Vários arquivos vão juntos,
//! separados por espaço. Num host remoto o caminho daqui não existe lá: os
//! arquivos vão pelo Rex e ele digita os caminhos de lá (ver `upload`).

use std::path::PathBuf;

use gpui::{
    Context, ExternalPaths, InteractiveElement, IntoElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use super::TerminalView;
use crate::app::theme::{self, ACCENT, PANE_RADIUS};

impl TerminalView {
    /// A área de soltar por cima do terminal: transparente até um arquivo
    /// chegar nela.
    pub(super) fn drop_zone(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("file-drop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded_b(px(PANE_RADIUS - 1.0))
            .drag_over::<ExternalPaths>(|st, _, _, _| {
                st.bg(theme::with_alpha(ACCENT >> 8, 0.10))
                    .border_2()
                    .border_color(theme::color(ACCENT))
            })
            .on_drop(cx.listener(Self::on_file_drop))
            // Cobre o terminal inteiro: o mouse saiu dele, o sublinhado e
            // o endereço do link saem junto.
            .on_hover(cx.listener(|v, over: &bool, _, cx| {
                if !*over {
                    v.leave_links(cx);
                }
            }))
    }

    fn on_file_drop(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_local() {
            window.focus(&self.focus, cx);
            self.upload_paths(paths.paths().to_vec(), cx);
            return;
        }
        let text = drop_text(paths.paths());
        if text.is_empty() {
            return;
        }
        window.focus(&self.focus, cx);
        self.paste_text(&text, cx);
    }
}

/// Os caminhos como o shell lê, separados por espaço e com um no fim.
/// Nenhum caminho = texto vazio.
fn drop_text(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for p in paths {
        out.push_str(&quote(&p.to_string_lossy()));
        out.push(' ');
    }
    out
}

/// Escapa para o shell: caminho só com caracteres seguros vai como está;
/// o resto vai entre aspas simples (a aspa simples vira `'\''`).
fn quote(s: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-~".contains(c);
    if !s.is_empty() && s.chars().all(safe) {
        return s.to_owned();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caminho_simples_vai_como_esta() {
        let paths = [PathBuf::from("/home/u/doc.txt")];
        assert_eq!(drop_text(&paths), "/home/u/doc.txt ");
    }

    #[test]
    fn espaco_e_aspa_sao_escapados() {
        assert_eq!(quote("/tmp/meu arquivo.pdf"), "'/tmp/meu arquivo.pdf'");
        assert_eq!(quote("/tmp/it's"), r"'/tmp/it'\''s'");
        assert_eq!(quote("/tmp/ação.md"), "'/tmp/ação.md'");
    }

    #[test]
    fn mais_de_um_arquivo_separado_por_espaco() {
        let paths = [PathBuf::from("/a"), PathBuf::from("/b c")];
        assert_eq!(drop_text(&paths), "/a '/b c' ");
        assert_eq!(drop_text(&[]), "");
    }
}
