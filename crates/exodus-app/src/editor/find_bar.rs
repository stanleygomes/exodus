//! Barras da aba de editor: buscar/substituir (Ctrl+F/Ctrl+H) e ir para
//! linha (Ctrl+G). Cada campo é um `TextEditor` de uma linha; Enter vai à
//! próxima ocorrência (ou substitui, no campo de substituir), Esc fecha e
//! devolve o foco ao texto.

use std::ops::Range;

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use super::tab::EditorTab;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::notes::style::{button, field};
use crate::text_edit::buffer::Buffer;
use crate::text_edit::model::{After, Selection};
use crate::text_edit::search;
use crate::text_edit::{EditorEvent, TextEditor, rgba_color};

/// Até este tamanho a busca roda na hora, a cada tecla; acima, no fundo.
const SYNC_FIND_BYTES: usize = 1024 * 1024;
const FIND_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(120);

/// A barra aberta.
pub enum Bar {
    /// Buscar (e substituir, se `replace`).
    Find {
        /// Campo da busca.
        query: Entity<TextEditor>,
        /// Campo da substituição (Ctrl+H).
        replace: Option<Entity<TextEditor>>,
        /// Ocorrências e a atual.
        matches: Vec<Range<usize>>,
        /// Índice da atual.
        current: Option<usize>,
        /// Diferencia maiúsculas.
        case: bool,
    },
    /// Ir para linha (`linha` ou `linha:coluna`).
    Goto(Entity<TextEditor>),
}

/// `"12"` ou `"12:5"` → linha e coluna (1 = a primeira).
#[must_use]
pub fn parse_goto(text: &str) -> Option<(u32, u32)> {
    let mut it = text.trim().splitn(2, [':', ',']);
    let line = it.next()?.trim().parse().ok()?;
    let col = it.next().map_or(Some(1), |c| c.trim().parse().ok())?;
    Some((line, col))
}

fn plain(e: &Entity<TextEditor>, cx: &gpui::App) -> String {
    e.read(cx).text()
}

impl EditorTab {
    fn field(
        &mut self,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextEditor> {
        let st = field(&self.mono, hint);
        let ed =
            cx.new(|cx| TextEditor::new("", st, Box::new(crate::text_edit::highlight::Plain), cx));
        let sub = cx.subscribe_in(&ed, window, |t, which, e: &EditorEvent, window, cx| {
            t.on_field(which, *e, window, cx);
        });
        self._subs.push(sub);
        ed
    }

    /// Abre a busca (`replace` = com substituir), com a seleção como texto.
    pub(super) fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let seed = self
            .editor()
            .and_then(|e| e.read(cx).model().selected_text())
            .filter(|s| !s.contains('\n'));
        let query = match &self.bar {
            Some(Bar::Find { query, .. }) => query.clone(),
            _ => self.field("Buscar", window, cx),
        };
        let old_replace = match &self.bar {
            Some(Bar::Find { replace: r, .. }) => r.clone(),
            _ => None,
        };
        let replace = match (replace, old_replace) {
            (true, Some(r)) => Some(r),
            (true, None) => Some(self.field("Substituir por", window, cx)),
            (false, r) => r,
        };
        if let Some(s) = seed {
            query.update(cx, |q, cx| q.reset(&s, cx));
        }
        query.update(cx, |q, cx| {
            q.select_all_text();
            q.focus(window, cx);
        });
        self.bar = Some(Bar::Find {
            query,
            replace,
            matches: Vec::new(),
            current: None,
            case: false,
        });
        self.refresh_find(cx);
    }

