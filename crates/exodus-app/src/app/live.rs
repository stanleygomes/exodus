//! As vistas vivas: uma por painel na tela (multiplexador; dono,
//! 2026-12-14), guardadas numa lista "mais recente por último" com
//! limite. Cada `Term` com histórico custa ~11 MB; o que sai da lista
//! solta a vista e o `Term`, e ao voltar o stream reabre com snapshot. Os
//! painéis da aba na tela nunca saem pelo limite.

use exodus_proto::BlockId;
use gpui::{AnyView, App, Entity, FocusHandle, Focusable};

use crate::editor::tab::EditorTab;
use crate::terminal_view::TerminalView;
use crate::workspace::TabKey;

/// Quantas vistas de terminal ficam vivas (as da aba na tela sempre
/// ficam, mesmo passando disso).
pub const MAX_LIVE_TERMINALS: usize = 12;

/// Um painel de uma aba: o bloco do Rex (`None` na aba de editor).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PaneKey {
    /// A aba.
    pub tab: TabKey,
    /// O bloco do painel.
    pub block: Option<BlockId>,
}

impl PaneKey {
    /// O painel `block` da aba `tab`.
    #[must_use]
    pub fn new(tab: &TabKey, block: Option<&BlockId>) -> Self {
        Self {
            tab: tab.clone(),
            block: block.cloned(),
        }
    }
}

/// Lista "mais recente por último" com limite.
#[derive(Debug)]
pub struct Lru<K, V> {
    items: Vec<(K, V)>,
    cap: usize,
}

impl<K: PartialEq, V> Lru<K, V> {
    /// Lista vazia com limite `cap` (no mínimo 1).
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self {
            items: Vec::new(),
            cap: cap.max(1),
        }
    }

    /// O valor de `key`.
    #[must_use]
    pub fn get(&self, key: &K) -> Option<&V> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Marca `key` como o mais recente.
    pub fn touch(&mut self, key: &K) {
        if let Some(i) = self.items.iter().position(|(k, _)| k == key) {
            let item = self.items.remove(i);
            self.items.push(item);
        }
    }

    /// Põe `key` como o mais recente; devolve o que saiu pelo limite (os
    /// mais antigos que `keep` não segura; o novo nunca sai).
    pub fn insert(&mut self, key: K, value: V, keep: impl Fn(&K) -> bool) -> Vec<(K, V)> {
        self.items.retain(|(k, _)| *k != key);
        self.items.push((key, value));
        let mut out = Vec::new();
        let mut i = 0;
        while self.items.len() > self.cap && i + 1 < self.items.len() {
            if keep(&self.items[i].0) {
                i += 1;
            } else {
                out.push(self.items.remove(i));
            }
        }
        out
    }

    /// Fica só com o que `keep` aceita.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.items.retain(|(k, v)| keep(k, v));
    }

    /// Itens, do mais antigo ao mais recente.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.items.iter().map(|(k, v)| (k, v))
    }

    /// Quantos itens.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Vazia?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// A vista de um painel vivo: terminal do Rex ou editor local.
#[derive(Clone)]
pub enum TabView {
    /// Terminal do Rex.
    Terminal(Entity<TerminalView>),
    /// Editor de arquivo (M12).
    Editor(Entity<EditorTab>),
}

impl TabView {
    /// Quem recebe o teclado.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Terminal(v) => v.focus_handle(cx),
            Self::Editor(v) => v.focus_handle(cx),
        }
    }

    /// A vista de terminal, se for uma.
    #[must_use]
    pub fn terminal(&self) -> Option<&Entity<TerminalView>> {
        match self {
            Self::Terminal(v) => Some(v),
            Self::Editor(_) => None,
        }
    }

    /// Para pôr na árvore de elementos.
    #[must_use]
    pub fn any_view(&self) -> AnyView {
        match self {
            Self::Terminal(v) => v.clone().into(),
            Self::Editor(v) => v.clone().into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lru;

    #[test]
    fn lru_solta_o_mais_antigo_e_toque_renova() {
        let mut lru = Lru::new(2);
        assert!(lru.insert(1, 1, |_| false).is_empty());
        assert!(lru.insert(2, 2, |_| false).is_empty());
        lru.touch(&1);
        let out = lru.insert(3, 3, |_| false);
        assert_eq!(out, vec![(2, 2)]);
        assert_eq!(lru.len(), 2);
        assert!(lru.get(&1).is_some() && lru.get(&2).is_none());
        lru.retain(|key, _| *key != 1);
        assert_eq!(lru.iter().map(|(_, v)| *v).collect::<Vec<_>>(), vec![3]);
    }

    #[test]
    fn lru_segura_os_paineis_na_tela() {
        let mut lru = Lru::new(2);
        lru.insert(1, 1, |_| false);
        lru.insert(2, 2, |_| false);
        // 1 e 2 estão na tela: passam do limite, mas ficam.
        let out = lru.insert(3, 3, |k| *k < 3);
        assert!(out.is_empty());
        assert_eq!(lru.len(), 3);
        let out = lru.insert(4, 4, |k| *k == 2);
        assert_eq!(out, vec![(1, 1), (3, 3)]);
    }
}
