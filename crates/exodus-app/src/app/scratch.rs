//! Rascunhos que o Exodus cria para abrir no cartão (dono, 2026-12-19): o
//! JSON selecionado no terminal, formatado. Ficam na pasta de cache
//! (`~/.cache/exodus/scratch`), com nome pela hora: dá para salvar,
//! editar e comparar como qualquer arquivo.

use std::path::PathBuf;

use exodus_core::format::{Indent, json};
use gpui::{Context, Window};

use super::Root;

impl Root {
    /// Formata o JSON e abre num rascunho no cartão ao lado dos terminais.
    pub(super) fn open_formatted_json(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(pretty) = json::pretty(text, Indent::Spaces(2)) else {
            return;
        };
        match write_scratch("json", &pretty) {
            Ok(path) => self.open_file_card(path, None, window, cx),
            Err(e) => tracing::warn!(error = %e, "rascunho do JSON não gravou"),
        }
    }
}

/// Grava `text` num rascunho novo com a extensão `ext`.
fn write_scratch(ext: &str, text: &str) -> std::io::Result<PathBuf> {
    let paths = exodus_core::config::Paths::from_env().map_err(std::io::Error::other)?;
    let dir = paths.cache_dir().join("scratch");
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = dir.join(format!("selection-{stamp}.{ext}")); // no-i18n: nome de arquivo
    std::fs::write(&path, text)?;
    Ok(path)
}
