//! Arrastar a seleção para fora da grade rola o terminal (dono,
//! 2026-12-17): com o botão apertado acima ou abaixo do texto, a
//! viewport anda e a seleção vai junto, para selecionar o que não cabe
//! na tela. Quanto mais longe o mouse, mais rápido; para ao soltar o
//! botão ou voltar para dentro.

use std::time::Duration;

use exodus_term::GridPos;
use gpui::{Context, Pixels, Point, Window};

use super::TerminalView;

/// Intervalo entre passos da rolagem.
const TICK: Duration = Duration::from_millis(50);
/// Máximo de linhas por passo (mouse muito longe).
const MAX_STEP: isize = 8;

impl TerminalView {
    /// Estende a seleção em andamento até a célula `at` da viewport.
    /// `true` = a seleção mudou (pedir desenho).
    pub(super) fn drag_to(&mut self, at: GridPos) -> bool {
        let Some(mut drag) = self.drag else {
            return false;
        };
        let cols = self.term.size().map_or(0, |s| s.0);
        let to = self.term.screen_pos(at);
        let (a, b) = drag.extend(to, &self.row_chars(at.row), cols);
        let changed = drag.moved || a != b;
        if changed {
            drag.moved = true;
            let _ = self.term.select_screen(a, b);
        }
        self.drag = Some(drag);
        changed
    }

    /// Liga o timer da rolagem durante o arrasto (some ao soltar).
    pub(super) fn start_autoscroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        self.autoscroll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let Ok(mouse) = handle.update(cx, |_, w, _| w.mouse_position()) else {
                    return;
                };
                let alive = this.update(cx, |v, cx| v.autoscroll_step(mouse, cx));
                if !matches!(alive, Ok(true)) {
                    return;
                }
            }
        }));
    }

    /// Um passo: rola se o mouse está fora da grade. `false` = parar.
    fn autoscroll_step(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.drag.is_none() {
            return false;
        }
        let (Some(cell), Some(origin), Ok((cols, rows))) =
            (self.cell, self.cache.origin(), self.term.size())
        else {
            return true;
        };
        let y = f32::from(mouse.y - origin.y);
        let lines = step(y, cell.height, rows);
        if lines == 0 {
            return true;
        }
        self.term.scroll(lines);
        let edge = if lines < 0 { 0 } else { rows.saturating_sub(1) };
        let x = f32::from(mouse.x - origin.x);
        let col = cell.cell_at(x, 0.0, cols, rows).col;
        self.drag_to(GridPos::new(col, edge));
        cx.notify();
        true
    }
}

/// Linhas a rolar com o mouse em `y` (relativo ao topo da grade): negativo
/// acima, positivo abaixo, 0 dentro. Uma linha a cada altura de célula de
/// distância, até [`MAX_STEP`].
fn step(y: f32, cell_height: f32, rows: u16) -> isize {
    let bottom = cell_height * f32::from(rows);
    let past = if y < 0.0 {
        y
    } else if y > bottom {
        y - bottom
    } else {
        return 0;
    };
    #[allow(clippy::cast_possible_truncation)]
    let n = (past.abs() / cell_height.max(1.0)).floor() as isize + 1;
    n.min(MAX_STEP) * if past < 0.0 { -1 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn rola_mais_rapido_quanto_mais_longe() {
        // Grade de 10 linhas de 20 px: 0..200.
        assert_eq!(step(100.0, 20.0, 10), 0);
        assert_eq!(step(0.0, 20.0, 10), 0);
        assert_eq!(step(-1.0, 20.0, 10), -1);
        assert_eq!(step(-45.0, 20.0, 10), -3);
        assert_eq!(step(201.0, 20.0, 10), 1);
        assert_eq!(step(5000.0, 20.0, 10), 8);
    }
}
