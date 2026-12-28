//! O teclado na lista de mudanças (dono, 2026-12-28): ↑/↓ andam (com um
//! diff aberto, ele segue o cursor), Home/End vão às pontas, Enter abre o
//! diff, **Espaço faz stage ou unstage** e Backspace/Delete descartam
//! (pergunta antes).

use gpui::{Context, KeyDownEvent, ScrollStrategy, Window};

use super::view::GitView;

/// O que uma tecla faz, pela posição na lista de arquivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// O cursor vai para este arquivo.
    Move(usize),
    /// Abre o diff deste.
    Open(usize),
    /// Stage ou unstage deste.
    Stage(usize),
    /// Descarta (pergunta).
    Discard(usize),
    /// ↑ no primeiro: volta para a busca.
    Filter,
    /// Nada.
    None,
}

/// O que `key` faz com `len` arquivos e o cursor em `at` (sem cursor,
/// qualquer tecla de andar vai ao primeiro).
#[must_use]
pub fn step(len: usize, at: Option<usize>, key: &str) -> Step {
    if len == 0 {
        return Step::None;
    }
    let Some(i) = at.filter(|i| *i < len) else {
        return match key {
            "down" | "up" | "home" | "end" | "enter" | "space" => Step::Move(0),
            _ => Step::None,
        };
    };
    match key {
        "down" if i + 1 < len => Step::Move(i + 1),
        "up" if i > 0 => Step::Move(i - 1),
        "up" => Step::Filter,
        "home" => Step::Move(0),
        "end" => Step::Move(len - 1),
        "enter" => Step::Open(i),
        "space" => Step::Stage(i),
        "backspace" | "delete" => Step::Discard(i),
        _ => Step::None,
    }
}

impl GitView {
    /// Tecla com a lista focada.
    pub(super) fn on_list_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = &e.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        let spots = self.spots();
        let at = self.list.cursor.as_ref().and_then(|(kind, path)| {
            spots
                .iter()
                .position(|s| s.kind == *kind && s.entry.path == *path)
        });
        let step = step(spots.len(), at, k.key.as_str());
        if step == Step::None {
            return;
        }
        cx.stop_propagation();
        match step {
            Step::Move(j) => {
                let follow = self.diff.is_some();
                self.move_cursor(&spots, j, cx);
                if follow {
                    self.open_entry(spots[j].kind, &spots[j].entry, cx);
                }
            }
            Step::Open(j) => self.open_entry(spots[j].kind, &spots[j].entry, cx),
            Step::Stage(j) => {
                // O cursor passa ao vizinho: o arquivo muda de grupo.
                let next = if j + 1 < spots.len() {
                    j + 1
                } else {
                    j.saturating_sub(1)
                };
                let (kind, entry) = (spots[j].kind, spots[j].entry.clone());
                if next != j {
                    self.move_cursor(&spots, next, cx);
                }
                self.toggle_stage(kind, &entry, cx);
            }
            Step::Discard(j) => self.ask_discard(&spots[j].entry.clone(), cx),
            Step::Filter => self.focus_filter(window, cx),
            Step::None => {}
        }
        cx.notify();
    }

    fn move_cursor(
        &mut self,
        spots: &[super::changes_view::Spot],
        j: usize,
        cx: &mut Context<Self>,
    ) {
        let s = &spots[j];
        self.list.cursor = Some((s.kind, s.entry.path.clone()));
        self.list
            .scroll
            .scroll_to_item(s.row, ScrollStrategy::Center);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas_da_lista() {
        assert_eq!(step(3, None, "down"), Step::Move(0));
        assert_eq!(step(3, Some(0), "down"), Step::Move(1));
        assert_eq!(step(3, Some(2), "down"), Step::None);
        assert_eq!(step(3, Some(1), "end"), Step::Move(2));
        assert_eq!(step(3, Some(1), "space"), Step::Stage(1));
        assert_eq!(step(3, Some(1), "enter"), Step::Open(1));
        assert_eq!(step(3, Some(1), "backspace"), Step::Discard(1));
        assert_eq!(step(3, Some(0), "up"), Step::Filter);
        assert_eq!(step(0, None, "down"), Step::None);
        assert_eq!(step(3, None, "x"), Step::None);
    }
}
