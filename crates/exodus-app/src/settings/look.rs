//! O visual do terminal que sai do `config.toml`: fonte, cursor e o tema
//! do lado (claro/escuro) que o modo pede. Sem GPUI: a casca resolve um
//! [`Look`] e o entrega a cada terminal aberto.

use exodus_core::config::{Config, CursorStyle, ThemeMode};
use exodus_term::{CursorShape, Term, Theme};

use crate::connection::Applied;

use super::themes::{Catalog, TermTheme};

/// Família do padrão do `config.toml`: "a primeira mono boa instalada".
pub const AUTO_FAMILY: &str = "monospace";

/// O visual de todos os terminais.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Família pedida (`monospace` = detectar).
    pub family: String,
    /// Tamanho em pixels lógicos.
    pub size: f32,
    /// Formato do cursor quando o programa não pede outro.
    pub cursor: CursorStyle,
    /// Cursor piscante (guardado; o desenho do pisca ainda não existe).
    pub blink: bool,
    /// Tema aplicado.
    pub theme: TermTheme,
}

impl Default for Look {
    fn default() -> Self {
        Self::resolve(&Config::default(), true, &Catalog::default())
    }
}

impl Look {
    /// Do config, com o sistema escuro ou não (modo Automático).
    #[must_use]
    pub fn resolve(cfg: &Config, system_dark: bool, catalog: &Catalog) -> Self {
        let dark = is_dark(cfg.appearance.mode, system_dark);
        let a = &cfg.appearance;
        let name = if dark { &a.dark_theme } else { &a.light_theme };
        let t = &cfg.terminal;
        Self {
            family: t.font_family.clone(),
            size: t.font_size as f32,
            cursor: t.cursor_style,
            blink: t.cursor_blink,
            theme: catalog.resolve(name, dark),
        }
    }

    /// O formato a desenhar: o do programa, se ele pediu outro (DECSCUSR);
    /// senão, o do config.
    #[must_use]
    pub const fn cursor_shape(&self, from_term: CursorShape) -> CursorShape {
        match from_term {
            CursorShape::Block => match self.cursor {
                CursorStyle::Block => CursorShape::Block,
                CursorStyle::Bar => CursorShape::Bar,
                CursorStyle::Underline => CursorShape::Underline,
            },
            other => other,
        }
    }
}

/// Família e tamanho da fonte do terminal: `monospace` vira a detectada;
/// o zoom (Ctrl+Shift+= / -) soma ao tamanho, sem passar do mínimo.
#[must_use]
pub fn font_for(look: &Look, auto_family: &str, zoom: f32) -> (String, f32) {
    let family = if look.family == AUTO_FAMILY {
        auto_family
    } else {
        &look.family
    };
    (family.to_owned(), (look.size + zoom).max(MIN_SIZE))
}

/// Menor tamanho de fonte (o mesmo piso do `config.toml`).
pub const MIN_SIZE: f32 = 6.0;

/// Depois de um evento do stream: tema ou snapshot do Rex trocam as
/// cores do motor, então o tema do client volta por cima. `true` = foi
/// reaplicado (a tela inteira precisa ser refeita).
pub fn keep_client_theme(
    term: &mut Term,
    applied: Applied,
    theme: Option<&Theme>,
) -> Result<bool, exodus_term::TermError> {
    match (applied, theme) {
        (Applied::Theme | Applied::Snapshot, Some(t)) => {
            term.set_theme(t.clone())?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// O tema do config entra no motor (o que `TerminalView::set_look` faz):
/// guarda em `current` e aplica por cima do que o stream trouxe. `true` =
/// mudou (a tela inteira precisa ser refeita).
pub fn adopt_theme(
    term: &mut Term,
    current: &mut Option<Theme>,
    look: &Look,
) -> Result<bool, exodus_term::TermError> {
    let theme = look.theme.to_term();
    if current.as_ref() == Some(&theme) {
        return Ok(false);
    }
    *current = Some(theme);
    keep_client_theme(term, Applied::Theme, current.as_ref())
}

/// O modo pede o tema escuro?
#[must_use]
pub const fn is_dark(mode: ThemeMode, system_dark: bool) -> bool {
    match mode {
        ThemeMode::Auto => system_dark,
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::themes::{DARK, LIGHT};

    #[test]
    fn modo_escolhe_o_tema_do_lado_certo() {
        let mut cfg = Config::default();
        let c = Catalog::default();
        assert_eq!(Look::resolve(&cfg, true, &c).theme.name, DARK);
        assert_eq!(Look::resolve(&cfg, false, &c).theme.name, LIGHT);
        cfg.appearance.mode = ThemeMode::Dark;
        assert_eq!(Look::resolve(&cfg, false, &c).theme.name, DARK);
        cfg.appearance.mode = ThemeMode::Light;
        cfg.terminal.font_size = 18.0;
        let look = Look::resolve(&cfg, true, &c);
        assert_eq!((look.theme.name.as_str(), look.size), (LIGHT, 18.0));
    }

    #[test]
    fn fonte_automatica_e_zoom() {
        let mut look = Look::default();
        assert_eq!(
            font_for(&look, "JetBrains Mono", 0.0),
            ("JetBrains Mono".into(), 14.0)
        );
        look.family = "Fira Code".into();
        assert_eq!(font_for(&look, "x", 2.0), ("Fira Code".into(), 16.0));
        assert_eq!(font_for(&look, "x", -100.0).1, MIN_SIZE);
    }

    #[test]
    fn cursor_do_config_so_quando_o_programa_nao_pede() {
        let look = Look {
            cursor: CursorStyle::Bar,
            ..Look::default()
        };
        assert_eq!(look.cursor_shape(CursorShape::Block), CursorShape::Bar);
        assert_eq!(
            look.cursor_shape(CursorShape::Underline),
            CursorShape::Underline
        );
    }
}
