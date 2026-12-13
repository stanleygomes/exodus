//! A aba de editor (GPUI): cabeçalho com o caminho, o ● de modificado,
//! linha:coluna e os botões; avisos (mudou no disco, fechar sem salvar);
//! barra de busca ou de ir para linha; e o editor de texto em modo
//! código (ou o diff do arquivo, `diff_pane`).
//!
//! Nasce quando a aba é focada; o arquivo é lido numa tarefa de fundo
//! (arquivo grande não trava a janela) e a gramática da linguagem só é
//! carregada nessa hora, também no fundo (primeiro desenho sem cor).

use std::path::PathBuf;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div, px,
};

use super::file::{self, Loaded, Stamp};
use super::lang::Lang;
use super::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor, rgba_color};

/// O que a aba avisa à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabEvent {
    /// O ● mudou.
    Modified(bool),
    /// Pode fechar (salvou ou o usuário descartou).
    Close,
}

/// O corpo da aba.
pub enum Body {
    /// Lendo o arquivo.
    Loading,
    /// O editor.
    Ready(Entity<TextEditor>),
    /// Não abre como texto (binário, grande demais, erro, remoto).
    Message(SharedString),
}

/// Aviso no topo, com botões.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Mudou no disco e há edição local.
    DiskChanged,
    /// Salvar achou o disco mudado.
    SaveConflict,
    /// Fechar com mudança não salva.
    AskClose,
    /// Um erro ou informação.
    Info(SharedString),
    /// Problema no `config.toml` aberto (atalho inválido, conflito...).
    Config(SharedString),
}

/// A aba de editor de um arquivo.
pub struct EditorTab {
    pub(super) path: PathBuf,
    pub(super) lang: Option<Lang>,
    pub(super) mono: SharedString,
    pub(super) body: Body,
    pub(super) stamp: Option<Stamp>,
    pub(super) read_only: Option<SharedString>,
    pub(super) focus: FocusHandle,
    pub(super) notice: Option<Notice>,
    pub(super) bar: Option<super::find_bar::Bar>,
    /// Linha e coluna (1 = a primeira) para ir quando o texto chegar.
    pub(super) goto: Option<(u32, u32)>,
    pub(super) modified: bool,
    pub(super) diff: Option<super::diff_pane::DiffPane>,
    /// Fechar depois de salvar (Salvar e fechar).
    pub(super) close_after_save: bool,
    /// Busca de fundo em arquivo grande (a nova cancela a anterior).
    pub(super) find_task: Option<Task<()>>,
    pub(super) _watch: Option<(notify::RecommendedWatcher, Task<()>)>,
    pub(super) _subs: Vec<Subscription>,
}

impl EventEmitter<TabEvent> for EditorTab {}

impl EditorTab {
    /// Aba para `path`; `remote` = o arquivo é de outro host.
    pub fn new(
        path: PathBuf,
        goto: Option<(u32, u32)>,
        remote: bool,
        mono: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lang = Lang::of_path(&path);
        let mut tab = Self {
            path,
            lang,
            mono,
            body: Body::Loading,
            stamp: None,
            read_only: None,
            focus: cx.focus_handle(),
            notice: None,
            bar: None,
            goto,
            modified: false,
            diff: None,
            close_after_save: false,
            find_task: None,
            _watch: None,
            _subs: Vec::new(),
        };
        if remote {
            tab.body = Body::Message(
                "Edição remota: em breve. Use \"Abrir no $EDITOR\" pelo menu do terminal.".into(),
            );
        } else {
            tab.load(window, cx);
        }
        tab
    }

    /// Mostra (ou tira) o aviso do `config.toml`; não cobre um aviso que
    /// pede decisão (mudou no disco, fechar sem salvar).
    pub fn set_config_notice(&mut self, text: Option<SharedString>, cx: &mut Context<Self>) {
        let replaceable = matches!(
            self.notice,
            None | Some(Notice::Info(_) | Notice::Config(_))
        );
        match text {
            Some(t) if replaceable => self.notice = Some(Notice::Config(t)),
            None if matches!(self.notice, Some(Notice::Config(_))) => self.notice = None,
            _ => return,
        }
        cx.notify();
    }

