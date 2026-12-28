//! O menu de clique direito da aba Arquivos (no desenho do menu dos
//! caminhos do terminal) e o campo de nome que ele abre para criar ou
//! renomear (Enter confirma, Esc desiste). Na linha: o que dá para fazer
//! com ela; no vazio da lista: com a pasta da árvore.

use std::path::{Path, PathBuf};

use gpui::{
    AppContext, ClipboardItem, Context, Entity, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, SharedString, Styled, Subscription, Window,
    anchored, deferred, div, px,
};

use super::ops::{self, OpError};
use super::{FilesEvent, FilesView};
use crate::app::theme::{self, FLOAT_BORDER, FLOAT_TINT, HOVER, TEXT};
use crate::notes::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};

/// O que uma linha do menu faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Abre no cartão (arquivo).
    Open,
    /// Abre com o app padrão do sistema.
    System,
    /// Mostra a pasta no gerenciador de arquivos.
    Reveal,
    /// Aba nova de terminal na pasta.
    Terminal,
    /// Copia o caminho completo.
    CopyPath,
    /// Copia o caminho relativo à pasta da árvore.
    CopyRelative,
    /// Arquivo novo na pasta.
    NewFile,
    /// Pasta nova na pasta.
    NewFolder,
    /// Renomeia.
    Rename,
    /// Manda para a lixeira.
    Trash,
}

/// O menu aberto: onde, para qual caminho e se é pasta.
#[derive(Debug, Clone)]
pub(super) struct Menu {
    at: Point<Pixels>,
    path: PathBuf,
    dir: bool,
    /// Aberto no vazio da lista (a pasta da árvore): sem renomear nem
    /// lixeira.
    root: bool,
}

/// O que o campo de nome está fazendo.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Naming {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
}

/// O campo de nome aberto e o erro da última tentativa.
pub(super) struct NameField {
    naming: Naming,
    field: Entity<TextEditor>,
    problem: Option<&'static str>,
    _sub: Subscription,
}

/// As linhas do menu, na ordem.
#[must_use]
pub fn acts(dir: bool, root: bool) -> Vec<Act> {
    let mut out = Vec::new();
    if !dir {
        out.extend([Act::Open, Act::System]);
    }
    out.extend([Act::Reveal, Act::Terminal, Act::CopyPath]);
    if !root {
        out.push(Act::CopyRelative);
    }
    out.extend([Act::NewFile, Act::NewFolder]);
    if !root {
        out.extend([Act::Rename, Act::Trash]);
    }
    out
}

fn label(act: Act) -> &'static str {
    match act {
        Act::Open => t!("files.menu.open"),
        Act::System => t!("files.menu.system"),
        Act::Reveal => t!("files.menu.reveal"),
        Act::Terminal => t!("files.menu.terminal"),
        Act::CopyPath => t!("files.menu.copy_path"),
        Act::CopyRelative => t!("files.menu.copy_relative"),
        Act::NewFile => t!("files.menu.new_file"),
        Act::NewFolder => t!("files.menu.new_folder"),
        Act::Rename => t!("files.menu.rename"),
        Act::Trash => t!("files.menu.trash"),
    }
}

/// A pasta de `path` (ele mesmo, se pasta).
fn folder_of(path: &Path, dir: bool) -> PathBuf {
    if dir {
        path.to_path_buf()
    } else {
        path.parent()
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf)
    }
}

impl FilesView {
    /// Clique direito numa linha (`Some`) ou no vazio da lista (`None`).
    pub(super) fn open_menu(
        &mut self,
        at: Point<Pixels>,
        row: Option<(PathBuf, bool)>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.tree.as_ref().map(|t| t.root().to_path_buf()) else {
            return;
        };
        let root_menu = row.is_none();
        let (path, dir) = row.unwrap_or((root, true));
        self.cursor = (!root_menu).then(|| path.clone());
        self.menu = Some(Menu {
            at,
            path,
            dir,
            root: root_menu,
        });
        cx.notify();
    }

    fn run_act(&mut self, act: Act, m: &Menu, window: &mut Window, cx: &mut Context<Self>) {
        let folder = folder_of(&m.path, m.dir);
        match act {
            Act::Open => self.open(m.path.clone(), cx),
            Act::System => cx.open_with_system(&m.path),
            Act::Reveal => cx.open_with_system(&folder),
            Act::Terminal => cx.emit(FilesEvent::Terminal(folder)),
            Act::CopyPath => copy(&m.path, cx),
            Act::CopyRelative => {
                let root = self.tree.as_ref().map(|t| t.root().to_path_buf());
                let rel = root.and_then(|r| m.path.strip_prefix(r).ok().map(Path::to_path_buf));
                copy(rel.as_deref().unwrap_or(&m.path), cx);
            }
            Act::NewFile => self.start_naming(Naming::NewFile(folder), window, cx),
            Act::NewFolder => self.start_naming(Naming::NewFolder(folder), window, cx),
            Act::Rename => self.start_naming(Naming::Rename(m.path.clone()), window, cx),
            Act::Trash => {
                if let Err(e) = ops::trash(&m.path) {
                    tracing::warn!(error = %e, "lixeira falhou");
                }
                self.refresh(cx);
            }
        }
    }

