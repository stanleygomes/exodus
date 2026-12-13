//! Quando pedir `terminal.resize`, sem UI: debounce com geração própria
//! (um `Size` do server no meio da espera não cancela o pedido) e novo
//! pedido quando somos donos e o server ficou num tamanho diferente.

use std::time::Duration;

use gpui::Context;

use super::TerminalView;

/// Espera antes de mandar o resize (arrastar a borda gera dezenas).
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(60);

/// Grade em colunas × linhas.
pub type Grid = (u16, u16);

/// Pedidos seguidos ao server que não convergem antes de parar (o server
/// pode limitar o tamanho; não brigamos com ele para sempre).
const MAX_RESENDS: u8 = 2;

/// Estado do resize de um terminal.
#[derive(Debug, Default, Clone, Copy)]
pub struct ResizeState {
    /// Sobe a cada pedido: a espera de um pedido velho não envia nada.
    generation: u64,
    /// Último tamanho pedido (enviado ou na espera).
    requested: Option<Grid>,
    /// Tamanho que a janela quer (não se apaga quando o server diverge).
    target: Option<Grid>,
    /// Há um pedido esperando o debounce.
    waiting: bool,
    /// Pedidos repetidos para o mesmo tamanho sem o server chegar nele.
    resends: u8,
    /// Este client é o dono do bloco (o tamanho segue esta janela).
    owner: bool,
}

impl ResizeState {
    /// Muda o dono. Virar dono esquece o último pedido (pede de novo).
    pub fn set_owner(&mut self, owner: bool) {
        if owner && !self.owner {
            self.requested = None;
        }
        self.owner = owner;
    }

    /// Esquece tudo (conexão nova).
    pub fn reset(&mut self) {
        *self = Self {
            generation: self.generation,
            ..Self::default()
        };
    }

    /// A janela cabe `fit`: `Some(geração)` = esperar o debounce e então
    /// conferir com [`Self::fire`]. `None` = nada a pedir.
    pub fn request(&mut self, fit: Grid) -> Option<u64> {
        if !self.owner || self.requested == Some(fit) {
            return None;
        }
        if self.target != Some(fit) {
            self.target = Some(fit);
            self.resends = 0;
        }
        self.requested = Some(fit);
        self.waiting = true;
        self.generation += 1;
        Some(self.generation)
    }

    /// Fim do debounce da geração `generation`: `true` = enviar agora.
    pub fn fire(&mut self, generation: u64) -> bool {
        if generation != self.generation || !self.waiting {
            return false;
        }
        self.waiting = false;
        true
    }

    /// O server avisou o tamanho `server`; a janela cabe `fit`. `true` =
    /// pedir de novo (chame [`Self::request`] com `fit`).
    pub fn on_server_size(&mut self, server: Grid, fit: Option<Grid>) -> bool {
        let Some(fit) = fit else { return false };
        if server == fit {
            self.resends = 0;
            return false;
        }
        if !self.owner || self.waiting || self.resends >= MAX_RESENDS {
            return false;
        }
        self.resends += 1;
        self.requested = None;
        true
    }
}

impl TerminalView {
    /// Pede ao servidor a grade que cabe na janela (só como dono), com
    /// debounce: só o último pedido de um arrasto sai.
    pub(super) fn request_resize(&mut self, cx: &mut Context<Self>) {
        let (Some(fit), Some(link)) = (self.fit, self.link.clone()) else {
            return;
        };
        let Some(generation) = self.resize.request(fit) else {
            return;
        };
        let cell_px = self.cell.map(|c| c.device_px(self.scale));
        self.resize_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_DEBOUNCE).await;
            let due = this
                .update(cx, |v, _| v.resize.fire(generation))
                .unwrap_or(false);
            if !due {
                return;
            }
            let (cols, rows) = fit;
            tracing::debug!(cols, rows, "resize");
            let fut = link.control.resize(
                &link.target.session,
                &link.target.block,
                cols,
                rows,
                cell_px,
            );
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "resize falhou");
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner() -> ResizeState {
        let mut s = ResizeState::default();
        s.set_owner(true);
        s
    }

    #[test]
    fn size_do_server_no_debounce_nao_cancela_o_pedido() {
        let mut s = owner();
        let g = s.request((100, 30)).unwrap();
        // O snapshot traz o tamanho antigo durante a espera.
        assert!(!s.on_server_size((80, 24), Some((100, 30))));
        assert!(s.fire(g), "o pedido sai mesmo assim");
    }

    #[test]
    fn so_o_ultimo_pedido_do_arrasto_sai() {
        let mut s = owner();
        let g1 = s.request((90, 30)).unwrap();
        let g2 = s.request((95, 31)).unwrap();
        assert!(!s.fire(g1));
        assert!(s.fire(g2));
        assert!(!s.fire(g2), "a mesma espera não envia duas vezes");
        assert_eq!(s.request((95, 31)), None, "já pedido");
    }

    #[test]
    fn dono_com_tamanho_diferente_pede_de_novo() {
        let mut s = owner();
        let g = s.request((100, 30)).unwrap();
        assert!(s.fire(g));
        // Outro client mudou o tamanho depois do nosso pedido.
        assert!(s.on_server_size((80, 24), Some((100, 30))));
        let g = s.request((100, 30)).unwrap();
        assert!(s.fire(g));
        assert!(!s.on_server_size((100, 30), Some((100, 30))));
    }

    #[test]
    fn nao_briga_para_sempre_com_o_server() {
        let mut s = owner();
        let mut resent = 0;
        for _ in 0..10 {
            if let Some(g) = s.request((500, 200)) {
                assert!(s.fire(g));
            }
            if s.on_server_size((300, 100), Some((500, 200))) {
                resent += 1;
            }
        }
        assert_eq!(resent, MAX_RESENDS);
    }

    #[test]
    fn sem_ser_dono_nao_pede() {
        let mut s = ResizeState::default();
        assert_eq!(s.request((100, 30)), None);
        assert!(!s.on_server_size((80, 24), Some((100, 30))));
        s.set_owner(true);
        assert!(s.request((100, 30)).is_some());
        s.reset();
        assert_eq!(s.request((90, 30)), None, "conexão nova: dono de novo");
    }
}