    /// O caminho do arquivo.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Há mudança não salva?
    #[must_use]
    pub const fn is_modified(&self) -> bool {
        self.modified
    }

    /// Linha do cursor (0 = a primeira), se o texto já foi lido.
    #[must_use]
    pub fn cursor_line(&self, cx: &App) -> Option<u32> {
        let Body::Ready(ed) = &self.body else {
            return None;
        };
        let m = ed.read(cx).model();
        u32::try_from(m.buffer().line_of(m.selection().head)).ok()
    }

    /// O editor de texto, se pronto.
    #[must_use]
    pub fn editor(&self) -> Option<&Entity<TextEditor>> {
        match &self.body {
            Body::Ready(ed) => Some(ed),
            _ => None,
        }
    }

    /// Lê o arquivo numa tarefa de fundo e monta o editor.
    pub(super) fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let task = cx.background_spawn(async move { file::load(&path) });
        cx.spawn_in(window, async move |this, cx| {
            let loaded = task.await;
            let _ = this.update_in(cx, |t, window, cx| t.loaded(loaded, window, cx));
        })
        .detach();
    }

    fn loaded(
        &mut self,
        loaded: Result<Loaded, file::FileError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match loaded {
            Ok(Loaded::Text {
                text,
                stamp,
                read_only,
            }) => {
                self.stamp = Some(stamp);
                self.read_only = read_only.map(Into::into);
                self.lang = self
                    .lang
                    .or_else(|| Lang::of_shebang(text.lines().next().unwrap_or("")));
                self.build_editor(&text, window, cx);
                self.start_watch(window, cx);
                self.refresh_marks(cx);
            }
            Ok(Loaded::Binary) => {
                self.body = Body::Message("Arquivo binário: não abre como texto.".into());
            }
            Ok(Loaded::TooLarge(n)) => {
                let mb = n / (1024 * 1024);
                self.body = Body::Message(format!("Arquivo grande demais ({mb} MB).").into());
            }
            Err(e) => self.body = Body::Message(format!("Não abriu: {e}").into()),
        }
        cx.notify();
    }

    /// Realce numa tarefa de fundo: carregar a gramática (compilar a
    /// consulta) e o primeiro parse saem da thread da janela; até lá o
    /// texto aparece sem cor.
    pub(super) fn load_syntax(&self, ed: &Entity<TextEditor>, cx: &mut Context<Self>) {
        let m = ed.read(cx).model();
        let big = m.buffer().len() > super::syntax::highlighter::MAX_HIGHLIGHT_BYTES;
        let Some(lang) = self.lang.filter(|_| !big) else {
            return;
        };
        let (buffer, version) = (m.buffer().clone(), m.version());
        let theme = style::syntax_theme(cx);
        let task =
            cx.background_spawn(async move { super::syntax::prepared(lang, theme, &buffer) });
        let ed = ed.downgrade();
        cx.spawn(async move |_, cx| {
            let Some(mut ts) = task.await else { return };
            let _ = ed.update(cx, |e, cx| {
                if e.model().version() != version {
                    ts.invalidate(); // editou enquanto parseava: parse inteiro
                }
                e.set_highlighter(Box::new(ts), cx);
            });
        })
        .detach();
    }

    fn build_editor(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let theme = style::active_theme(cx);
        let st = style::code_style(&self.mono, &theme, self.lang);
        let ro = self.read_only.is_some();
        let ed = cx.new(|cx| {
            let mut e = TextEditor::new(text, st, Box::new(Plain), cx);
            e.set_read_only(ro);
            e
        });
        self.load_syntax(&ed, cx);
        let sub = cx.subscribe_in(&ed, window, |t, _, e: &EditorEvent, window, cx| match e {
            EditorEvent::Changed => {
                t.sync_modified(cx);
                t.refresh_find(cx);
            }
            EditorEvent::Escape => t.close_bar(window, cx),
            EditorEvent::Submit => {}
        });
        self._subs.push(sub);
        self._subs.push(cx.observe(&ed, |_, _, cx| cx.notify()));
        if let Some((line, col)) = self.goto.take() {
            ed.update(cx, |e, cx| {
                e.edit_model(
                    |m| {
                        m.goto_line(
                            line.saturating_sub(1) as usize,
                            col.saturating_sub(1) as usize,
                        )
                    },
                    window,
                    cx,
                );
                e.center_cursor(cx);
            });
        }
        if self.focus.is_focused(window) {
            let h = gpui::Focusable::focus_handle(ed.read(cx), cx);
            window.focus(&h, cx);
        }
        self.body = Body::Ready(ed);
    }

    /// Vai para a linha (1 = a primeira) agora ou quando o texto chegar.
    pub fn goto(&mut self, line: u32, col: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Body::Ready(ed) = &self.body else {
            self.goto = Some((line, col));
            return;
        };
        ed.update(cx, |e, cx| {
            e.edit_model(
                |m| {
                    m.goto_line(
                        line.saturating_sub(1) as usize,
                        col.saturating_sub(1) as usize,
                    )
                },
                window,
                cx,
            );
            e.center_cursor(cx);
        });
    }

    /// Recalcula o ● e avisa a casca se mudou.
    pub(super) fn sync_modified(&mut self, cx: &mut Context<Self>) {
        let now = self
            .editor()
            .is_some_and(|e| e.read(cx).model().is_modified());
        if now != self.modified {
            self.modified = now;
            cx.emit(TabEvent::Modified(now));
        }
        cx.notify();
    }

    /// A casca quer fechar: sem mudança, fecha; com, pergunta.
    pub fn request_close(&mut self, cx: &mut Context<Self>) {
        if self.modified {
            self.notice = Some(Notice::AskClose);
            cx.notify();
        } else {
            cx.emit(TabEvent::Close);
        }
    }

    fn status_text(&self, cx: &App) -> String {
        let mut parts = Vec::new();
        if let Some(ed) = self.editor() {
            let m = ed.read(cx).model();
            let (line, _) = m.buffer().point(m.selection().head);
            let col = m
                .buffer()
                .slice(m.buffer().line_start(line)..m.selection().head)
                .chars()
                .count();
            parts.push(format!("Ln {}, Col {}", line + 1, col + 1));
            let n = m.selections().len();
            if n > 1 {
                parts.push(format!("{n} cursores"));
            }
        }
        parts.push(self.lang.map_or("texto", Lang::name).to_owned());
        if let Some(ro) = &self.read_only {
            parts.push(ro.to_string());
        }
        parts.join(" · ")
    }
}

impl Focusable for EditorTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (&self.diff, &self.body) {
            (None, Body::Ready(ed)) => ed.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Render for EditorTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = style::active_theme(cx);
        self.follow_theme(&theme, cx);
        let bg = rgba_color((crate::settings::themes::to_u32(theme.background) << 8) | 0xff);
        let body = match (&self.diff, &self.body) {
            (Some(_), _) => self.diff_body(window, cx),
            (None, Body::Ready(ed)) => div()
                .flex_1()
                .min_h_0()
                .child(ed.clone())
                .into_any_element(),
            (None, Body::Loading) => message("Abrindo…").into_any_element(),
            (None, Body::Message(m)) => message(m.clone()).into_any_element(),
        };
        let status = self.status_text(cx);
        div()
            .id("editor-tab")
            .key_context("EditorTab")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(self.header(status, cx))
            .children(self.notice_bar(cx))
            .children(self.bar_view(cx))
            .child(body)
    }
}

fn message(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .text_size(px(13.0))
        .text_color(crate::app::theme::color(crate::app::theme::TEXT_DIM))
        .child(text.into())
}
