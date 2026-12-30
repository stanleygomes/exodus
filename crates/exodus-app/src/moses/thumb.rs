//! A foto do agente no tamanho em que vai aparecer. A GPU reduz a imagem
//! sem suavizar, e uma foto grande num círculo de 22 px perde o traço; por
//! isso ela é reduzida aqui, com filtro bom, para os pixels exatos da tela.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use exodus_core::moses::photo;
use gpui::{ImageCacheError, RenderImage, SharedString};

type Cache = HashMap<(PathBuf, u32), Arc<RenderImage>>;

/// O que já foi reduzido (poucas entradas: uma por foto e tamanho).
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Fotos guardadas no máximo: troca de foto não acumula para sempre.
const MAX: usize = 16;

/// A foto em `side` pixels de lado (do cache ou reduzida agora).
pub(super) fn thumb(path: &Path, side: f32) -> Result<Arc<RenderImage>, ImageCacheError> {
    let px = side.round().clamp(1.0, 4096.0) as u32;
    let key = (path.to_path_buf(), px);
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(image) = map.get(&key) {
        return Ok(image.clone());
    }
    let image = Arc::new(render(path, px)?);
    if map.len() >= MAX {
        map.clear();
    }
    map.insert(key, image.clone());
    Ok(image)
}

fn render(path: &Path, px: u32) -> Result<RenderImage, ImageCacheError> {
    let decoded =
        image::open(path).map_err(|e| ImageCacheError::Asset(SharedString::from(e.to_string())))?;
    let mut rgba = photo::square(&decoded, px);
    // a GPU do gpui lê BGRA
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(RenderImage::new(vec![image::Frame::new(rgba)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduz_para_o_tamanho_pedido_e_guarda() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("eu.png");
        image::RgbaImage::from_pixel(300, 200, image::Rgba([255, 0, 0, 255]))
            .save(&file)
            .unwrap();
        let first = thumb(&file, 43.6).unwrap();
        let size = first.size(0);
        assert_eq!((size.width.0, size.height.0), (44, 44));
        assert_eq!(&first.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
        let again = thumb(&file, 44.0).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert!(thumb(&tmp.path().join("nada.png"), 22.0).is_err());
    }
}
