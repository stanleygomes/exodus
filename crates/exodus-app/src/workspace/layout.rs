//! A árvore de painéis de uma aba (o layout `tiled` da janela do Rex),
//! sem GPUI: o que a casca desenha lado a lado e as contas do
//! multiplexador (foco por direção, a divisória que um atalho move).

use exodus_proto::{BlockId, LayoutNode};

/// Escala da proporção guardada (inteiro para o modelo seguir `Eq`).
pub const RATIO_SCALE: f32 = 10_000.0;
/// Menor fatia que uma divisória deixa (10%).
pub const MIN_RATIO: f32 = 0.1;
/// Quanto um atalho de redimensionar move a divisória.
pub const RESIZE_STEP: f32 = 0.05;

/// Direção do multiplexador (foco e redimensionar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Esquerda.
    Left,
    /// Direita.
    Right,
    /// Cima.
    Up,
    /// Baixo.
    Down,
}

impl Dir {
    /// Divide lado a lado (esquerda/direita)?
    #[must_use]
    pub const fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Nó da árvore: um painel ou uma divisão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneLayout {
    /// Um painel (bloco do Rex).
    Leaf(BlockId),
    /// Dois lados.
    Split(Box<PaneSplit>),
}

/// Uma divisão entre dois lados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneSplit {
    /// ID estável do Rex (`split:`), quando veio.
    pub id: Option<String>,
    /// `true` = um em cima do outro; `false` = lado a lado.
    pub vertical: bool,
    /// Fatia do `before`, em [`RATIO_SCALE`] (5000 = metade).
    pub ratio: u16,
    /// Esquerda ou cima.
    pub before: PaneLayout,
    /// Direita ou baixo.
    pub after: PaneLayout,
}

/// Retângulo normalizado (0..1) da janela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Esquerda.
    pub x: f32,
    /// Topo.
    pub y: f32,
    /// Largura.
    pub w: f32,
    /// Altura.
    pub h: f32,
}

/// A divisória que um redimensionar move: os blocos dos dois lados (o
/// `session.resize_pane` acha a divisão por eles) e a proporção nova.
#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    /// Lado a lado (`false`) ou em cima/embaixo (`true`).
    pub vertical: bool,
    /// Um bloco do lado `before`.
    pub before: BlockId,
    /// Um bloco do lado `after`.
    pub after: BlockId,
    /// Proporção nova do `before` (0..1).
    pub ratio: f32,
}

impl PaneSplit {
    /// A proporção (0..1).
    #[must_use]
    pub fn fraction(&self) -> f32 {
        f32::from(self.ratio) / RATIO_SCALE
    }

    /// A divisória desta divisão com a proporção `ratio` (limitada).
    #[must_use]
    pub fn border(&self, ratio: f32) -> Option<Border> {
        Some(Border {
            vertical: self.vertical,
            before: self.before.last_block()?.clone(),
            after: self.after.first_block()?.clone(),
            ratio: clamp_ratio(ratio),
        })
    }
}

/// Proporção dentro de [`MIN_RATIO`]..`1 - MIN_RATIO`.
#[must_use]
pub fn clamp_ratio(ratio: f32) -> f32 {
    ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO)
}

/// Proporção (0..1) como guardada no modelo.
#[must_use]
pub fn to_scaled(ratio: f32) -> u16 {
    (clamp_ratio(ratio) * RATIO_SCALE).round() as u16
}

impl PaneLayout {
    /// Do layout do Rex; `None` sem bloco nenhum.
    #[must_use]
    pub fn from_node(node: &LayoutNode) -> Option<Self> {
        if let Some(s) = &node.split {
            let before = Self::from_node(&s.before);
            let after = Self::from_node(&s.after);
            return match (before, after) {
                (Some(before), Some(after)) => Some(Self::Split(Box::new(PaneSplit {
                    id: s.split_id.clone(),
                    vertical: s.direction == "vertical",
                    ratio: to_scaled(s.ratio as f32),
                    before,
                    after,
                }))),
                (one, other) => one.or(other),
            };
        }
        node.block_id.clone().map(Self::Leaf)
    }

    /// Os blocos, na ordem da tela (esquerda→direita, cima→baixo).
    #[must_use]
    pub fn blocks(&self) -> Vec<&BlockId> {
        let mut out = Vec::new();
        self.walk(&mut |b| out.push(b));
        out
    }

    fn walk<'a>(&'a self, f: &mut impl FnMut(&'a BlockId)) {
        match self {
            Self::Leaf(b) => f(b),
            Self::Split(s) => {
                s.before.walk(f);
                s.after.walk(f);
            }
        }
    }

