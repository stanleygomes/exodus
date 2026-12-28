//! Os apps da aba como painéis (dono, 2026-12-16): Git, Arquivos e Notas
//! entram na árvore dos terminais como qualquer painel, com arrastar,
//! trocar de lugar e redimensionar. O layout dos terminais é do Rex, que
//! só guarda terminais; então cada app fica **ancorado**: ao lado de um
//! terminal, de outro app ou da área inteira (`Anchor::Root`). A árvore
//! da tela ([`Node`]) é a do Rex com os apps encaixados por cima, na
//! ordem em que foram postos. Os outros clients do Rex não veem os apps.

use exodus_proto::BlockId;

use super::layout::{MIN_RATIO, PaneLayout, PaneSplit};

mod json;
pub use json::docks_to_json;

/// Um app que vira painel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum App {
    /// Controle de versão.
    Git,
    /// Arquivos da pasta do terminal.
    Files,
    /// Notas globais.
    Notes,
    /// O perfil do Moses (só na aba dele; fora do menu).
    Moses,
}

impl App {
    /// Os do menu, na ordem.
    pub const ALL: [Self; 3] = [Self::Git, Self::Files, Self::Notes];
    /// Todos que o arquivo de estado guarda.
    const SAVED: [Self; 4] = [Self::Git, Self::Files, Self::Notes, Self::Moses];

    /// Nome no arquivo de estado.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Files => "files",
            Self::Notes => "notes",
            Self::Moses => "moses",
        }
    }

    /// Do nome no arquivo de estado.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::SAVED.into_iter().find(|a| a.key() == s)
    }
}

/// Ao lado de quê o app fica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// Da área inteira da aba.
    Root,
    /// De um terminal (bloco do Rex).
    Block(BlockId),
    /// De outro app.
    App(App),
}

/// Lado do app em relação à âncora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Esquerda.
    Left,
    /// Direita.
    Right,
    /// Em cima.
    Top,
    /// Embaixo.
    Bottom,
}

impl Side {
    /// Um em cima do outro?
    #[must_use]
    pub const fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    /// O app vem antes (esquerda/cima)?
    #[must_use]
    pub const fn before(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Self::Left, Self::Right, Self::Top, Self::Bottom]
            .into_iter()
            .find(|d| d.key() == s)
    }
}

/// Fatia de um app ao lado da área inteira.
pub const ROOT_SIZE: f32 = 0.32;
/// Fatia de um app ao lado de um painel.
pub const PANE_SIZE: f32 = 0.5;

/// Onde um app está.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// O app.
    pub app: App,
    /// Ao lado de quê.
    pub anchor: Anchor,
    /// De que lado.
    pub side: Side,
    /// Fatia do app na divisão (0..1).
    pub size: f32,
}

/// Os apps de uma aba.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dock {
    /// Na ordem em que entram na árvore (a âncora vem antes).
    pub items: Vec<Placement>,
    /// App maximizado (só ele na tela).
    pub zoomed: Option<App>,
}

impl Dock {
    /// O app está na aba?
    #[must_use]
    pub fn has(&self, app: App) -> bool {
        self.items.iter().any(|p| p.app == app)
    }

    /// Nenhum app.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Os apps na aba.
    #[must_use]
    pub fn apps(&self) -> Vec<App> {
        self.items.iter().map(|p| p.app).collect()
    }

    /// Põe `app` ao lado de `anchor` (se já está, muda de lugar).
    pub fn place(&mut self, app: App, anchor: Anchor, side: Side) {
        if anchor == Anchor::App(app) {
            return;
        }
        self.close(app);
        let size = if anchor == Anchor::Root {
            ROOT_SIZE
        } else {
            PANE_SIZE
        };
        self.items.push(Placement {
            app,
            anchor,
            side,
            size,
        });
    }

    /// Tira `app`; os que estavam ao lado dele passam para a âncora dele.
    pub fn close(&mut self, app: App) {
        let Some(at) = self.items.iter().position(|p| p.app == app) else {
            return;
        };
        let gone = self.items.remove(at);
        for p in &mut self.items {
            if p.anchor == Anchor::App(app) {
                p.anchor = gone.anchor.clone();
            }
        }
        if self.zoomed == Some(app) {
            self.zoomed = None;
        }
    }

    /// Troca `a` e `b` de lugar.
    pub fn swap(&mut self, a: App, b: App) {
        if a == b || !self.has(a) || !self.has(b) {
            return;
        }
        let flip = |x: App| match x {
            x if x == a => b,
            x if x == b => a,
            x => x,
        };
        for p in &mut self.items {
            p.app = flip(p.app);
            if let Anchor::App(x) = p.anchor {
                p.anchor = Anchor::App(flip(x));
            }
        }
    }

    /// A fatia de `app` (arrastando a divisória dele).
    pub fn set_size(&mut self, app: App, size: f32) {
        if let Some(p) = self.items.iter_mut().find(|p| p.app == app) {
            p.size = size.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
        }
    }

