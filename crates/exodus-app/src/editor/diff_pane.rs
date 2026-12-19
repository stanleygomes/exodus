//! "Ver mudanças": o diff do arquivo dentro da aba de editor. Usa o
//! modelo de diff e seleção do `git_panel` ([`DiffDoc`]: unificado ou lado
//! a lado, clique/Ctrl+clique/arrasto escolhe linhas, stage/descartar por
//! linha ou trecho com [`ops::run`]) e soma o que o painel não tem:
//! realce de sintaxe dos dois lados e rolagem lateral (Shift+roda ou
//! roda horizontal).

use crate::press::Press;
use std::ops::Range;

use exodus_core::git::{PatchAction, Repo};
use gpui::{
    AnyElement, AppContext, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ScrollEvent, SharedString, Styled, UniformListScrollHandle, Window, div, px, uniform_list,
};

use super::compare::{self, CompareWith, Loaded};
use super::style;
use super::tab::{EditorTab, Notice};
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::git_panel::diff_model::{DiffDoc, DiffSource, Layout};
use crate::git_panel::ops::{self, Op};
use crate::notes::style::button;
use crate::text_edit::highlight::Span;

/// Altura de uma linha do diff.
pub(super) const ROW_H: f32 = 20.0;

/// O diff aberto na aba.
pub struct DiffPane {
    pub(super) doc: DiffDoc,
    /// O repositório (só no diff do git).
    repo: Option<Repo>,
    pub(super) old_spans: Vec<Vec<Span>>,
    pub(super) new_spans: Vec<Vec<Span>>,
    scroll: UniformListScrollHandle,
    pub(super) scroll_x: f32,
    pub(super) dragging: bool,
    /// Há staged e não staged: o cabeçalho deixa trocar.
    both: bool,
}

