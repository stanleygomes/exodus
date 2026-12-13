//! Ganchos do `make bench`: o driver (`crate::bench`) mexe na vista só por
//! aqui, sem abrir os campos privados.

use exodus_proto::KeyInput;
use gpui::Context;

use super::metrics::CellSize;
use super::{Status, TerminalView};
use crate::probe::Probe;

impl TerminalView {
    /// Coletor de medidas (o driver liga e lê).
    pub fn probe_mut(&mut self) -> &mut Probe {
        &mut self.probe
    }

    /// Estado da conexão e da grade para o driver esperar o terminal.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.status == Status::Live && self.fit.is_some()
    }

    /// Grade que cabe na janela e o tamanho da célula, se já medidos.
    #[must_use]
    pub fn grid_and_cell(&self) -> Option<((u16, u16), CellSize)> {
        Some((self.fit?, self.cell?))
    }

    /// Grade que o terminal tem agora (a do server).
    #[must_use]
    pub fn term_size(&self) -> Option<(u16, u16)> {
        self.term.size().ok()
    }

    /// Manda uma tecla como se tivesse sido digitada.
    pub fn press(&mut self, key: &KeyInput, cx: &mut Context<Self>) {
        self.send_key(key, cx);
    }

    /// `true` se `needle` aparece em alguma linha do último quadro pintado.
    #[must_use]
    pub fn screen_contains(&self, needle: &str) -> bool {
        self.cache.contains(needle)
    }
}
