//! Estado da conexão e do programa do terminal.

use gpui::Context;

use super::{Status, StatusChanged, TerminalView};

impl TerminalView {
    /// Estado da conexão.
    #[must_use]
    pub const fn status(&self) -> &Status {
        &self.status
    }

    /// Código com que o programa saiu, se saiu (-1 = sinal). Continua
    /// depois que o Rex fecha o bloco e o estado vira `Closed`.
    #[must_use]
    pub const fn exit_code(&self) -> Option<i32> {
        self.exited
    }

    pub(super) fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        if let Status::Exited(code) = status {
            self.exited = Some(code);
        }
        if self.status != status {
            self.status = status;
            cx.emit(StatusChanged);
            cx.notify();
        }
    }
}