    /// Quantos painéis.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks().len()
    }

    /// Sem painel? (Nunca: a árvore tem ao menos uma folha.)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    /// O primeiro bloco (esquerda/topo).
    #[must_use]
    pub fn first_block(&self) -> Option<&BlockId> {
        match self {
            Self::Leaf(b) => Some(b),
            Self::Split(s) => s.before.first_block(),
        }
    }

    /// O último bloco (direita/baixo).
    #[must_use]
    pub fn last_block(&self) -> Option<&BlockId> {
        match self {
            Self::Leaf(b) => Some(b),
            Self::Split(s) => s.after.last_block(),
        }
    }

    /// Tem o bloco?
    #[must_use]
    pub fn contains(&self, block: &BlockId) -> bool {
        self.blocks().contains(&block)
    }

    /// A divisão de ID `id`.
    #[must_use]
    pub fn split(&self, id: &str) -> Option<&PaneSplit> {
        let Self::Split(s) = self else {
            return None;
        };
        if s.id.as_deref() == Some(id) {
            return Some(s);
        }
        s.before.split(id).or_else(|| s.after.split(id))
    }

    /// A divisão de ID `id`, para mudar a proporção na hora (arrastar).
    pub fn split_mut(&mut self, id: &str) -> Option<&mut PaneSplit> {
        let Self::Split(s) = self else {
            return None;
        };
        if s.id.as_deref() == Some(id) {
            return Some(s);
        }
        if let Some(found) = s.before.split_mut(id) {
            return Some(found);
        }
        s.after.split_mut(id)
    }

    /// Retângulo de cada bloco (0..1), na ordem da tela.
    #[must_use]
    pub fn rects(&self) -> Vec<(&BlockId, Rect)> {
        let mut out = Vec::new();
        let all = Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        self.rects_in(all, &mut out);
        out
    }

    fn rects_in<'a>(&'a self, r: Rect, out: &mut Vec<(&'a BlockId, Rect)>) {
        match self {
            Self::Leaf(b) => out.push((b, r)),
            Self::Split(s) => {
                let f = s.fraction();
                let (a, b) = if s.vertical {
                    let h = r.h * f;
                    (
                        Rect { h, ..r },
                        Rect {
                            y: r.y + h,
                            h: r.h - h,
                            ..r
                        },
                    )
                } else {
                    let w = r.w * f;
                    (
                        Rect { w, ..r },
                        Rect {
                            x: r.x + w,
                            w: r.w - w,
                            ..r
                        },
                    )
                };
                s.before.rects_in(a, out);
                s.after.rects_in(b, out);
            }
        }
    }

    /// O painel vizinho de `from` na direção `dir` (o que mais se
    /// sobrepõe na outra direção, e o mais perto); `None` na borda.
    #[must_use]
    pub fn neighbor(&self, from: &BlockId, dir: Dir) -> Option<&BlockId> {
        let rects = self.rects();
        let (_, me) = rects.iter().find(|(b, _)| *b == from)?;
        let me = *me;
        rects
            .iter()
            .filter(|(b, _)| *b != from)
            .filter_map(|(b, r)| Some((*b, gap(me, *r, dir)?, overlap(me, *r, dir))))
            .filter(|(_, _, o)| *o > 0.0)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|(b, _, _)| b)
    }

    /// A divisória que redimensionar `block` para `dir` move: a divisão
    /// mais próxima do bloco na mesma orientação; esquerda/cima diminui
    /// o `before`, direita/baixo aumenta (como no tmux).
    #[must_use]
    pub fn border_for(&self, block: &BlockId, dir: Dir) -> Option<Border> {
        let s = self.nearest_split(block, !dir.horizontal())?;
        let step = if matches!(dir, Dir::Left | Dir::Up) {
            -RESIZE_STEP
        } else {
            RESIZE_STEP
        };
        s.border(s.fraction() + step)
    }

    fn nearest_split(&self, block: &BlockId, vertical: bool) -> Option<&PaneSplit> {
        let Self::Split(s) = self else {
            return None;
        };
        let side = if s.before.contains(block) {
            &s.before
        } else if s.after.contains(block) {
            &s.after
        } else {
            return None;
        };
        side.nearest_split(block, vertical)
            .or_else(|| (s.vertical == vertical).then_some(&**s))
    }
}

/// Distância de `me` até `r` na direção `dir` (`None` se `r` não está
/// daquele lado).
fn gap(me: Rect, r: Rect, dir: Dir) -> Option<f32> {
    const EPS: f32 = 1e-4;
    let d = match dir {
        Dir::Left => me.x - (r.x + r.w),
        Dir::Right => r.x - (me.x + me.w),
        Dir::Up => me.y - (r.y + r.h),
        Dir::Down => r.y - (me.y + me.h),
    };
    (d > -EPS).then_some(d.max(0.0))
}

/// Quanto `r` se sobrepõe a `me` no eixo de fora da direção.
fn overlap(me: Rect, r: Rect, dir: Dir) -> f32 {
    let (a0, a1, b0, b1) = if dir.horizontal() {
        (me.y, me.y + me.h, r.y, r.y + r.h)
    } else {
        (me.x, me.x + me.w, r.x, r.x + r.w)
    };
    a1.min(b1) - a0.max(b0)
}

impl super::Workspace {
    /// Põe a proporção `ratio` ([`RATIO_SCALE`]) na divisão `split` da
    /// aba `key` já (sem esperar o Rex) e devolve a divisória a mandar.
    pub fn set_split_ratio(
        &mut self,
        key: &super::TabKey,
        split: &str,
        ratio: u16,
    ) -> Option<Border> {
        let s = self.session_mut(&key.host, &key.session)?;
        let tab = s.tabs.iter_mut().find(|t| t.window == key.window)?;
        let node = tab.layout.as_mut()?.split_mut(split)?;
        node.ratio = ratio;
        node.border(node.fraction())
    }
}

impl super::Tab {
    /// Os blocos na tela, na ordem do layout: só o maximizado, se houver;
    /// senão a árvore; sem árvore, o focado.
    #[must_use]
    pub fn visible_blocks(&self) -> Vec<BlockId> {
        if let Some(z) = &self.zoomed {
            return vec![z.clone()];
        }
        match &self.layout {
            Some(l) => l.blocks().into_iter().cloned().collect(),
            None => self.block.iter().cloned().collect(),
        }
    }

    /// O que se sabe do painel `block` (a própria aba, se for o focado).
    #[must_use]
    pub fn pane(&self, block: &BlockId) -> Option<&Self> {
        if self.block.as_ref() == Some(block) {
            return Some(self);
        }
        self.panes.iter().find(|p| p.block.as_ref() == Some(block))
    }
}

#[cfg(test)]
#[path = "tests_layout.rs"]
mod tests;
