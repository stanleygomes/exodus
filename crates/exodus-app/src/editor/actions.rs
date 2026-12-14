//! O que a aba de editor faz: teclas do mapa (`editor.*`), salvar com a
//! checagem de mudança de fora, vigiar o arquivo (recarrega se não há
//! edição local; senão avisa), marcas do git, cabeçalho e avisos.

use crate::press::Press as _;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, IntoElement, KeyDownEvent, ParentElement, SharedString,
    Styled, Window, div, px,
};

use super::file::{self, FileError, Loaded};
use super::keys::{EditorKey, resolve};
use super::tab::{Body, EditorTab, Notice, TabEvent};
use crate::app::keys::to_key;
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT, TEXT_DIM};
use crate::git_panel::diff_model::DiffSource;
use crate::notes::style::button;
use crate::settings::live::active_keymap;
use exodus_core::keymap::EditorAction;

/// Espera depois de um evento do disco (salvar gera vários).
const DISK_DEBOUNCE: Duration = Duration::from_millis(150);
/// Espera máxima com o disco mudando sem parar (log).
const DISK_MAX_WAIT: Duration = Duration::from_secs(1);

/// O que a conferência do disco achou (ver `disk_checked`).
type DiskCheck = Result<Option<Option<Result<Loaded, FileError>>>, FileError>;

