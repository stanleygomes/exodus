//! Largura do painel direito, sem GPUI: limites, arrasto da borda e quanto
//! sobra para o cartão do terminal.
//!
//! Decisão (M10): abrir o painel **reduz** o cartão do terminal (não
//! sobrepõe). O terminal recalcula a grade que cabe e, se for o dono do
//! bloco, manda `terminal.resize` pelo debounce que já existe (60 ms,
//! `terminal_view::resize`): arrastar a borda gera um pedido só, e fechar
//! o painel devolve exatamente a grade de antes. Sobrepor evitaria o
//! resize, mas esconderia o fim das linhas do terminal.

use exodus_core::config::Panel;

use crate::app::theme::CARD_MARGIN;

/// Menor largura que sobra para o cartão do terminal com o painel aberto.
pub const MIN_TERMINAL: f32 = 320.0;

/// Largura do painel que cabe numa coluna principal de `main` px.
#[must_use]
pub fn clamp(desired: f32, main: f32) -> f32 {
    let lo = f32::from(Panel::MIN_WIDTH);
    let room = main - MIN_TERMINAL - 3.0 * CARD_MARGIN;
    desired.min(f32::from(Panel::MAX_WIDTH)).min(room).max(lo)
}

/// Largura durante o arrasto da borda esquerda: puxar para a esquerda
/// alarga.
#[must_use]
pub fn dragged(start_width: f32, start_x: f32, x: f32) -> f32 {
    start_width + (start_x - x)
}

/// Largura do cartão do terminal numa coluna de `main` px, com o painel
/// (`Some(largura)`) ou sem.
#[must_use]
pub fn terminal_card(main: f32, panel: Option<f32>) -> f32 {
    match panel {
        Some(w) => main - 3.0 * CARD_MARGIN - w,
        None => main - 2.0 * CARD_MARGIN,
    }
}

/// O valor salvo no `config.toml` (`[panel] width`).
#[must_use]
pub fn to_config(width: f32) -> u16 {
    let w = width
        .round()
        .clamp(f32::from(Panel::MIN_WIDTH), f32::from(Panel::MAX_WIDTH));
    w as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_view::metrics::{CellSize, PADDING};
    use crate::terminal_view::resize::ResizeState;

    const CELL: CellSize = CellSize {
        width: 8.0,
        height: 17.0,
    };

    fn grid(main: f32, panel: Option<f32>) -> (u16, u16) {
        let w = terminal_card(main, panel) - 2.0 * PADDING;
        CELL.grid_for(w, 600.0 - 2.0 * PADDING)
    }

    #[test]
    fn limites_e_arrasto() {
        assert!((clamp(10.0, 2000.0) - f32::from(Panel::MIN_WIDTH)).abs() < 1e-3);
        assert!((clamp(5000.0, 4000.0) - f32::from(Panel::MAX_WIDTH)).abs() < 1e-3);
        let narrow = clamp(900.0, 900.0);
        assert!(terminal_card(900.0, Some(narrow)) >= MIN_TERMINAL - 1e-3);
        assert!((dragged(360.0, 500.0, 450.0) - 410.0).abs() < 1e-3);
        assert_eq!(to_config(360.4), 360);
        assert_eq!(to_config(1.0), Panel::MIN_WIDTH);
    }

    #[test]
    fn abrir_reduz_e_fechar_devolve_a_mesma_grade() {
        let main = 1100.0 - 248.0;
        let closed = grid(main, None);
        let open = grid(main, Some(clamp(360.0, main)));
        assert!(open.0 < closed.0, "abrir reduz as colunas");
        assert_eq!(open.1, closed.1, "linhas iguais: o painel é ao lado");
        assert_eq!(grid(main, None), closed, "fechar volta igual");
    }

    #[test]
    fn abrir_e_fechar_manda_resize_pelo_debounce() {
        let main = 852.0;
        let (closed, open) = (grid(main, None), grid(main, Some(360.0)));
        let mut rs = ResizeState::default();
        rs.set_owner(true);
        let g = rs.request(closed).unwrap();
        assert!(rs.fire(g));
        // Abrir: um pedido, depois do debounce.
        let g_open = rs.request(open).unwrap();
        assert!(rs.fire(g_open));
        // Arrastar a borda: vários tamanhos, só o último sai.
        let drags: Vec<u64> = [380.0, 400.0, 420.0]
            .iter()
            .filter_map(|w| rs.request(grid(main, Some(*w))))
            .collect();
        let last = *drags.last().unwrap();
        assert_eq!(drags.iter().filter(|g| rs.fire(**g)).count(), 1);
        assert!(!rs.fire(last), "já saiu");
        // Fechar: volta à grade inicial.
        let g_close = rs.request(closed).unwrap();
        assert!(rs.fire(g_close));
        // Mesmo tamanho de novo (abrir e fechar rápido): nada a pedir.
        assert_eq!(rs.request(closed), None);
    }
}
