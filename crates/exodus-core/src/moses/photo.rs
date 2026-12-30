//! A foto do agente: o arquivo escolhido vira um PNG quadrado na pasta dele
//! (`avatar-<tempo>.png`), recortado no centro e reduzido com um filtro bom,
//! para não sumir junto com o original nem chegar enorme à interface. O nome
//! muda a cada troca: quem mostra guarda a imagem pelo caminho.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::imageops::FilterType;

use super::{Home, MosesError};

/// As extensões que a interface sabe mostrar.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// O lado da cópia: sobra para o maior rosto (128 em tela 2x) e ainda é
/// leve de reduzir na hora de desenhar.
pub const SIDE: u32 = 512;

/// O começo do nome das cópias.
const PREFIX: &str = "avatar-";

/// Recorta o quadrado do centro e reduz para no máximo `side` de lado.
#[must_use]
pub fn square(photo: &image::DynamicImage, side: u32) -> image::RgbaImage {
    let (w, h) = (photo.width(), photo.height());
    let edge = w.min(h);
    let cut = photo.crop_imm((w - edge) / 2, (h - edge) / 2, edge, edge);
    let side = side.min(edge).max(1);
    image::imageops::resize(&cut.to_rgba8(), side, side, FilterType::Lanczos3)
}

impl Home {
    /// Grava `from` como a foto nova e apaga as anteriores. Devolve o
    /// caminho da cópia (o que vai no `[moses] avatar`).
    ///
    /// # Errors
    /// Arquivo que não é imagem, ou que não lê ou não grava.
    pub fn set_photo(&self, from: &Path) -> Result<PathBuf, MosesError> {
        let not_image = || MosesError::NotImage(from.display().to_string());
        let known = from
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .is_some_and(|e| EXTENSIONS.contains(&e.as_str()));
        if !known {
            return Err(not_image());
        }
        let photo = image::open(from).map_err(|_| not_image())?;
        std::fs::create_dir_all(self.dir()).map_err(|e| MosesError::io(self.dir(), e))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let to = self.dir().join(format!("{PREFIX}{stamp}.png"));
        square(&photo, SIDE)
            .save_with_format(&to, image::ImageFormat::Png)
            .map_err(|e| MosesError::io(&to, std::io::Error::other(e)))?;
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

    fn write_photo(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 10, 10]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn grava_a_foto_quadrada_e_troca_a_anterior() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let original = tmp.path().join("Eu.JPG");
        write_photo(&original, 1600, 900);
        let first = home.set_photo(&original).unwrap();
        assert_eq!(first.extension().unwrap(), "png");
        let saved = image::open(&first).unwrap();
        assert_eq!((saved.width(), saved.height()), (SIDE, SIDE));
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = home.set_photo(&original).unwrap();
        assert_ne!(first, second);
        assert!(!first.exists() && second.exists() && original.exists());
        home.clear_photo();
        assert!(!second.exists());
    }

    #[test]
    fn foto_pequena_nao_cresce() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let original = tmp.path().join("eu.png");
        write_photo(&original, 40, 60);
        let saved = image::open(home.set_photo(&original).unwrap()).unwrap();
        assert_eq!((saved.width(), saved.height()), (40, 40));
    }

    #[test]
    fn recusa_o_que_nao_e_imagem() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        for (name, bytes) in [("notas.txt", &b"x"[..]), ("falsa.png", b"nada")] {
            let file = tmp.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            assert!(matches!(
                home.set_photo(&file),
                Err(MosesError::NotImage(_))
            ));
        }
    }
}
