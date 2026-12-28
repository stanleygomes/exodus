//! A linha de um arquivo na lista de mudanças, no jeito da aba Arquivos
//! (dono, 2026-12-28): ícone do tipo (o pack da lateral), o nome que
//! encolhe com "…", a pasta apagada, os botões no hover e a letra do
//! estado no fim, na cor dele. O arquivo do cursor (ou o aberto no diff)
//! fica numa pílula na cor de destaque; linhas zebradas bem de leve.
//! Arrastar a linha para o terminal cola o caminho.

use crate::press::Press;

use exodus_core::git::{ChangeKind, FileChange};
use gpui::{
    AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::diff_model::DiffSource;
use super::groups::{Entry, GroupKind};
use super::ops::Op;
use super::ui::{self, c, icon, letter_color};
use super::view::GitView;
use crate::app::theme::{self, ACCENT, GROUP_BG, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};
use crate::files::drag::{FileGhost, payload};
use crate::files::glyph::glyph;

/// Como a linha aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    /// Normal (`true` = linha ímpar, com o fundo da zebra).
    Plain(bool),
    /// A pílula na cor de destaque.
    Pill,
    /// Aberta no diff com o foco fora da lista: cinza.
    Inactive,
}

/// Branco sobre a pílula.
fn on_pill() -> gpui::Hsla {
    theme::solid(0xFF_FFFF)
}

impl GitView {
    /// O arquivo está aberto no painel do diff?
    pub(super) fn is_open(&self, kind: GroupKind, entry: &Entry) -> bool {
        let Some(source) = source_of(kind) else {
            return false;
        };
        self.diff
            .as_ref()
            .is_some_and(|d| d.source == source && d.file.path() == entry.path)
    }