    /// Onde `app` está.
    #[must_use]
    pub fn placement(&self, app: App) -> Option<&Placement> {
        self.items.iter().find(|p| p.app == app)
    }

    /// A árvore da tela: `base` (os terminais) com os apps encaixados.
    /// Âncora que sumiu (o terminal fechou) vale como a área inteira.
    #[must_use]
    pub fn tree(&self, base: Option<Node>) -> Option<Node> {
        self.items
            .iter()
            .fold(base, |tree, p| Some(insert(tree, p)))
    }
}

/// Nó da árvore da tela.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// Um terminal.
    Block(BlockId),
    /// O conteúdo da aba que não é do Rex (um editor).
    Main,
    /// Um app.
    App(App),
    /// Uma divisão do Rex (os filhos da `split` são os do Rex, sem apps;
    /// os da tela são `before` e `after`).
    Rex(Box<RexNode>),
    /// A divisão que um app abriu.
    Local(Box<LocalNode>),
}

/// Divisão do Rex com os lados já com apps.
#[derive(Debug, Clone, PartialEq)]
pub struct RexNode {
    /// A divisão como o Rex mandou.
    pub split: PaneSplit,
    /// Esquerda ou cima.
    pub before: Node,
    /// Direita ou baixo.
    pub after: Node,
}

/// Divisão de um app com o que ele ladeia.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalNode {
    /// O app (a fatia é dele).
    pub app: App,
    /// De que lado ele fica.
    pub side: Side,
    /// Fatia do app (0..1).
    pub size: f32,
    /// O app ou o que ele ladeia (pode ter mais apps dentro).
    pub app_node: Node,
    /// O que ele ladeia.
    pub other: Node,
}

impl LocalNode {
    /// Fatia do lado de antes (esquerda/cima).
    #[must_use]
    pub fn fraction(&self) -> f32 {
        if self.side.before() {
            self.size
        } else {
            1.0 - self.size
        }
    }
}

impl Node {
    /// Do layout do Rex (`single` = o bloco da aba sem layout).
    #[must_use]
    pub fn from_layout(layout: Option<&PaneLayout>, single: Option<&BlockId>) -> Option<Self> {
        match layout {
            Some(l) => Some(Self::convert(l)),
            None => single.cloned().map(Self::Block),
        }
    }

    fn convert(l: &PaneLayout) -> Self {
        match l {
            PaneLayout::Leaf(b) => Self::Block(b.clone()),
            PaneLayout::Split(s) => Self::Rex(Box::new(RexNode {
                before: Self::convert(&s.before),
                after: Self::convert(&s.after),
                split: (**s).clone(),
            })),
        }
    }

    /// Os apps e terminais, na ordem da tela.
    #[must_use]
    pub fn leaves(&self) -> Vec<Self> {
        match self {
            Self::Block(_) | Self::App(_) | Self::Main => vec![self.clone()],
            Self::Rex(r) => [r.before.leaves(), r.after.leaves()].concat(),
            Self::Local(l) => {
                let (a, b) = (l.app_node.leaves(), l.other.leaves());
                if l.side.before() {
                    [a, b].concat()
                } else {
                    [b, a].concat()
                }
            }
        }
    }

    fn matches(&self, anchor: &Anchor) -> bool {
        match (self, anchor) {
            (Self::Block(b), Anchor::Block(a)) => a == b,
            (Self::App(x), Anchor::App(a)) => a == x,
            _ => false,
        }
    }

    /// Troca a folha `anchor` pelo que `wrap` fizer dela; `false` se
    /// não achou.
    fn wrap_leaf(&mut self, anchor: &Anchor, wrap: &dyn Fn(Self) -> Self) -> bool {
        if self.matches(anchor) {
            // Folha: o clone é só um ID.
            *self = wrap(self.clone());
            return true;
        }
        match self {
            Self::Rex(r) => r.before.wrap_leaf(anchor, wrap) || r.after.wrap_leaf(anchor, wrap),
            Self::Local(l) => l.app_node.wrap_leaf(anchor, wrap) || l.other.wrap_leaf(anchor, wrap),
            Self::Block(_) | Self::App(_) | Self::Main => false,
        }
    }
}

/// Encaixa `p` na árvore (sem árvore, o app é a árvore).
fn insert(tree: Option<Node>, p: &Placement) -> Node {
    let wrap = |other: Node| {
        Node::Local(Box::new(LocalNode {
            app: p.app,
            side: p.side,
            size: p.size,
            app_node: Node::App(p.app),
            other,
        }))
    };
    let Some(mut tree) = tree else {
        return Node::App(p.app);
    };
    if p.anchor != Anchor::Root && tree.wrap_leaf(&p.anchor, &wrap) {
        return tree;
    }
    wrap(tree)
}

#[cfg(test)]
mod tests;