impl EditorTab {
    /// Abre (ou fecha) o diff do arquivo, lido numa tarefa de fundo.
    pub(super) fn toggle_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff.take().is_some() {
            if let Some(ed) = self.editor() {
                ed.update(cx, |e, cx| e.focus(window, cx));
            }
            cx.notify();
            return;
        }
        self.reload_diff(true, window, cx);
    }

    /// Relê o diff (do mesmo lado, staged ou não); `open` = abre mesmo se
    /// estava fechado.
    pub(super) fn reload_diff(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let want = self
            .diff
            .as_ref()
            .map_or(DiffSource::Unstaged, |d| d.doc.source.clone());
        self.load_diff(want, open, window, cx);
    }

    /// Troca entre o diff não staged e o staged.
    fn switch_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.diff else { return };
        let want = if d.doc.source == DiffSource::Staged {
            DiffSource::Unstaged
        } else {
            DiffSource::Staged
        };
        self.load_diff(want, false, window, cx);
    }

    /// Compara o texto do editor com outro arquivo ou texto (o diff abre
    /// no lugar do editor, como o "Ver mudanças").
    pub fn compare_with(&mut self, with: CompareWith, window: &mut Window, cx: &mut Context<Self>) {
        self.load_diff(DiffSource::Compare(with), true, window, cx);
    }

    fn load_diff(
        &mut self,
        want: DiffSource,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.path.clone();
        let (lang, theme) = (self.lang, style::syntax_theme(cx));
        let current = self.editor().map(|e| e.read(cx).text());
        let compare = matches!(want, DiffSource::Compare(_));
        let task =
            cx.background_spawn(async move { compare::load(&path, want, current, (lang, &theme)) });
        cx.spawn_in(window, async move |this, cx| {
            let loaded = task.await;
            let _ = this.update_in(cx, |t, _, cx| t.diff_loaded(loaded, (open, compare), cx));
        })
        .detach();
    }

    fn diff_loaded(
        &mut self,
        loaded: Loaded,
        (open, compare): (bool, bool),
        cx: &mut Context<Self>,
    ) {
        if !open && self.diff.is_none() {
            return;
        }
        let ready = match loaded {
            Loaded::Ready(r) => *r,
            Loaded::Same | Loaded::Failed(_) => {
                self.diff = None;
                if open {
                    let text = match loaded {
                        Loaded::Failed(e) => e,
                        _ if compare => t!("editor.diff.same").to_owned(),
                        _ => t!("editor.diff.no_changes").to_owned(),
                    };
                    self.notice = Some(Notice::Info(text.into()));
                }
                cx.notify();
                return;
            }
        };
        let layout = self.diff.as_ref().map_or(Layout::Unified, |d| d.doc.layout);
        let (scroll, scroll_x) = self.diff.take().map_or_else(
            || (UniformListScrollHandle::new(), 0.0),
            |d| (d.scroll, d.scroll_x),
        );
        self.diff = Some(DiffPane {
            doc: DiffDoc::new(ready.file, ready.source, layout),
            repo: ready.repo,
            old_spans: ready.old_spans,
            new_spans: ready.new_spans,
            scroll,
            scroll_x,
            dragging: false,
            both: ready.both,
        });
        cx.notify();
    }

    /// Stage/descartar as linhas escolhidas (ou o trecho `hunk`).
    fn apply_picks(&mut self, action: PatchAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.diff else { return };
        let Some(repo) = d.repo.clone() else { return };
        let picks = d.doc.picks();
        if picks.is_empty() {
            return;
        }
        let op = Op::Apply {
            file: d.doc.file.clone(),
            picks,
            action,
        };
        let task = cx.background_spawn(async move { ops::run(&repo, &op) });
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            let _ = this.update_in(cx, |t, window, cx| {
                if let Err(e) = r {
                    t.notice = Some(Notice::Info(
                        crate::git_panel::human::explain(&e).title.into(),
                    ));
                }
                t.reload_diff(false, window, cx);
                t.refresh_marks(cx);
            });
        })
        .detach();
    }

    fn diff_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.diff.as_ref()?;
        let (added, removed) = d.doc.stats();
        let split = d.doc.layout == Layout::Split;
        let actions = d.doc.source.actions();
        let picked = d.doc.selected.len();
        let mut bar = div()
            .font_family(crate::app::theme::UI_FONT)
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(3.0))
            .border_b_1()
            .border_color(ui_color(BORDER))
            .child(
                button("diff-back", t!("editor.diff.back"))
                    .on_press(cx.listener(|t, _, w, cx| t.toggle_diff(w, cx))),
            )
            .child(dim(format!("+{added} −{removed}")))
            .child(self.side_switch(d, cx))
            .child(
                button(
                    "diff-mode",
                    if split {
                        t!("editor.diff.unified")
                    } else {
                        t!("editor.diff.split")
                    },
                )
                .on_press(cx.listener(move |t, _, _, cx| {
                    if let Some(d) = &mut t.diff {
                        d.doc.set_layout(if split {
                            Layout::Unified
                        } else {
                            Layout::Split
                        });
                    }
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(dim(match picked {
                0 if actions.is_empty() => String::new(),
                0 => t!("editor.diff.pick_hint").to_owned(),
                n => tp!("editor.diff.lines", n),
            }));
        for &action in actions {
            let label = match action {
                PatchAction::Stage => t!("git.stage"),
                PatchAction::Unstage => t!("git.unstage"),
                PatchAction::Discard => t!("dialog.discard"),
            };
            bar = bar.child(
                button(SharedString::from(format!("diff-{action:?}")), label)
                    .on_press(cx.listener(move |t, _, w, cx| t.apply_picks(action, w, cx))),
            );
        }
        Some(bar.into_any_element())
    }

    /// Qual lado está aberto e, com staged e não staged, o botão que troca.
    fn side_switch(&self, d: &DiffPane, cx: &mut Context<Self>) -> AnyElement {
        if let DiffSource::Compare(with) = &d.doc.source {
            return dim(t!("editor.diff.compare_with", name = with.label())).into_any_element();
        }
        let staged = d.doc.source == DiffSource::Staged;
        let side = dim(if staged {
            t!("editor.diff.staged")
        } else {
            t!("editor.diff.unstaged")
        });
        if !d.both {
            return side.into_any_element();
        }
        let other = if staged {
            t!("editor.diff.view_unstaged")
        } else {
            t!("editor.diff.view_staged")
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(side)
            .child(
                button("diff-side", other)
                    .on_press(cx.listener(|t, _, w, cx| t.switch_side(w, cx))),
            )
            .into_any_element()
    }

    /// A tela do diff (cabeçalho e linhas visíveis).
    pub(super) fn diff_body(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = &self.diff else {
            return div().into_any_element();
        };
        let (count, scroll) = (d.doc.rows.len(), d.scroll.clone());
        let list = uniform_list(
            "editor-diff",
            count,
            cx.processor(|t: &mut Self, range: Range<usize>, _, cx| {
                range.map(|i| t.diff_row(i, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .font_family(self.mono.clone())
            .text_size(px(12.5))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|t, _, _, _| {
                    if let Some(d) = &mut t.diff {
                        d.dragging = false;
                    }
                }),
            )
            .on_scroll(cx.listener(Self::diff_scroll_x))
            .children(self.diff_header(cx))
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    /// Rolagem lateral: roda horizontal ou Shift+roda.
    fn diff_scroll_x(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &mut self.diff else { return };
        let delta = e.delta.pixel_delta(px(ROW_H));
        let dx = if e.modifiers.shift {
            f32::from(delta.y)
        } else {
            f32::from(delta.x)
        };
        if dx != 0.0 {
            d.scroll_x = (d.scroll_x - dx).max(0.0);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

fn dim(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(11.5))
        .text_color(ui_color(TEXT_DIM))
        .child(text.into())
}
