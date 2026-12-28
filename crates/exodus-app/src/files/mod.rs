//! Aba Arquivos do painel direito (dono, 2026-12-16, no jeito do
//! explorador do VS Code): a árvore da pasta do último terminal focado,
//! com a busca sempre no topo. Clicar num arquivo pede à casca para
//! abri-lo no cartão ao lado dos terminais, o mesmo do diff do Git
//! ([`FilesEvent::Open`]).
//!
//! A árvore lê uma pasta quando ela abre (`tree.rs`); a busca junta os
//! arquivos (pelo git, respeitando o `.gitignore`) numa thread de fundo
//! uma vez por pasta e filtra a cada tecla. Só host local: num terminal
//! remoto a aba avisa.

pub(crate) mod columns;
pub(crate) mod drag;
pub(crate) mod glyph;
mod keys;
pub mod kind;
pub mod marks;
mod menu;
pub mod ops;
mod pathbar;
mod preview;
mod render;
pub mod tree;
mod watch;

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task,
    UniformListScrollHandle, Window,
};

use crate::notes::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};
use marks::Marks;
use tree::Tree;

/// O que a aba pede à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesEvent {
    /// Abrir o arquivo no cartão ao lado dos terminais.
    Open(PathBuf),
    /// Aba nova de terminal nesta pasta (menu de clique direito).
    Terminal(PathBuf),
}

/// A pasta que a aba mostra.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    /// Nenhum terminal com pasta conhecida.
    #[default]
    None,
    /// Terminal em outro host.
    Remote,
    /// Esta pasta.
    Dir(PathBuf),
}

/// A aba Arquivos.
pub struct FilesView {
    place: Place,
    tree: Option<Tree>,
    search: Entity<TextEditor>,
    query: String,
    /// Arquivos da pasta para a busca (relativos), lidos na primeira busca.
    files: Option<Arc<Vec<String>>>,
    /// Resultado da busca (relativos à pasta).
    hits: Vec<String>,
    /// O arquivo aberto no cartão (marcado na lista).
    selected: Option<PathBuf>,
    /// A linha do teclado ([`keys`]): a pílula com a lista focada.
    cursor: Option<PathBuf>,
    list_focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// O menu de clique direito aberto ([`menu`]).
    menu: Option<menu::Menu>,
    /// O campo de nome (criar, renomear) aberto.
    naming: Option<menu::NameField>,
    /// A lista está larga o bastante para as colunas ([`columns`]).
    wide: bool,
    /// O arquivo na prévia do Espaço ([`preview`]).
    preview: Option<PathBuf>,
    task: Option<Task<()>>,
    /// O que o git diz da pasta (ignorados).
    marks: Marks,
    marks_task: Option<Task<()>>,
    /// O vigia das pastas mostradas ([`watch`]).
    watch: Option<(notify::RecommendedWatcher, Task<()>)>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<FilesEvent> for FilesView {}

impl FilesView {
    /// A aba vazia; a casca manda a pasta com [`FilesView::set_place`].
    pub fn new(place: Place, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = style::search_field(t!("files.search"));
        let search = cx.new(|cx| TextEditor::new("", field, Box::new(Plain), cx));
        let subs = vec![cx.subscribe_in(&search, window, Self::on_search)];
        let mut view = Self {
            place: Place::None,
            tree: None,
            search,
            query: String::new(),
            files: None,
            hits: Vec::new(),
            selected: None,
            cursor: None,
            list_focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            menu: None,
            naming: None,
            wide: false,
            preview: None,
            task: None,
            marks: Marks::default(),
            marks_task: None,
            watch: None,
            _subs: subs,
        };
        view.set_place(place, cx);
        view
    }

    /// A pasta mudou (outro terminal focado, `cd`): árvore nova; a busca
    /// aberta refaz na pasta nova.
    pub fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if place == self.place {
            return;
        }
        self.tree = match &place {
            Place::Dir(dir) => Some(Tree::new(dir.clone())),
            _ => None,
        };
        self.place = place;
        self.files = None;
        self.hits.clear();
        self.marks = Marks::default();
        self.load_marks(cx);
        self.rewatch(cx);
        if !self.query.trim().is_empty() {
            self.run_search(cx);
        }
        cx.notify();
    }

    /// A aba voltou à tela: relê as pastas abertas (o disco pode ter
    /// mudado) e esquece a lista da busca.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.tree {
            tree.refresh();
        }
        self.load_marks(cx);
        self.files = None;
        if !self.query.trim().is_empty() {
            self.run_search(cx);
        }
        cx.notify();
    }

    /// O arquivo aberto no cartão (`None` = fechado).
    /// Abriu outro: a árvore abre as pastas até ele e rola até a linha
    /// (revelar, como o VS Code), e o cursor do teclado vai para ele.
    pub fn set_selected(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.selected == path {
            return;
        }
        if let (Some(p), Some(tree)) = (&path, &mut self.tree) {
            if tree.reveal(p) {
                self.rewatch(cx);
            }
            let spots = self.spots();
            self.move_cursor(p.clone(), &spots, cx);
        }
        self.selected = path;
        cx.notify();
    }

    fn on_search(
        &mut self,
        search: &Entity<TextEditor>,
        e: &EditorEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Changed => {
                self.query = search.read(cx).text();
                self.run_search(cx);
            }
            EditorEvent::Escape => self.clear_search(cx),
            EditorEvent::Submit => {
                if let Some(first) = self.hits.first().cloned() {
                    self.open_rel(&first, cx);
                }
            }
        }
        cx.notify();
    }

    /// Limpa a busca (Esc ou o `×` do campo): volta à árvore.
    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.reset("", cx));
        self.query.clear();
        self.hits.clear();
        cx.notify();
    }

    /// Filtra numa thread de fundo; a lista de arquivos é lida na primeira
    /// vez. Uma busca nova cancela a anterior.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        let (Some(tree), query) = (&self.tree, self.query.clone()) else {
            return;
        };
        if query.trim().is_empty() {
            self.hits.clear();
            self.task = None;
            return;
        }
        let root = tree.root().to_path_buf();
        let files = self.files.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let (files, hits) = cx
                .background_spawn(async move {
                    let files = files.unwrap_or_else(|| Arc::new(tree::candidates(&root)));
                    let hits = tree::search(&files, &query);
                    (files, hits)
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.files = Some(files);
                v.hits = hits;
                cx.notify();
            });
        }));
    }

    /// Relê as marcas do git numa thread de fundo.
    fn load_marks(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.tree.as_ref().map(|t| t.root().to_path_buf()) else {
            self.marks_task = None;
            return;
        };
        self.marks_task = Some(cx.spawn(async move |this, cx| {
            let marks = cx.background_spawn(async move { Marks::load(&root) }).await;
            let _ = this.update(cx, |v, cx| {
                if v.marks != marks {
                    let new_repo = v.marks.git_dir() != marks.git_dir();
                    v.marks = marks;
                    if new_repo {
                        v.rewatch(cx);
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn open_rel(&mut self, rel: &str, cx: &mut Context<Self>) {
        if let Some(tree) = &self.tree {
            let path = tree.root().join(rel);
            self.open(path, cx);
        }
    }

    fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.selected = Some(path.clone());
        cx.emit(FilesEvent::Open(path));
        cx.notify();
    }

    fn toggle(&mut self, dir: &std::path::Path, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.tree {
            tree.toggle(dir);
            self.rewatch(cx);
            cx.notify();
        }
    }
}

impl Focusable for FilesView {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}
