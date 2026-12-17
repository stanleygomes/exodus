//! Tamanho, posição e estado da janela ao fechar (`window.json` na pasta
//! de estado), para reabrir do mesmo jeito. No Wayland o app não escolhe a
//! posição (o compositor põe onde quiser); o tamanho e o maximizado valem.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Como a janela estava.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    /// Janela normal.
    #[default]
    Windowed,
    /// Maximizada (o tamanho guardado é o de quando volta ao normal).
    Maximized,
    /// Tela cheia (idem).
    Fullscreen,
}

/// A janela na última vez, em pixels lógicos.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    /// Canto esquerdo.
    pub x: f32,
    /// Topo.
    pub y: f32,
    /// Largura.
    pub width: f32,
    /// Altura.
    pub height: f32,
    /// Normal, maximizada ou tela cheia.
    #[serde(default)]
    pub mode: WindowMode,
}

impl WindowState {
    /// O arquivo, em `state_dir`.
    #[must_use]
    pub fn path(state_dir: &Path) -> PathBuf {
        state_dir.join("window.json")
    }

    /// Lê; ausente, estragado ou com medidas impossíveis = nada (abre no
    /// tamanho padrão).
    #[must_use]
    pub fn load(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let state: Self = serde_json::from_str(&text).ok()?;
        state.usable().then_some(state)
    }

    /// Medidas finitas e com tamanho de gente (não uma janela de 0 px).
    #[must_use]
    pub fn usable(&self) -> bool {
        let finite = [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite());
        finite && self.width >= MIN_SIDE && self.height >= MIN_SIDE
    }

    /// Grava (cria a pasta se faltar).
    ///
    /// # Errors
    /// Falha de escrita do arquivo.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

/// Menor lado aceito ao ler.
const MIN_SIDE: f32 = 100.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn state(width: f32, mode: WindowMode) -> WindowState {
        WindowState {
            x: 40.0,
            y: 30.0,
            width,
            height: 700.0,
            mode,
        }
    }

    #[test]
    fn round_trips_and_rejects_junk() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = WindowState::path(&dir.path().join("state"));
        assert_eq!(WindowState::load(&path), None, "sem arquivo");
        let s = state(1200.0, WindowMode::Maximized);
        s.save(&path)?;
        assert_eq!(WindowState::load(&path), Some(s));
        std::fs::write(&path, "{")?;
        assert_eq!(WindowState::load(&path), None, "estragado");
        state(3.0, WindowMode::Windowed).save(&path)?;
        assert_eq!(WindowState::load(&path), None, "pequena demais");
        Ok(())
    }

    #[test]
    fn mode_defaults_to_windowed() {
        let s: Option<WindowState> =
            serde_json::from_str(r#"{"x":0,"y":0,"width":900,"height":600}"#).ok();
        assert_eq!(s.map(|s| s.mode), Some(WindowMode::Windowed));
        assert!(!state(f32::NAN, WindowMode::Windowed).usable());
    }
}
