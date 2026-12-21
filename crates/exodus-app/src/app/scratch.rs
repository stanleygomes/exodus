//! Rascunhos que o Exodus cria para abrir no cartão (dono, 2026-12-19): o
//! JSON ou XML selecionado no terminal, formatado, e o JWT decodificado. Ficam na pasta de cache
//! (`~/.cache/exodus/scratch`), com nome pela hora: dá para salvar,
//! editar e comparar como qualquer arquivo.

use std::path::{Path, PathBuf};

use exodus_core::format::{self, Lang, jwt};
use gpui::{Context, Window};

use super::Root;

impl Root {
    /// Formata a seleção e abre num rascunho no cartão ao lado dos
    /// terminais.
    pub(super) fn open_formatted(
        &mut self,
        lang: Lang,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(pretty) = format::pretty(lang, text.trim()) else {
            return;
        };
        let ext = if lang == Lang::Xml { "xml" } else { "json" }; // no-i18n: extensão
        match write_scratch("selection", ext, &pretty) {
            Ok(path) => self.open_file_card(path, None, window, cx),
            Err(e) => tracing::warn!(error = %e, "rascunho formatado não gravou"),
        }
    }
}

impl Root {
    /// Decodifica o JWT e abre header e claims num rascunho no cartão.
    pub(super) fn open_jwt(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(token) = jwt::decode(text) else {
            return;
        };
        let now = crate::git_panel::history::now();
        match write_scratch("jwt", "jsonc", &crate::readable::jwt_text(&token, now)) {
            Ok(path) => self.open_file_card(path, None, window, cx),
            Err(e) => tracing::warn!(error = %e, "rascunho do JWT não gravou"),
        }
    }
}

/// Rascunho parado há mais que isto é apagado na gravação do próximo.
const KEEP: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// Grava `text` num rascunho novo `{name}-{hora}.{ext}`. A seleção pode
/// ser um token ou uma resposta com segredo: pasta e arquivo só do dono,
/// e os rascunhos antigos saem.
pub(super) fn write_scratch(name: &str, ext: &str, text: &str) -> std::io::Result<PathBuf> {
    let paths = exodus_core::config::Paths::from_env().map_err(std::io::Error::other)?;
    write_in(&paths.cache_dir().join("scratch"), name, ext, text)
}

fn write_in(dir: &Path, name: &str, ext: &str, text: &str) -> std::io::Result<PathBuf> {
    crate::private::dir(dir)?;
    let now = std::time::SystemTime::now();
    sweep(dir, now);
    let stamp = now
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let path = dir.join(format!("{name}-{stamp}.{ext}")); // no-i18n: nome de arquivo
    crate::private::write_new(&path, text.as_bytes())?;
    Ok(path)
}

/// Apaga os rascunhos sem mudança há mais de [`KEEP`] (editar um conta
/// como mudança). Falha aqui não impede o rascunho novo.
fn sweep(dir: &Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let old = entry
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|m| m.modified().ok())
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > KEEP);
        if old && let Err(e) = std::fs::remove_file(entry.path()) {
            tracing::debug!(error = %e, "rascunho antigo não saiu");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    #[test]
    fn rascunho_so_do_dono_e_os_antigos_saem() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("scratch");
        let first = write_in(&dir, "jwt", "jsonc", "{}").unwrap();
        assert_eq!(std::fs::metadata(&first).unwrap().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        sweep(&dir, std::time::SystemTime::now());
        assert!(first.exists(), "rascunho de agora fica");
        sweep(&dir, std::time::SystemTime::now() + KEEP * 2);
        assert!(!first.exists(), "rascunho antigo sai");
    }
}