    fn start_naming(&mut self, naming: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let (hint, text) = match &naming {
            Naming::NewFile(_) => (t!("files.name.new_file"), String::new()),
            Naming::NewFolder(_) => (t!("files.name.new_folder"), String::new()),
            Naming::Rename(p) => (
                t!("files.name.rename"),
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
        };
        let field =
            cx.new(|cx| TextEditor::new(&text, style::search_field(hint), Box::new(Plain), cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |v, _, e: &EditorEvent, window, cx| match e {
                EditorEvent::Submit => v.finish_naming(window, cx),
                EditorEvent::Escape => v.cancel_naming(window, cx),
                EditorEvent::Changed => {
                    if let Some(n) = &mut v.naming {
                        n.problem = None;
                    }
                    cx.notify();
                }
            },
        );
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        self.naming = Some(NameField {
            naming,
            field,
            problem: None,
            _sub: sub,
        });
        cx.notify();
    }

    fn finish_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = &mut self.naming else { return };
        let name = n.field.read(cx).text();
        let done = match &n.naming {
            Naming::NewFile(dir) => ops::new_file(dir, &name),
            Naming::NewFolder(dir) => ops::new_folder(dir, &name),
            Naming::Rename(p) => ops::rename(p, &name),
        };
        match done {
            Ok(path) => {
                let file = matches!(n.naming, Naming::NewFile(_));
                self.cancel_naming(window, cx);
                self.refresh(cx);
                if let Some(tree) = &mut self.tree {
                    tree.reveal(&path);
                }
                self.cursor = Some(path.clone());
                if file {
                    self.open(path, cx);
                }
            }
            Err(e) => {
                n.problem = Some(match e {
                    OpError::BadName => t!("files.name.bad"),
                    OpError::Exists => t!("files.name.exists"),
                    OpError::Io(_) => t!("files.name.failed"),
                });
                cx.notify();
            }
        }
    }

    fn cancel_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.naming = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    /// O campo de nome, embaixo da busca, enquanto aberto.
    pub(super) fn name_bar(&self) -> Option<impl IntoElement + use<>> {
        let n = self.naming.as_ref()?;
        let problem = n.problem.map(|p| {
            div()
                .px(px(12.0))
                .pt(px(4.0))
                .text_size(px(11.5))
                .text_color(theme::color(crate::git_panel::ui::letter_color('D')))
                .child(p)
        });
        Some(
            div()
                .flex_none()
                .px(px(8.0))
                .pb(px(8.0))
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .border_1()
                        .border_color(theme::color(crate::app::theme::ACCENT))
                        .child(div().flex_1().min_w_0().h(px(18.0)).child(n.field.clone())),
                )
                .children(problem),
        )
    }

    /// O menu aberto, flutuando onde o clique foi.
    pub(super) fn menu_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let m = self.menu.clone()?;
        let items: Vec<_> = acts(m.dir, m.root)
            .into_iter()
            .enumerate()
            .map(|(i, act)| {
                let m = m.clone();
                div()
                    .id(("files-menu", i))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .hover(|s| s.bg(theme::color(HOVER)))
                    .cursor_pointer()
                    .child(label(act))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, window, cx| {
                            cx.stop_propagation();
                            v.menu = None;
                            v.run_act(act, &m, window, cx);
                            cx.notify();
                        }),
                    )
            })
            .collect();
        let title: SharedString = m
            .path
            .file_name()
            .map_or_else(|| m.path.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned()
            .into();
        let panel = div()
            .id("files-menu")
            .w(px(240.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .bg(theme::with_alpha(FLOAT_TINT, 0.97))
            .border_1()
            .border_color(theme::color(FLOAT_BORDER))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .truncate()
                    .opacity(0.6)
                    .child(title),
            )
            .children(items)
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.menu = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(m.at).child(panel)))
    }
}

fn copy(path: &Path, cx: &mut Context<FilesView>) {
    cx.write_to_clipboard(ClipboardItem::new_string(
        path.to_string_lossy().into_owned(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_da_linha_e_do_vazio() {
        let file = acts(false, false);
        assert_eq!(file.first(), Some(&Act::Open));
        assert!(file.contains(&Act::Trash) && file.contains(&Act::Rename));
        let dir = acts(true, false);
        assert!(!dir.contains(&Act::Open) && dir.contains(&Act::NewFile));
        let root = acts(true, true);
        assert!(!root.contains(&Act::Trash) && !root.contains(&Act::Rename));
        assert!(!root.contains(&Act::CopyRelative));
    }
}
