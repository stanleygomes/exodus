//! A foto do agente: o arquivo escolhido é copiado para a pasta dele
//! (`avatar-<tempo>.<ext>`), para não sumir junto com o original. O nome
//! muda a cada troca: quem mostra guarda a imagem pelo caminho.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Home, MosesError};

/// As extensões que a interface sabe mostrar.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// O começo do nome das cópias.
const PREFIX: &str = "avatar-";

impl Home {
    /// Copia `from` como a foto nova e apaga as anteriores. Devolve o
    /// caminho da cópia (o que vai no `[moses] avatar`).
    ///
    /// # Errors
    /// Arquivo que não é imagem, ou que não lê ou não grava.
    pub fn set_photo(&self, from: &Path) -> Result<PathBuf, MosesError> {
        let ext = from
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| EXTENSIONS.contains(&e.as_str()))
            .ok_or_else(|| MosesError::NotImage(from.display().to_string()))?;
        std::fs::create_dir_all(self.dir()).map_err(|e| MosesError::io(self.dir(), e))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let to = self.dir().join(format!("{PREFIX}{stamp}.{ext}"));
        std::fs::copy(from, &to).map_err(|e| MosesError::io(from, e))?;
        self.remove_photos(Some(&to));
        Ok(to)
    }

    /// Volta ao rosto padrão: apaga as cópias.
    pub fn clear_photo(&self) {
        self.remove_photos(None);
    }

    /// Apaga as cópias, menos `keep`.
    fn remove_photos(&self, keep: Option<&Path>) {
        let Ok(entries) = std::fs::read_dir(self.dir()) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let ours = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(PREFIX));
            if ours && Some(path.as_path()) != keep {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copia_a_foto_e_troca_a_anterior() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let original = tmp.path().join("Eu.JPG");
        std::fs::write(&original, b"jpg").unwrap();
        let first = home.set_photo(&original).unwrap();
        assert_eq!(first.extension().unwrap(), "jpg");
        assert_eq!(std::fs::read(&first).unwrap(), b"jpg");
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = home.set_photo(&original).unwrap();
        assert_ne!(first, second);
        assert!(!first.exists() && second.exists() && original.exists());
        home.clear_photo();
        assert!(!second.exists());
    }

    #[test]
    fn recusa_o_que_nao_e_imagem() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let text = tmp.path().join("notas.txt");
        std::fs::write(&text, b"x").unwrap();
        assert!(matches!(
            home.set_photo(&text),
            Err(MosesError::NotImage(_))
        ));
    }
}
