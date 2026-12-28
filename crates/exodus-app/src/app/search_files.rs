//! "Abrir arquivo" na busca global (Ctrl+Shift+O, o "Open Quickly" do
//! Xcode; dono, 2026-12-28): os arquivos do projeto do terminal focado
//! (a raiz do git, ou a pasta), com a mesma busca da aba Arquivos. Enter
//! abre no cartão ao lado dos terminais.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use exodus_core::keymap::Action;
use gpui::{AppContext, Context, Window};

use super::Root;
use super::search_list::{Pick, Row, Sub};
use crate::files::Place;
use crate::files::tree;

/// Quantos arquivos a lista mostra com o campo vazio.
const FIRST: usize = 60;

/// A lista de arquivos de uma raiz.
pub(super) struct QuickFiles {
    root: PathBuf,
    list: Arc<Vec<String>>,
}

/// A raiz do projeto de `dir`: a pasta com `.git` mais perto, ou ela.
#[must_use]
pub fn project_root(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|a| a.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

/// Os caminhos para a lista: com busca, os que batem (os melhores
/// antes); sem, os mais rasos primeiro.
#[must_use]
pub fn pick_files(list: &[String], query: &str) -> Vec<String> {
    if !query.trim().is_empty() {
        return tree::search(list, query);
    }
    let mut all: Vec<&String> = list.iter().collect();
    all.sort_by_key(|p| (p.matches('/').count(), p.len()));
    all.into_iter().take(FIRST).cloned().collect()
}

impl Root {
    /// Abre a busca já na lista de arquivos.
    pub(super) fn quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_none() {
            self.toggle_search(window, cx);
        }
        self.enter_sub(Sub::Files, cx);
    }

    /// Lê a lista de arquivos no fundo (uma vez por busca aberta).
    pub(super) fn load_quick_files(&mut self, cx: &mut Context<Self>) {
        let Some(Place::Dir(dir)) = self.terminal_place() else {
            return;
        };
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if search.quick.is_some() {
            return;
        }
        let root = project_root(&dir);
        search.quick_task = Some(cx.spawn(async move |this, cx| {
            let (root, list) = cx
                .background_spawn(async move {
                    let list = tree::candidates(&root);
                    (root, list)
                })
                .await;
            let _ = this.update(cx, |r, cx| {
                if let Some(s) = r.search.as_mut() {
                    s.quick = Some(QuickFiles {
                        root,
                        list: Arc::new(list),
                    });
                }
                cx.notify();
            });
        }));
    }

    /// As linhas da lista de arquivos (já filtradas pela busca).
    pub(super) fn file_rows(&self, quick: Option<&QuickFiles>, query: &str) -> Vec<Row> {
        let Some(q) = quick else {
            return if matches!(self.terminal_place(), Some(Place::Dir(_))) {
                Vec::new()
            } else {
                vec![Row::new(Pick::Action(Action::None), t!("search.no_folder"))]
            };
        };
        pick_files(&q.list, query)
            .into_iter()
            .map(|rel| {
                let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel.as_str()));
                let row = Row::new(Pick::File(q.root.join(&rel)), name.to_owned());
                if dir.is_empty() {
                    row
                } else {
                    row.detail(dir.to_owned())
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasos_primeiro_e_busca_pelo_nome() {
        let list: Vec<String> = ["src/deep/x.rs", "README.md", "src/main.rs", "Cargo.toml"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(
            pick_files(&list, ""),
            ["README.md", "Cargo.toml", "src/main.rs", "src/deep/x.rs"]
        );
        assert_eq!(pick_files(&list, "main"), ["src/main.rs"]);
    }

    #[test]
    fn raiz_e_a_pasta_do_git() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        assert_eq!(project_root(&dir.path().join("a/b")), dir.path());
    }
}