    /// A linha do arquivo `e` do grupo `g`, recuada `depth` níveis.
    pub(super) fn entry_row(
        &self,
        (g, e, depth): (usize, usize, usize),
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((kind, entry)) = self
            .groups
            .get(g)
            .and_then(|gr| gr.entries.get(e).map(|en| (gr.kind, en.clone())))
        else {
            return div().into_any_element();
        };
        let id = SharedString::from(format!("git-entry-{g}-{e}"));
        let pill = look == Look::Pill;
        let row = div()
            .id(id.clone())
            .group(id.clone())
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(8.0 + depth as f32 * 14.0))
            .pr(px(8.0))
            .rounded(px(theme::ROW_RADIUS - 3.0))
            .text_size(px(13.0))
            .cursor_pointer()
            .map(|d| match look {
                Look::Pill => d.bg(c(ACCENT)).text_color(on_pill()),
                Look::Inactive => d.bg(c(ROW_SELECTED)).text_color(c(TEXT)),
                Look::Plain(odd) => d
                    .when(odd, |d| d.bg(c(GROUP_BG)))
                    .text_color(c(TEXT))
                    .hover(|s| s.bg(c(HOVER))),
            })
            .when(self.list.tree, |d| {
                d.child(crate::files::glyph::chevron(false, false))
            })
            .child(glyph(
                crate::files::kind::of(std::path::Path::new(&entry.path), false),
                pill,
            ))
            .child(name_and_folder(
                entry.name(),
                entry.folder(),
                pill,
                !self.list.tree,
            ))
            .child(div().flex_1())
            .child(ui::hover_actions(
                id,
                self.entry_actions(kind, &entry, g, e, cx),
            ))
            .child(letter(entry.letter, pill));
        let row = self.row_events(row, kind, &entry, cx);
        div()
            .w_full()
            .h(px(ui::LIST_ROW_H))
            .px(px(6.0))
            .child(row)
            .into_any_element()
    }

    /// Clique (abre o diff), clique direito (menu) e arrastar (caminho).
    fn row_events(
        &self,
        row: gpui::Stateful<gpui::Div>,
        kind: GroupKind,
        entry: &Entry,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = entry.clone();
        let mut row = row
            .on_press(cx.listener(move |v, _, w, cx| {
                v.list.cursor = Some((kind, open.path.clone()));
                w.focus(&v.list.focus, cx);
                v.open_entry(kind, &open, cx);
            }))
            // no-pointer: o clique direito abre o menu, não é ação.
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener({
                    let entry = entry.clone();
                    move |v, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        v.open_row_menu(e.position, kind, entry.clone(), cx);
                    }
                }),
            );
        if let Some(full) = self.full_path(&entry.path) {
            let name = SharedString::from(entry.name().to_owned());
            row = row.on_drag(payload(full), move |_, _, _, cx| {
                cx.new(|_| FileGhost(name.clone()))
            });
        }
        row
    }

    fn entry_actions(
        &self,
        kind: GroupKind,
        entry: &Entry,
        g: usize,
        e: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let id = |what: &str| SharedString::from(format!("git-{what}-{g}-{e}"));
        let mut out = Vec::new();
        if kind != GroupKind::Staged && entry.change.is_some() {
            let entry = entry.clone();
            out.push(
                ui::icon_button(id("discard"), icon::DISCARD, t!("git.discard_tip"))
                    .on_press(cx.listener(move |v, _, _, cx| v.ask_discard(&entry, cx)))
                    .into_any_element(),
            );
        }
        let (svg, tip) = match kind {
            GroupKind::Staged => (icon::UNSTAGE, t!("git.unstage_tip")),
            _ => (icon::STAGE, t!("git.stage_tip")),
        };
        let entry = entry.clone();
        out.push(
            ui::icon_button(id("stage"), svg, tip)
                .on_press(cx.listener(move |v, _, _, cx| v.toggle_stage(kind, &entry, cx)))
                .into_any_element(),
        );
        out
    }

    /// Stage (ou unstage, no grupo Staged) do arquivo.
    pub(super) fn toggle_stage(&mut self, kind: GroupKind, entry: &Entry, cx: &mut Context<Self>) {
        let path = vec![entry.path.clone()];
        let op = match kind {
            GroupKind::Staged => Op::Unstage(path),
            _ => Op::Stage(path),
        };
        self.run_op(op, cx);
    }

    /// Pergunta antes de descartar a mudança do arquivo.
    pub(super) fn ask_discard(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let Some(change) = entry.change.clone() else {
            return;
        };
        let question = discard_question(&change);
        self.ask(&question, t!("dialog.discard"), Op::Discard(change), cx);
    }

    /// Abre o diff do arquivo (ou o conflito).
    pub(super) fn open_entry(&mut self, kind: GroupKind, entry: &Entry, cx: &mut Context<Self>) {
        match source_of(kind) {
            Some(source) => self.open_diff(entry.path.clone(), source, cx),
            None => self.open_conflict(entry.path.clone(), cx),
        }
    }
}

/// De onde vem o diff do grupo (`None` = conflito).
pub(super) const fn source_of(kind: GroupKind) -> Option<DiffSource> {
    match kind {
        GroupKind::Staged => Some(DiffSource::Staged),
        GroupKind::Changes => Some(DiffSource::Unstaged),
        GroupKind::Untracked => Some(DiffSource::Untracked),
        GroupKind::Conflicts => None,
    }
}

/// O nome (encolhe com "…") e a pasta apagada depois.
pub(super) fn name_and_folder(
    name: &str,
    folder: &str,
    pill: bool,
    with_folder: bool,
) -> AnyElement {
    let dim = if pill { on_pill() } else { c(TEXT_DIM) };
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_shrink(1.0)
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(SharedString::from(name.to_owned())),
        )
        .when(with_folder && !folder.is_empty(), |d| {
            d.child(
                div()
                    .min_w_0()
                    .flex_shrink(2.0)
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(dim)
                    .opacity(if pill { 0.8 } else { 1.0 })
                    .child(SharedString::from(folder.to_owned())),
            )
        })
        .into_any_element()
}

/// A letra do estado no fim da linha, na cor dele (branca na pílula).
pub(super) fn letter(l: char, pill: bool) -> AnyElement {
    div()
        .flex_none()
        .w(px(12.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if pill { on_pill() } else { c(letter_color(l)) })
        .child(SharedString::from(l.to_string()))
        .into_any_element()
}

fn discard_question(change: &FileChange) -> String {
    if change.kind == ChangeKind::Untracked {
        t!("git.ask_delete_untracked", path = change.path)
    } else {
        t!("git.ask_discard", path = change.path)
    }
}
