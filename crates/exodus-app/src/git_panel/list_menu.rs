//! O menu de clique direito da lista de mudanças (dono, 2026-12-28), no
//! desenho do menu da aba Arquivos: abrir o arquivo (no editor, não o
//! diff), stage/unstage, descartar, mostrar na aba Arquivos, terminal na
//! pasta, copiar o caminho e, no não rastreado, ignorar no `.gitignore`.

use gpui::{
    ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, SharedString, Styled, anchored, deferred, div, px,
};

use super::groups::{Entry, GroupKind};
use super::view::GitView;
use crate::app::theme::{self, FLOAT_BORDER, FLOAT_TINT, HOVER, TEXT};

/// O que a lista do Git pede à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitEvent {
    /// Abrir o arquivo no cartão (o editor).
    OpenFile(std::path::PathBuf),
    /// Mostrar o arquivo na aba Arquivos.
    Reveal(std::path::PathBuf),
    /// Aba nova de terminal nesta pasta.
    Terminal(std::path::PathBuf),
}

impl EventEmitter<GitEvent> for GitView {}

/// O que uma linha do menu faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Abre o arquivo no editor.
    Open,
    /// Stage (ou unstage, no grupo Staged).
    Stage,
    /// Descarta a mudança (pergunta).
    Discard,
    /// Mostra na aba Arquivos.
    Reveal,
    /// Terminal na pasta do arquivo.
    Terminal,
    /// Copia o caminho completo.
    CopyPath,
    /// Copia o caminho relativo à raiz do repositório.
    CopyRelative,
    /// Põe no `.gitignore`.
    Ignore,
}

/// O menu aberto.
#[derive(Debug, Clone)]
pub(super) struct RowMenu {
    pub at: Point<Pixels>,
    pub kind: GroupKind,
    pub entry: Entry,
}

/// O que o menu oferece para um arquivo do grupo `kind`.
#[must_use]
pub fn acts(kind: GroupKind, deleted: bool) -> Vec<Act> {
    let mut out = Vec::new();
    if !deleted {
        out.push(Act::Open);
    }
    if kind != GroupKind::Conflicts {
        out.push(Act::Stage);
    }
    if matches!(kind, GroupKind::Changes | GroupKind::Untracked) {
        out.push(Act::Discard);
    }
    if !deleted {
        out.push(Act::Reveal);
    }
    out.extend([Act::Terminal, Act::CopyPath, Act::CopyRelative]);
    if kind == GroupKind::Untracked {
        out.push(Act::Ignore);
    }
    out
}

/// O `.gitignore` com `rel` no fim (ancorado na raiz, `/rel`), sem
/// repetir e com a quebra de linha no lugar.
#[must_use]
pub fn with_ignored(existing: &str, rel: &str) -> String {
    let line = format!("/{rel}");
    if existing
        .lines()
        .any(|l| l.trim() == line || l.trim() == rel)
    {
        return existing.to_owned();
    }
    let mut out = existing.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&line);
    out.push('\n');
    out
}

fn label(act: Act, kind: GroupKind) -> &'static str {
    match act {
        Act::Open => t!("git.menu.open"),
        Act::Stage if kind == GroupKind::Staged => t!("git.unstage_tip"),
        Act::Stage => t!("git.stage_tip"),
        Act::Discard => t!("git.discard_tip"),
        Act::Reveal => t!("git.menu.reveal"),
        Act::Terminal => t!("files.menu.terminal"),
        Act::CopyPath => t!("files.menu.copy_path"),
        Act::CopyRelative => t!("files.menu.copy_relative"),
        Act::Ignore => t!("git.menu.ignore"),
    }
}

impl GitView {
    /// Abre o menu do arquivo em `at`.
    pub(super) fn open_row_menu(
        &mut self,
        at: Point<Pixels>,
        kind: GroupKind,
        entry: Entry,
        cx: &mut Context<Self>,
    ) {
        self.list.cursor = Some((kind, entry.path.clone()));
        self.list.menu = Some(RowMenu { at, kind, entry });
        cx.notify();
    }

    fn run_act(&mut self, act: Act, m: &RowMenu, cx: &mut Context<Self>) {
        let full = self.full_path(&m.entry.path);
        match (act, full) {
            (Act::Stage, _) => self.toggle_stage(m.kind, &m.entry, cx),
            (Act::Discard, _) => self.ask_discard(&m.entry, cx),
            (Act::CopyRelative, _) => {
                cx.write_to_clipboard(ClipboardItem::new_string(m.entry.path.clone()));
            }
            (Act::Ignore, _) => self.ignore(&m.entry.path, cx),
            (Act::Open, Some(p)) => cx.emit(GitEvent::OpenFile(p)),
            (Act::Reveal, Some(p)) => cx.emit(GitEvent::Reveal(p)),
            (Act::Terminal, Some(p)) => {
                if let Some(dir) = p.parent() {
                    cx.emit(GitEvent::Terminal(dir.to_path_buf()));
                }
            }
            (Act::CopyPath, Some(p)) => {
                cx.write_to_clipboard(ClipboardItem::new_string(p.to_string_lossy().into_owned()));
            }
            _ => {}
        }
    }

    /// Põe o arquivo no `.gitignore` da raiz e relê.
    fn ignore(&mut self, rel: &str, cx: &mut Context<Self>) {
        let Some(file) = self.full_path(".gitignore") else {
            return;
        };
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        if let Err(e) = std::fs::write(&file, with_ignored(&old, rel)) {
            tracing::warn!(error = %e, "gitignore não gravou");
            self.notice = Some(t!("git.menu.ignore_failed").into());
        }
        self.schedule_refresh(std::time::Duration::ZERO, cx);
    }

    /// O menu aberto, por cima de tudo.
    pub(super) fn row_menu_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let m = self.list.menu.clone()?;
        let deleted = m.entry.letter == 'D';
        let items: Vec<_> = acts(m.kind, deleted)
            .into_iter()
            .enumerate()
            .map(|(i, act)| {
                let m = m.clone();
                div()
                    .id(("git-menu", i))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .hover(|s| s.bg(theme::color(HOVER)))
                    .cursor_pointer()
                    .child(label(act, m.kind))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.list.menu = None;
                            v.run_act(act, &m, cx);
                            cx.notify();
                        }),
                    )
            })
            .collect();
        let panel = div()
            .id("git-menu")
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
                    .child(SharedString::from(m.entry.name().to_owned())),
            )
            .children(items)
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.list.menu = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(m.at).child(panel)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_por_grupo() {
        let u = acts(GroupKind::Untracked, false);
        assert!(u.contains(&Act::Ignore) && u.contains(&Act::Discard));
        let s = acts(GroupKind::Staged, false);
        assert!(!s.contains(&Act::Discard) && !s.contains(&Act::Ignore));
        assert!(
            !acts(GroupKind::Changes, true).contains(&Act::Open),
            "apagado"
        );
    }

    #[test]
    fn gitignore_sem_repetir() {
        assert_eq!(with_ignored("", "a.log"), "/a.log\n");
        assert_eq!(with_ignored("target", "a.log"), "target\n/a.log\n");
        assert_eq!(with_ignored("/a.log\n", "a.log"), "/a.log\n");
    }
}