impl EditorTab {
    /// Teclas do mapa redefinível, antes do editor de texto.
    pub(super) fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = to_key(&e.keystroke) else {
            return;
        };
        if e.keystroke.key == "escape" && (self.notice.is_some() || self.diff.is_some()) {
            self.close_after_save = false;
            self.notice = None;
            cx.notify();
            return;
        }
        let Some(action) = resolve(&active_keymap(cx), key) else {
            return;
        };
        let in_bar = self.bar.is_some()
            && !self.editor().is_some_and(|ed| {
                gpui::Focusable::focus_handle(ed.read(cx), cx).is_focused(window)
            });
        match action {
            EditorKey::Tab(a) => self.tab_action(a, window, cx),
            EditorKey::Command(_) if in_bar || self.diff.is_some() => return,
            EditorKey::Command(cmd) => {
                if let Some(ed) = self.editor() {
                    ed.update(cx, |ed, cx| ed.run(cmd, window, cx));
                }
            }
        }
        cx.stop_propagation();
    }

    fn tab_action(&mut self, a: EditorAction, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            EditorAction::Save => self.save(false, window, cx),
            EditorAction::Find => self.open_find(false, window, cx),
            EditorAction::Replace => self.open_find(true, window, cx),
            EditorAction::GotoLine => self.open_goto(window, cx),
            _ => {}
        }
    }

    /// Ctrl+S. Sem `force`, recusa se o disco mudou (pergunta).
    pub(super) fn save(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        self.write(force, cx);
    }

    /// Grava sem forçar (Salvar tudo ao fechar a janela). `false` se não
    /// gravou: o aviso (conflito, erro) fica na aba.
    pub fn save_now(&mut self, cx: &mut Context<Self>) -> bool {
        self.close_after_save = false;
        self.write(false, cx) || !self.modified
    }

    pub(super) fn write(&mut self, force: bool, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.editor().cloned() else {
            return false;
        };
        if self.read_only.is_some() {
            return false;
        }
        let text = ed.read(cx).text();
        let ok = match file::save(&self.path, &text, self.stamp.as_ref(), force) {
            Ok(stamp) => {
                self.stamp = Some(stamp);
                self.notice = None;
                ed.update(cx, |e, cx| e.mark_saved(cx));
                self.sync_modified(cx);
                self.refresh_marks(cx);
                if self.close_after_save {
                    cx.emit(TabEvent::Close);
                }
                true
            }
            Err(FileError::Changed) => {
                self.notice = Some(Notice::SaveConflict);
                false
            }
            Err(e) => {
                self.notice = Some(Notice::Info(t!("editor.save_failed", error = e).into()));
                false
            }
        };
        cx.notify();
        ok
    }

    /// Relê do disco (descarta o que não foi salvo; dá para desfazer).
    /// A leitura roda numa tarefa de fundo.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let task = cx.background_spawn(async move { file::load(&path) });
        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            let _ = this.update(cx, |t, cx| t.apply_reload(loaded, true, cx));
        })
        .detach();
    }

    /// O texto relido chegou. `user` = pedido pelo botão (dá para
    /// desfazer); senão é a recarga automática, que troca sem histórico
    /// e desiste se houve edição local enquanto lia.
    fn apply_reload(
        &mut self,
        loaded: Result<Loaded, FileError>,
        user: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        match loaded {
            Ok(Loaded::Text { .. }) if !user && self.modified => {
                self.notice = Some(Notice::DiskChanged);
            }
            Ok(Loaded::Text { text, stamp, .. }) => {
                self.stamp = Some(stamp);
                ed.update(cx, |e, cx| {
                    if user {
                        e.set_text(&text, cx);
                        e.mark_saved(cx);
                    } else {
                        e.replace_clean(&text, cx);
                    }
                });
                self.notice = None;
                self.sync_modified(cx);
                self.refresh_marks(cx);
                self.refresh_find(cx);
            }
            Ok(_) => {
                self.notice = Some(Notice::Info(t!("editor.became_binary").into()));
            }
            Err(e) => self.notice = Some(Notice::Info(format!("{e}").into())),
        }
        cx.notify();
    }

    /// Vigia a pasta do arquivo (o `rename` de quem salva troca o inode).
    pub(super) fn start_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = self.path.parent() else {
            return;
        };
        let (watcher, rx) = match crate::notes::watch::watch(dir) {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!(error = %e, "editor: sem vigia do arquivo");
                return;
            }
        };
        let path = self.path.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(paths) = rx.recv().await {
                if !file::touches(&paths, &path) {
                    continue;
                }
                // Espera o disco sossegar (no máximo `DISK_MAX_WAIT`): log
                // que muda direto relê no máximo uma vez nesse tempo.
                let started = std::time::Instant::now();
                loop {
                    cx.background_executor().timer(DISK_DEBOUNCE).await;
                    let mut more = false;
                    while let Ok(paths) = rx.try_recv() {
                        more |= file::touches(&paths, &path);
                    }
                    if !more || started.elapsed() >= DISK_MAX_WAIT {
                        break;
                    }
                }
                if this.update_in(cx, |t, _, cx| t.on_disk(cx)).is_err() {
                    break;
                }
            }
        });
        self._watch = Some((watcher, task));
    }

    /// Algo mudou na pasta: confere (e relê, sem edição local) numa
    /// tarefa de fundo; o arquivo mudado recarrega ou avisa.
    fn on_disk(&mut self, cx: &mut Context<Self>) {
        let Some(stamp) = self.stamp else { return };
        let (path, read) = (self.path.clone(), !self.modified);
        let task = cx.background_spawn(async move {
            match file::unchanged(&path, &stamp) {
                Ok(true) => Ok(None),
                Ok(false) => Ok(Some(read.then(|| file::load(&path)))),
                Err(e) => Err(e),
            }
        });
        cx.spawn(async move |this, cx| {
            let checked = task.await;
            let _ = this.update(cx, |t, cx| t.disk_checked(checked, cx));
        })
        .detach();
    }

    /// Resultado da conferência: `None` = igual; `Some(None)` = mudou (não
    /// lido, há edição local); `Some(Some(_))` = mudou e já foi lido.
    fn disk_checked(&mut self, checked: DiskCheck, cx: &mut Context<Self>) {
        match checked {
            Ok(None) => {}
            Ok(Some(Some(loaded))) => self.apply_reload(loaded, false, cx),
            Ok(Some(None)) if self.modified => self.notice = Some(Notice::DiskChanged),
            Ok(Some(None)) => self.on_disk(cx),
            Err(FileError::Missing) => {
                self.notice = Some(Notice::Info(t!("editor.deleted").into()));
            }
            Err(_) => {}
        }
        if self.diff.is_some() {
            self.refresh_marks(cx);
        }
        cx.notify();
    }

    /// Marcas do git na margem (numa tarefa de fundo).
    pub(super) fn refresh_marks(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        let path = self.path.clone();
        let task = cx.background_spawn(async move {
            super::changes::load(&path, DiffSource::Unstaged)
                .and_then(|c| c.diff)
                .map(|d| super::changes::marks(&d))
                .unwrap_or_default()
        });
        cx.spawn(async move |_, cx| {
            let marks = task.await;
            ed.update(cx, |e, cx| e.set_marks(marks, cx));
        })
        .detach();
    }

    /// Cabeçalho: caminho, ●, botões e a linha de status.
    pub(super) fn header(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        let dot = if self.modified { "● " } else { "" };
        let ready = matches!(self.body, Body::Ready(_));
        let wrap = self.editor().is_some_and(|e| e.read(cx).wraps());
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(3.0))
            .border_b_1()
            .border_color(ui_color(BORDER))
            .text_size(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(ui_color(TEXT))
                    .child(SharedString::from(format!(
                        "{dot}{}",
                        crate::path_text::shorten_local(&self.path.to_string_lossy(), 2)
                    ))),
            )
            .child(div().text_color(ui_color(TEXT_DIM)).child(status));
        if ready {
            row = row
                .child(
                    button(
                        "ed-wrap",
                        if wrap {
                            t!("editor.wrap_on")
                        } else {
                            t!("editor.wrap")
                        },
                    )
                    .on_press(cx.listener(|t, _, _, cx| {
                        if let Some(ed) = t.editor() {
                            ed.update(cx, |e, cx| e.set_wrap(!e.wraps(), cx));
                        }
                    })),
                )
                .child(
                    button("ed-diff", t!("editor.view_changes"))
                        .on_press(cx.listener(|t, _, w, cx| t.toggle_diff(w, cx))),
                )
                .child(
                    button("ed-save", t!("editor.save"))
                        .on_press(cx.listener(|t, _, w, cx| t.save(false, w, cx))),
                );
        }
        row.into_any_element()
    }

    fn press(&mut self, b: Press, window: &mut Window, cx: &mut Context<Self>) {
        match b {
            Press::Reload => {
                self.close_after_save = false;
                self.reload(cx);
            }
            Press::Overwrite => self.save(true, window, cx),
            Press::SaveClose => {
                self.close_after_save = true;
                self.save(false, window, cx);
            }
            Press::Discard => cx.emit(TabEvent::Close),
            Press::Dismiss => {
                // Cancelar o conflito desarma o t!("editor.save_close").
                self.close_after_save = false;
                self.notice = None;
                cx.notify();
            }
        }
    }

    /// O aviso aberto, com os botões dele.
    pub(super) fn notice_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notice = self.notice.as_ref()?;
        let (text, buttons): (SharedString, Vec<(&str, Press)>) = match notice {
            Notice::DiskChanged => (
                t!("editor.disk_changed").into(),
                vec![
                    (t!("editor.reload_lose"), Press::Reload),
                    (t!("editor.keep_mine"), Press::Dismiss),
                ],
            ),
            Notice::SaveConflict => (
                t!("editor.save_conflict").into(),
                vec![
                    (t!("editor.overwrite"), Press::Overwrite),
                    (t!("editor.reload"), Press::Reload),
                    (t!("dialog.cancel"), Press::Dismiss),
                ],
            ),
            Notice::AskClose => (
                t!("editor.ask_close").into(),
                vec![
                    (t!("editor.save_close"), Press::SaveClose),
                    (t!("dialog.discard"), Press::Discard),
                    (t!("dialog.cancel"), Press::Dismiss),
                ],
            ),
            Notice::Info(t) | Notice::Config(t) => {
                (t.clone(), vec![(t!("dialog.ok"), Press::Dismiss)])
            }
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(4.0))
            .bg(ui_color(0xf59e_0b26))
            .text_size(px(12.0))
            .text_color(ui_color(TEXT))
            .child(text)
            .child(div().flex_1())
            .children(buttons.iter().enumerate().map(|(i, &(label, b))| {
                button(("notice", i), label)
                    .on_press(cx.listener(move |t, _, w, cx| t.press(b, w, cx)))
            }));
        Some(bar.into_any_element())
    }
}

/// Botões dos avisos.
#[derive(Debug, Clone, Copy)]
enum Press {
    Reload,
    Overwrite,
    SaveClose,
    Discard,
    Dismiss,
}
