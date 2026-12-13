//! Arquivo em conflito: o texto com cada região aberta mostrando o nosso
//! e o deles lado a lado na vertical, com "nosso / deles / ambos" por
//! região, "tudo nosso/deles" e "marcar como resolvido" (só sem
//! marcadores).

use crate::press::Press;
use exodus_core::git::{ConflictRegion, Resolution, Segment};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::ops::Op;
use super::ui::{self, button, c, dim};
use super::view::{GitView, Screen};
use crate::app::theme::{BORDER, TEXT, TEXT_DIM};

/// Linhas de contexto mostradas em volta das regiões.
const CONTEXT: usize = 3;

/// Encurta um trecho comum: só as pontas perto das regiões.
fn trim_context(text: &str, first: bool, last: bool) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= CONTEXT * 2 + 1 {
        return text.trim_end_matches('\n').to_owned();
    }
    let head = if first { &[][..] } else { &lines[..CONTEXT] };
    let tail = if last {
        &[][..]
    } else {
        &lines[lines.len() - CONTEXT..]
    };
    let hidden = lines.len() - head.len() - tail.len();
    let mut out: Vec<String> = head.iter().map(|l| (*l).to_owned()).collect();
    out.push(tp!("git.conflict.hidden_lines", hidden));
    out.extend(tail.iter().map(|l| (*l).to_owned()));
    out.join("\n")
}

impl GitView {
    /// A tela do conflito.
    pub(super) fn conflict_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some((path, file)) = self.conflict.clone() else {
            return div().into_any_element();
        };
        let open = file.regions().len();
        let total = file.segments.len();
        let mut region = 0;
        let mut blocks = Vec::new();
        for (i, seg) in file.segments.iter().enumerate() {
            match seg {
                Segment::Text(t) => {
                    blocks.push(context_block(&trim_context(t, i == 0, i + 1 == total)))
                }
                Segment::Region(r) => {
                    blocks.push(self.region_block(&path, region, r, cx));
                    region += 1;
                }
            }
        }
        let header = self.conflict_header(&path, open, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("git-cf-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .font_family(self.mono.clone())
                    .text_size(px(12.0))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(blocks),
            )
            .into_any_element()
    }

    fn conflict_header(&self, path: &str, open: usize, cx: &mut Context<Self>) -> AnyElement {
        let title = Self::conflict_title(path, open, cx);
        let path = path.to_owned();
        let p = path.clone();
        let resolved = open == 0;
        let all = |how: Resolution, label: &'static str, id: &'static str| {
            let path = path.clone();
            button(id, label).on_press(cx.listener(move |v, _, _, cx| {
                v.run_op(
                    Op::ResolveAll {
                        path: path.clone(),
                        how,
                    },
                    cx,
                );
            }))
        };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(all(
                Resolution::Ours,
                t!("git.conflict.all_ours"),
                "git-cf-ours",
            ))
            .child(all(
                Resolution::Theirs,
                t!("git.conflict.all_theirs"),
                "git-cf-theirs",
            ))
            .child(div().flex_1())
            .child(
                ui::primary("git-cf-done", t!("git.conflict.mark_resolved"), resolved).on_press(
                    cx.listener(move |v, _, _, cx| v.run_op(Op::MarkResolved(p.clone()), cx)),
                ),
            );
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(6.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(title)
            .child(actions)
            .into_any_element()
    }

    /// Primeira linha do cabeçalho: voltar, o arquivo e quantos faltam.
    fn conflict_title(path: &str, open: usize, cx: &mut Context<Self>) -> gpui::Div {
        let count = tp!("git.conflict.open", open);
        // Duas linhas: numa só, os quatro botões não cabem no painel.
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                button("git-cf-back", "←").on_press(cx.listener(|v, _, _, cx| {
                    v.screen = Screen::Main;
                    v.conflict = None;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(c(TEXT))
                    .child(SharedString::from(path.to_owned())),
            )
            .child(dim(count))
    }

    fn region_block(
        &self,
        path: &str,
        index: usize,
        r: &ConflictRegion,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pick = |how: Resolution, label: &'static str| {
            let path = path.to_owned();
            let id = SharedString::from(format!("git-cf-{index}-{label}"));
            button(id, label).on_press(cx.listener(move |v, _, _, cx| {
                let op = Op::ResolveRegion {
                    path: path.clone(),
                    index,
                    how,
                };
                v.run_op(op, cx);
            }))
        };
        let side = |label: String, text: &str, bg: u32| {
            div().p(px(6.0)).bg(c(bg)).child(dim(label)).child(
                div()
                    .text_color(c(TEXT))
                    .child(SharedString::from(text.trim_end_matches('\n').to_owned())),
            )
        };
        let ours = t!("git.conflict.ours_label", label = r.ours_label());
        let theirs = t!("git.conflict.theirs_label", label = r.theirs_label());
        div()
            .flex()
            .flex_col()
            .rounded(px(6.0))
            .border_1()
            .border_color(c(ui::CONFLICT))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .child(dim(t!("git.conflict.title", n = index + 1)).text_color(c(ui::CONFLICT)))
                    .child(div().flex_1())
                    .child(pick(Resolution::Ours, t!("git.conflict.ours")))
                    .child(pick(Resolution::Theirs, t!("git.conflict.theirs")))
                    .child(pick(Resolution::Both, t!("git.conflict.both"))),
            )
            .child(side(ours, &r.ours, ui::ADDED_BG))
            .child(side(theirs, &r.theirs, ui::HUNK_BG))
            .into_any_element()
    }
}

fn context_block(text: &str) -> AnyElement {
    div()
        .text_color(c(TEXT_DIM))
        .child(SharedString::from(text.to_owned()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contexto_longo_vira_pontas() {
        let text: String = (1..=20).map(|i| format!("l{i}\n")).collect();
        let t = trim_context(&text, false, false);
        assert!(t.starts_with("l1\nl2\nl3\n⋯ 14 linhas\nl18"));
        assert!(trim_context(&text, true, false).starts_with("⋯ 17 linhas"));
        assert_eq!(trim_context("a\nb\n", false, false), "a\nb");
    }
}
