//! Colar imagem (dono, 2026-12-14): o Claude Code lê a imagem da área de
//! transferência sozinho, mas roda dentro do Rex, que quase sempre sobe
//! sem `DISPLAY`/`WAYLAND_DISPLAY` (serviço do systemd antes do login) e
//! diz "no image in clipboard". O Exodus está na sessão gráfica: lê a
//! imagem, grava num arquivo e cola o caminho, que o Claude Code (e os
//! outros agentes) anexam como imagem. Sem nada para configurar.
//!
//! Em host remoto o caminho daqui não existe lá: a imagem vai pelo Rex para
//! a máquina do terminal (ver `upload`).

use std::path::{Path, PathBuf};

use exodus_proto::UploadSource;
use gpui::{App, ClipboardEntry, Context, Image};

use super::TerminalView;

impl TerminalView {
    /// Imagem na área de transferência: grava e cola o caminho (host
    /// local) ou manda para a máquina do terminal (remoto). `false` = não
    /// havia imagem.
    pub(super) fn paste_image(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(image) = clipboard_image(cx) else {
            return false;
        };
        if !self.is_local() {
            let name = file_name(&image);
            let file = UploadSource::from_bytes(name, image.bytes);
            self.upload(move || super::upload::Prepared::one(file), cx);
            return true;
        }
        match save(&image) {
            Ok(path) => self.paste_text(&path.to_string_lossy(), cx),
            Err(e) => tracing::warn!(error = %e, "imagem colada não gravou"),
        }
        true
    }
}

/// A imagem da área de transferência, se ela não tem texto (com texto,
/// colar é colar o texto).
fn clipboard_image(cx: &App) -> Option<Image> {
    let item = cx.read_from_clipboard()?;
    let entries = item.entries();
    if entries
        .iter()
        .any(|e| matches!(e, ClipboardEntry::String(_)))
    {
        return None;
    }
    entries.iter().find_map(|e| match e {
        ClipboardEntry::Image(img) => Some(img.clone()),
        _ => None,
    })
}

/// Pasta das imagens coladas: a do usuário em `XDG_RUNTIME_DIR` (some no
/// logout), ou a temporária.
fn paste_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("exodus-paste")
}

/// Nome do arquivo da imagem: `image-<ms>.<extensão>`.
fn file_name(image: &Image) -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    format!("image-{ms}.{}", image.format.extension()) // no-i18n: nome de arquivo
}

/// Grava a imagem e devolve o caminho a colar.
fn save(image: &Image) -> std::io::Result<PathBuf> {
    save_in(&paste_dir(), image)
}

fn save_in(dir: &Path, image: &Image) -> std::io::Result<PathBuf> {
    // Um print pode ter senha na tela: pasta e arquivo só do dono (sem
    // `XDG_RUNTIME_DIR` a pasta fica em `/tmp`, que é de todos).
    crate::private::dir(dir)?;
    let path = dir.join(file_name(image));
    crate::private::write_new(&path, &image.bytes)?;
    Ok(path)
}

/// Ctrl+V puro (sem Shift, Alt nem Super).
pub(super) fn is_ctrl_v(k: &gpui::Keystroke) -> bool {
    let m = &k.modifiers;
    k.key == "v" && m.control && !m.shift && !m.alt && !m.platform
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::ImageFormat;

    #[test]
    fn grava_com_a_extensao_do_formato() {
        let tmp = tempfile::tempdir().unwrap();
        let img = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
        let path = save_in(&tmp.path().join("p"), &img).unwrap();
        assert_eq!(path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(path).unwrap(), [1, 2, 3]);
    }
}
