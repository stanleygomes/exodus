//! O cartão ao lado dos terminais (dono, 2026-12-14): o diff que o Git
//! abre e o arquivo que a aba Arquivos abre (dono, 2026-12-16) vão para
//! um cartão igual aos dos painéis, à direita da árvore da aba. Um só
//! cartão: o último aberto é o que aparece. Cabeçalho com o nome do
//! arquivo, a pasta, maximizar e fechar. O arquivo em si é
//! `file_card.rs`.

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::card_side::CardDrag;
use super::chrome::{self, icon};
use super::pane_card::PANE_RADIUS;
use super::rows::Ghost;
use super::theme::{self, BORDER, CARD_BG, TEXT, TEXT_DIM};
use crate::git_panel::{DiffPane, GitView};
use crate::press::Press;

/// Altura do cabeçalho (a dos painéis de terminal).
const HEAD_H: f32 = 38.0;

/// Qual cartão mostrar quando há os dois.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Side {
    /// O diff do Git.
    #[default]
    Diff,
    /// O arquivo da aba Arquivos.
    File,
}

/// O que o cartão mostra agora.
pub(super) struct Shown {
    body: AnyElement,
    path: String,
    zoomed: bool,
    modified: bool,
    kind: Side,
}

impl Root {
    /// Cria a vista do painel do diff quando o Git abre o primeiro (ou o
    /// Git mudou de vista); um diff novo passa à frente do arquivo.
    pub(super) fn sync_diff_pane(&mut self, git: Entity<GitView>, cx: &mut Context<Self>) {
        let path = git.read(cx).diff_path().map(str::to_owned);
        if path.is_some() && path != self.panel.diff_seen {
            self.panel.side = Side::Diff;
        }
        self.panel.diff_seen = path;
        let same = self
            .panel
            .diff_pane
            .as_ref()
            .is_some_and(|p| p.read(cx).git() == &git);
        if same || git.read(cx).diff_path().is_none() {
            return;
        }
        self.panel.diff_pane = Some(cx.new(|cx| DiffPane::new(git, cx)));
    }

    /// O diff aberto: a vista e o arquivo.
    fn shown_diff(&self, cx: &mut Context<Self>) -> Option<Shown> {
        let pane = self.panel.diff_pane.clone()?;
        let pane_ref = pane.read(cx);
        let path = pane_ref.git().read(cx).diff_path()?.to_owned();
        Some(Shown {
            zoomed: pane_ref.zoomed,
            body: pane.into_any_element(),
            path,
            modified: false,
            kind: Side::Diff,
        })
    }

    /// A árvore de painéis da aba com o cartão à direita, se há um diff
    /// ou arquivo aberto.
    pub(super) fn with_diff_pane(&self, tree: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        // O último aberto; sem ele, o outro (se houver).
        let preferred = match self.panel.side {
            Side::File => self.shown_file(cx),
            Side::Diff => self.shown_diff(cx),
        };
        let shown = match (preferred, self.panel.side) {
            (Some(s), _) => Some(s),
            (None, Side::File) => self.shown_diff(cx),
            (None, Side::Diff) => self.shown_file(cx),
        };
        let Some(shown) = shown else {
            return tree;
        };
        let zoomed = shown.zoomed;
        let card = self.side_card(shown, cx);
        self.arrange_card(tree, card, zoomed, cx)
    }

    fn side_card(&self, shown: Shown, cx: &mut Context<Self>) -> AnyElement {
        let head = self.side_head(&shown, cx);
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(PANE_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .child(head)
            .child(div().flex_1().min_h_0().flex().flex_col().child(shown.body))
            .into_any_element()
    }

    fn side_head(&self, shown: &Shown, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let path = shown.path.as_str();
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let zoom_icon = if shown.zoomed {
            icon::RESTORE
        } else {
            icon::MAXIMIZE
        };
        let kind = shown.kind;
        let drag = CardDrag(SharedString::from(name.to_owned()));
        div()
            .id("side-head")
            // Arrastar pelo cabeçalho muda o lado do cartão (`card_side.rs`).
            .on_drag(drag, |d, _, _, cx| cx.new(|_| Ghost(d.0.clone())))
            .flex_none()
            .h(px(HEAD_H))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .text_size(px(14.0))
            // O arquivo ganha o ícone do tipo (o mesmo da aba Arquivos); a
            // pasta dele fica na barra de caminho do editor, embaixo.
            .when(kind == Side::File, |d| {
                let path = std::path::Path::new(path);
                d.child(crate::files::glyph::glyph(
                    crate::files::kind::of(path, false),
                    false,
                ))
            })
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme::color(TEXT))
                    .child(SharedString::from(name.to_owned())),
            )
            .when(shown.modified, |d| {
                d.child(div().text_color(theme::color(TEXT_DIM)).child("●")) // no-i18n: marca
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::color(TEXT_DIM))
                    .when(kind == Side::Diff, |d| {
                        d.child(SharedString::from(dir.to_owned()))
                    }),
            )
            .child(
                chrome::svg_icon_button("side-zoom", zoom_icon, 26.0, 15.0)
                    .tooltip(super::history_tip::text(t!("action.pane_zoom")))
                    .on_press(cx.listener(move |r, _, _, cx| r.zoom_side(kind, cx))),
            )
            .child(
                chrome::svg_icon_button("side-close", icon::CLOSE, 26.0, 15.0)
                    .tooltip(super::history_tip::text(t!("action.pane_close")))
                    .on_press(cx.listener(move |r, _, w, cx| r.close_side(kind, w, cx))),
            )
    }

    fn zoom_side(&mut self, kind: Side, cx: &mut Context<Self>) {
        match kind {
            Side::Diff => {
                if let Some(p) = &self.panel.diff_pane {
                    p.update(cx, |p, cx| {
                        p.zoomed = !p.zoomed;
                        cx.notify();
                    });
                }
            }
            Side::File => {
                if let Some(f) = &mut self.panel.file_card {
                    f.zoomed = !f.zoomed;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn close_side(&mut self, kind: Side, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            Side::Diff => {
                if let Some(p) = &self.panel.diff_pane {
                    let git = p.read(cx).git().clone();
                    git.update(cx, GitView::close_diff_pane);
                }
                self.panel.side = Side::File;
            }
            Side::File => self.close_file_card(window, cx),
        }
        cx.notify();
    }
}

impl Shown {
    /// O arquivo aberto no cartão (de `file_card.rs`).
    pub(super) fn file(body: AnyElement, path: String, zoomed: bool, modified: bool) -> Self {
        Self {
            body,
            path,
            zoomed,
            modified,
            kind: Side::File,
        }
    }
}