    /// Abre o ir para linha.
    pub(super) fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let f = self.field("Linha[:coluna]", window, cx);
        f.update(cx, |f, cx| f.focus(window, cx));
        self.bar = Some(Bar::Goto(f));
        cx.notify();
    }

    /// Fecha a barra e devolve o foco ao texto.
    pub(super) fn close_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bar.take().is_some()
            && let Some(ed) = self.editor()
        {
            ed.update(cx, |e, cx| {
                e.set_found(Vec::new(), None, cx);
                e.focus(window, cx);
            });
        }
        self.notice = self
            .notice
            .take()
            .filter(|n| !matches!(n, super::tab::Notice::Info(_)));
        cx.notify();
    }

    fn on_field(
        &mut self,
        which: &Entity<TextEditor>,
        e: EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Escape => self.close_bar(window, cx),
            EditorEvent::Changed => self.refresh_find(cx),
            EditorEvent::Submit => match &self.bar {
                Some(Bar::Goto(f)) => {
                    if let Some((line, col)) = parse_goto(&plain(f, cx)) {
                        self.goto(line, col, window, cx);
                        self.close_bar(window, cx);
                    }
                }
                Some(Bar::Find {
                    replace: Some(r), ..
                }) if r == which => self.replace_one(window, cx),
                Some(Bar::Find { .. }) => self.find_step(1, window, cx),
                None => {}
            },
        }
    }

    /// Refaz a lista de ocorrências (texto ou busca mudou); arquivo grande
    /// busca no fundo após uma pausa (a tarefa nova cancela a anterior).
    pub(super) fn refresh_find(&mut self, cx: &mut Context<Self>) {
        let Some((buffer, q, case, at)) = self.find_input(cx) else {
            return;
        };
        if buffer.len() <= SYNC_FIND_BYTES {
            let found = search::find_all(&buffer, &q, case);
            return self.set_matches(found, at, cx);
        }
        let task = cx.background_spawn(async move { search::find_all(&buffer, &q, case) });
        self.find_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIND_DEBOUNCE).await;
            let found = task.await;
            let _ = this.update(cx, |t, cx| t.set_matches(found, at, cx));
        }));
    }

    /// Refaz a lista agora (antes de substituir: nada de ocorrência velha).
    fn refresh_find_now(&mut self, cx: &mut Context<Self>) {
        self.find_task = None;
        if let Some((buffer, q, case, at)) = self.find_input(cx) {
            let found = search::find_all(&buffer, &q, case);
            self.set_matches(found, at, cx);
        }
    }

    /// Texto (cópia barata da rope), busca, caixa e onde está o cursor.
    fn find_input(&self, cx: &gpui::App) -> Option<(Buffer, String, bool, usize)> {
        let ed = self.editor()?;
        let Some(Bar::Find { query, case, .. }) = &self.bar else {
            return None;
        };
        let m = ed.read(cx).model();
        let at = m.selection().range().start;
        Some((m.buffer().clone(), query.read(cx).text(), *case, at))
    }

    fn set_matches(&mut self, found: Vec<Range<usize>>, at: usize, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        let Some(Bar::Find {
            matches, current, ..
        }) = &mut self.bar
        else {
            return;
        };
        *matches = found;
        *current = search::nearest(matches, at);
        let (found, cur) = (matches.clone(), *current);
        ed.update(cx, |e, cx| e.set_found(found, cur, cx));
        cx.notify();
    }

    /// Vai à ocorrência seguinte (`dir` = 1) ou anterior (−1).
    pub(super) fn find_step(&mut self, dir: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        let Some(Bar::Find {
            matches, current, ..
        }) = &mut self.bar
        else {
            return;
        };
        if matches.is_empty() {
            return;
        }
        let n = matches.len() as isize;
        let next = current.map_or(0, |c| (c as isize + dir).rem_euclid(n)) as usize;
        *current = Some(next);
        let r = matches[next].clone();
        let found = matches.clone();
        ed.update(cx, |e, cx| {
            e.edit_model(
                |m| {
                    m.select(Selection {
                        anchor: r.start,
                        head: r.end,
                    })
                },
                window,
                cx,
            );
            e.set_found(found, Some(next), cx);
            e.center_cursor(cx);
        });
    }

    fn replacement(&self, cx: &gpui::App) -> Option<String> {
        match &self.bar {
            Some(Bar::Find {
                replace: Some(r), ..
            }) => Some(plain(r, cx)),
            _ => None,
        }
    }

    /// Substitui a ocorrência atual e vai à próxima.
    pub(super) fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(ed), Some(with)) = (self.editor().cloned(), self.replacement(cx)) else {
            return;
        };
        self.refresh_find_now(cx);
        let Some(Bar::Find {
            matches,
            current: Some(c),
            ..
        }) = &self.bar
        else {
            return;
        };
        let Some(r) = matches.get(*c).cloned() else {
            return;
        };
        ed.update(cx, |e, cx| {
            e.edit_model(|m| m.transact(vec![(r, with)], After::Carets), window, cx)
        });
        self.refresh_find(cx);
        self.find_step(0, window, cx);
    }

    /// Substitui todas (um passo só no desfazer).
    pub(super) fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(ed), Some(with)) = (self.editor().cloned(), self.replacement(cx)) else {
            return;
        };
        self.refresh_find_now(cx);
        let Some(Bar::Find { matches, .. }) = &self.bar else {
            return;
        };
        let edits: Vec<_> = matches.iter().map(|r| (r.clone(), with.clone())).collect();
        if edits.is_empty() {
            return;
        }
        ed.update(cx, |e, cx| {
            e.edit_model(|m| m.transact(edits, After::Follow), window, cx)
        });
        self.refresh_find(cx);
    }

    /// A barra na tela.
    pub(super) fn bar_view(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let row = || {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(rgba_color(BORDER))
        };
        let el = match self.bar.as_ref()? {
            Bar::Goto(f) => row()
                .child(div().w(px(220.0)).child(f.clone()))
                .child(dim("Enter vai · Esc fecha")),
            Bar::Find {
                query,
                replace,
                matches,
                current,
                case,
            } => {
                let count = match (matches.len(), current) {
                    (0, _) => "nada".to_owned(),
                    (n, Some(c)) => format!("{} de {n}", c + 1),
                    (n, None) => format!("{n}"),
                };
                let case_label = if *case { "Aa ✓" } else { "Aa" };
                let top = row()
                    .child(div().w(px(260.0)).child(query.clone()))
                    .child(dim(count))
                    .child(
                        button("find-prev", "↑")
                            .on_click(cx.listener(|t, _, w, cx| t.find_step(-1, w, cx))),
                    )
                    .child(
                        button("find-next", "↓")
                            .on_click(cx.listener(|t, _, w, cx| t.find_step(1, w, cx))),
                    )
                    .child(
                        button("find-case", case_label).on_click(cx.listener(|t, _, _, cx| {
                            if let Some(Bar::Find { case, .. }) = &mut t.bar {
                                *case = !*case;
                            }
                            t.refresh_find(cx);
                        })),
                    )
                    .child(
                        button("find-close", "✕")
                            .on_click(cx.listener(|t, _, w, cx| t.close_bar(w, cx))),
                    );
                match replace {
                    Some(r) => self.replace_row(top, r, cx),
                    None => top,
                }
            }
        };
        Some(el.into_any_element())
    }

    fn replace_row(
        &self,
        top: gpui::Div,
        r: &Entity<TextEditor>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        top.child(div().w(px(200.0)).child(r.clone()))
            .child(
                button("find-replace", "Substituir")
                    .on_click(cx.listener(|t, _, w, cx| t.replace_one(w, cx))),
            )
            .child(
                button("find-replace-all", "Todas")
                    .on_click(cx.listener(|t, _, w, cx| t.replace_all(w, cx))),
            )
    }
}

fn dim(text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .text_size(px(11.5))
        .text_color(rgba_color(TEXT_DIM))
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::parse_goto;

    #[test]
    fn ir_para_linha_aceita_linha_e_coluna() {
        assert_eq!(parse_goto("12"), Some((12, 1)));
        assert_eq!(parse_goto(" 12:5 "), Some((12, 5)));
        assert_eq!(parse_goto("x"), None);
    }
}
