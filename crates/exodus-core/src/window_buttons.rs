//! Quais botões a janela mostra, pelo `button-layout` do GNOME
//! (`org.gnome.desktop.wm.preferences`), ex.: `appmenu:minimize,maximize,close`.
//!
//! Só decide **quais** aparecem; o lado é sempre o esquerdo (dono,
//! 2026-12-23: o canto direito é do cabeçalho do painel, que já tem o seu
//! fechar). O fechar aparece sempre, mesmo fora do layout: sem ele não há
//! como fechar a janela com o mouse.

use std::process::Command;

/// Os botões da janela que aparecem (o fechar, sempre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowButtons {
    /// Minimizar.
    pub minimize: bool,
    /// Maximizar/restaurar.
    pub maximize: bool,
}

impl Default for WindowButtons {
    /// Sem o ajuste do sistema: os três.
    fn default() -> Self {
        Self {
            minimize: true,
            maximize: true,
        }
    }
}

/// Lê o layout de um valor do `gsettings` (com ou sem as aspas).
#[must_use]
pub fn parse(layout: &str) -> WindowButtons {
    let layout = layout.trim().trim_matches('\'');
    let has = |name: &str| layout.split([':', ',']).any(|item| item.trim() == name);
    WindowButtons {
        minimize: has("minimize"),
        maximize: has("maximize"),
    }
}

/// O layout do sistema; sem `gsettings` (outro desktop) ou com erro, os três.
#[must_use]
pub fn read() -> WindowButtons {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.wm.preferences", "button-layout"])
        .output();
    match out {
        Ok(o) if o.status.success() => parse(&String::from_utf8_lossy(&o.stdout)),
        _ => WindowButtons::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_layout_do_ubuntu() {
        let b = parse("'appmenu:minimize,maximize,close'\n");
        assert_eq!(b, WindowButtons::default());
    }

    #[test]
    fn gnome_puro_so_tem_o_fechar() {
        let b = parse("'appmenu:close'");
        assert!(!b.minimize && !b.maximize);
    }

    #[test]
    fn lado_esquerdo_e_espacos_contam_igual() {
        let b = parse("close, maximize :");
        assert!(!b.minimize && b.maximize);
    }

    #[test]
    fn nome_parecido_nao_conta() {
        let b = parse("appmenu:minimized,maximize2,close");
        assert!(!b.minimize && !b.maximize);
    }
}
