//! O teclado na lista da aba Arquivos, como no Finder e no VS Code: ↑/↓
//! andam, → abre a pasta (aberta: desce para dentro), ← fecha (fechada ou
//! arquivo: sobe para a pasta de cima), Enter abre o arquivo ou a pasta,
//! Esc volta para a busca. Na busca, ↓ entra na lista.

use std::path::{Path, PathBuf};

use gpui::{Context, Focusable, KeyDownEvent, ScrollStrategy, Window};

use super::FilesView;

/// Uma linha visível, para andar: caminho, é pasta, está aberta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// Caminho completo.
    pub path: PathBuf,
    /// É pasta?
    pub dir: bool,
    /// Pasta aberta?
    pub open: bool,
}

/// O que uma tecla faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// O cursor vai para esta linha.
    Move(PathBuf),
    /// Abre ou fecha esta pasta.
    Toggle(PathBuf),
    /// Abre este arquivo no cartão.
    Open(PathBuf),
    /// O foco volta ao campo de busca.
    Search,
    /// Nada.
    None,
}

/// O que `key` faz com o cursor em `cursor` (sem cursor, a primeira
/// linha). `root`: a pasta da árvore (← não sobe além dela).
#[must_use]
pub fn step(spots: &[Spot], cursor: Option<&Path>, key: &str, root: &Path) -> Step {
    let at = cursor.and_then(|c| spots.iter().position(|s| s.path == c));
    let Some(i) = at else {
        return match (key, spots.first()) {
            ("escape", _) => Step::Search,
            (_, Some(first)) => Step::Move(first.path.clone()),
            (_, None) => Step::None,
        };
    };
    let here = &spots[i];
    let go = |j: usize| {
        spots
            .get(j)
            .map_or(Step::None, |s| Step::Move(s.path.clone()))
    };
    match key {
        "down" => go(i + 1),
        "up" if i == 0 => Step::Search,
        "up" => go(i - 1),
        "right" if here.dir && !here.open => Step::Toggle(here.path.clone()),
        "right" if here.dir => go(i + 1),
        "left" if here.dir && here.open => Step::Toggle(here.path.clone()),
        "left" => match here.path.parent() {
            Some(p) if p != root && spots.iter().any(|s| s.path == p) => Step::Move(p.into()),
            _ => Step::None,
        },
        "enter" if here.dir => Step::Toggle(here.path.clone()),
        "enter" => Step::Open(here.path.clone()),
        "escape" => Step::Search,
        _ => Step::None,
    }
}

impl FilesView {
    /// As linhas visíveis, para andar.
    pub(super) fn spots(&self) -> Vec<Spot> {
        self.lines()
            .iter()
            .map(|l| {
                let p = self.parts(l);
                Spot {
                    path: p.path,
                    dir: p.dir,
                    open: p.open,
                }
            })
            .collect()
    }

    /// Uma tecla com a lista focada.
    pub(super) fn on_list_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = &e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let Some(root) = self.tree.as_ref().map(|t| t.root().to_path_buf()) else {
            return;
        };
        let key = e.keystroke.key.as_str();
        if key == "space" || (key == "escape" && self.preview.is_some()) {
            if key == "escape" {
                self.preview = None;
            } else if !self.toggle_preview(cx) {
                return;
            }
            cx.stop_propagation();
            return cx.notify();
        }
        let spots = self.spots();
        match step(&spots, self.cursor.as_deref(), key, &root) {
            Step::Move(p) => {
                self.move_cursor(p.clone(), &spots, cx);
                // A prévia aberta acompanha o cursor, como no Quick Look.
                if self.preview.is_some() {
                    self.show_preview(p, cx);
                }
            }
            Step::Toggle(p) => self.toggle(&p, cx),
            Step::Open(p) => self.open(p, cx),
            Step::Search => {
                let focus = self.search.focus_handle(cx);
                window.focus(&focus, cx);
            }
            Step::None => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// ↓ no campo de busca: o foco desce para a lista, na primeira linha.
    pub(super) fn enter_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spots = self.spots();
        if let Some(first) = spots.first() {
            let keep = self
                .cursor
                .as_ref()
                .is_some_and(|c| spots.iter().any(|s| &s.path == c));
            if !keep || !self.query.trim().is_empty() {
                self.move_cursor(first.path.clone(), &spots, cx);
            }
            window.focus(&self.list_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn move_cursor(&mut self, path: PathBuf, spots: &[Spot], cx: &mut Context<Self>) {
        if let Some(i) = spots.iter().position(|s| s.path == path) {
            self.scroll.scroll_to_item(i, ScrollStrategy::Center);
        }
        self.cursor = Some(path);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(p: &str, dir: bool, open: bool) -> Spot {
        Spot {
            path: PathBuf::from(p),
            dir,
            open,
        }
    }

    fn list() -> Vec<Spot> {
        vec![
            spot("/r/src", true, true),
            spot("/r/src/main.rs", false, false),
            spot("/r/docs", true, false),
            spot("/r/a.md", false, false),
        ]
    }

    #[test]
    fn setas_andam_abrem_e_sobem() {
        let (l, r) = (list(), Path::new("/r"));
        let at = |p: &str, k: &str| step(&l, Some(Path::new(p)), k, r);
        assert_eq!(step(&l, None, "down", r), Step::Move("/r/src".into()));
        assert_eq!(at("/r/src", "down"), Step::Move("/r/src/main.rs".into()));
        assert_eq!(at("/r/src", "up"), Step::Search);
        assert_eq!(at("/r/a.md", "down"), Step::None);
        assert_eq!(at("/r/docs", "right"), Step::Toggle("/r/docs".into()));
        assert_eq!(at("/r/src", "right"), Step::Move("/r/src/main.rs".into()));
        assert_eq!(at("/r/src", "left"), Step::Toggle("/r/src".into()));
        assert_eq!(at("/r/src/main.rs", "left"), Step::Move("/r/src".into()));
        assert_eq!(at("/r/a.md", "left"), Step::None);
        assert_eq!(at("/r/a.md", "enter"), Step::Open("/r/a.md".into()));
        assert_eq!(at("/r/docs", "enter"), Step::Toggle("/r/docs".into()));
        assert_eq!(at("/r/a.md", "escape"), Step::Search);
        assert_eq!(at("/r/a.md", "x"), Step::None);
    }
}
