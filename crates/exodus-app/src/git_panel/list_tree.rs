//! A lista de mudanças em árvore (dono, 2026-12-28): cada grupo vira as
//! pastas do caminho, com a seta da aba Arquivos, pastas antes dos
//! arquivos e em ordem de nome. Pasta fechada esconde o que tem dentro.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};

use super::changes_view::{FolderRow, ListRow};
use super::ui::{self, c};
use super::view::GitView;
use crate::app::theme::{self, GROUP_BG, HOVER, TEXT};
use crate::files::glyph::{chevron, glyph};
use crate::files::kind::Kind;
use crate::press::Press;

/// Uma linha da árvore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    /// Pasta: caminho relativo, nome, profundidade e se está aberta.
    Folder {
        /// Caminho relativo à raiz (`src/deep`).
        path: String,
        /// Só o nome (`deep`).
        name: String,
        /// Profundidade (0 na raiz).
        depth: usize,
        /// Aberta?
        open: bool,
    },
    /// Arquivo: o índice dele na lista de entrada e a profundidade.
    File {
        /// Posição em `paths`.
        index: usize,
        /// Profundidade.
        depth: usize,
    },
}

#[derive(Default)]
struct Node {
    dirs: BTreeMap<String, Node>,
    files: Vec<(String, usize)>,
}

/// As linhas de `paths` em árvore; `closed(caminho)` diz que pasta está
/// fechada.
#[must_use]
pub fn tree(paths: &[&str], closed: &dyn Fn(&str) -> bool) -> Vec<TreeRow> {
    let mut root = Node::default();
    for (index, path) in paths.iter().enumerate() {
        let mut node = &mut root;
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().unwrap_or_default();
        for p in parts {
            node = node.dirs.entry(p.to_owned()).or_default();
        }
        node.files.push((name.to_owned(), index));
    }
    let mut out = Vec::new();
    walk(&root, "", 0, closed, &mut out);
    out
}

fn walk(
    node: &Node,
    prefix: &str,
    depth: usize,
    closed: &dyn Fn(&str) -> bool,
    out: &mut Vec<TreeRow>,
) {
    for (name, child) in &node.dirs {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let open = !closed(&path);
        out.push(TreeRow::Folder {
            path: path.clone(),
            name: name.clone(),
            depth,
            open,
        });
        if open {
            walk(child, &path, depth + 1, closed, out);
        }
    }
    let mut files = node.files.clone();
    files.sort();
    out.extend(
        files
            .into_iter()
            .map(|(_, index)| TreeRow::File { index, depth }),
    );
}

impl GitView {
    /// As linhas do grupo `g` em árvore (`hits`: os arquivos na tela).
    pub(super) fn tree_rows(&self, g: usize, hits: &[usize]) -> Vec<ListRow> {
        let Some(group) = self.groups.get(g) else {
            return Vec::new();
        };
        let paths: Vec<&str> = hits
            .iter()
            .map(|&e| group.entries[e].path.as_str())
            .collect();
        let closed = |p: &str| self.list.closed.contains(&(group.kind, p.to_owned()));
        tree(&paths, &closed)
            .into_iter()
            .map(|r| match r {
                TreeRow::Folder {
                    path,
                    name,
                    depth,
                    open,
                } => ListRow::Folder(
                    g,
                    FolderRow {
                        path,
                        name: name.into(),
                        depth,
                        open,
                    },
                ),
                TreeRow::File { index, depth } => ListRow::Entry(g, hits[index], depth),
            })
            .collect()
    }

    /// Uma pasta: seta, ícone na cor de destaque e nome; clique abre ou
    /// fecha.
    pub(super) fn folder_row(
        &self,
        g: usize,
        f: &FolderRow,
        odd: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(kind) = self.groups.get(g).map(|gr| gr.kind) else {
            return div().into_any_element();
        };
        let key = (kind, f.path.clone());
        let row = div()
            .id(SharedString::from(format!("git-dir-{g}-{}", f.path)))
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(8.0 + f.depth as f32 * 14.0))
            .pr(px(8.0))
            .rounded(px(theme::ROW_RADIUS - 3.0))
            .text_size(px(13.0))
            .text_color(c(TEXT))
            .cursor_pointer()
            .when(odd, |d| d.bg(c(GROUP_BG)))
            .hover(|s| s.bg(c(HOVER)))
            .on_press(cx.listener(move |v, _, _, cx| {
                if !v.list.closed.remove(&key) {
                    v.list.closed.insert(key.clone());
                }
                cx.notify();
            }))
            .child(chevron(true, f.open))
            .child(glyph(Kind::Folder, false))
            .child(div().min_w_0().truncate().child(f.name.clone()));
        div()
            .w_full()
            .h(px(ui::LIST_ROW_H))
            .px(px(6.0))
            .child(row)
            .into_any_element()
    }

    /// Troca entre lista e árvore.
    pub(super) fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        self.list.tree = !self.list.tree;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastas_antes_e_fechada_esconde() {
        let paths = ["README.md", "src/main.rs", "src/deep/a.rs", "assets/x.png"];
        let rows = tree(&paths, &|_| false);
        let names: Vec<String> = rows
            .iter()
            .map(|r| match r {
                TreeRow::Folder { name, depth, .. } => format!("{depth}{name}/"),
                TreeRow::File { index, depth } => format!("{depth}{}", paths[*index]),
            })
            .collect();
        assert_eq!(
            names,
            [
                "0assets/",
                "1assets/x.png",
                "0src/",
                "1deep/",
                "2src/deep/a.rs",
                "1src/main.rs",
                "0README.md"
            ]
        );
        let shut = tree(&paths, &|p| p == "src");
        assert_eq!(shut.len(), 4, "src fechada: some deep, a.rs e main.rs");
    }
}
