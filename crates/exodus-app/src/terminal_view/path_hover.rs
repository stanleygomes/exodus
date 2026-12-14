//! Caminhos de arquivo e links na tela do terminal (M12; links: dono,
//! 2026-12-14, como no Orca): com Ctrl segurado, o que está sob o mouse
//! ganha sublinhado; Ctrl+clique abre (caminho no editor do Exodus, link
//! no navegador); clique direito abre o menu. Caminho: editor do Exodus,
//! `$EDITOR` numa aba nova, pasta, copiar. Link: navegador, copiar. Quem
//! resolve o caminho contra a pasta da aba e age é a casca
//! ([`PathEvent`]); o link a vista resolve sozinha.

use std::ops::Range;

use gpui::{
    AnyElement, ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, SharedString, Styled, anchored, deferred, div,
    px,
};

use super::TerminalView;
use crate::app::theme::{self, FLOAT_BORDER, FLOAT_TINT, HOVER, TEXT};
use crate::editor::path_link::{self, PathHit};
use crate::editor::url_link::{self, UrlHit};

/// O que fazer com o caminho clicado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathEvent {
    /// Abrir no editor do Exodus.
    Open(PathHit),
    /// Abrir no `$EDITOR` numa aba nova do terminal, na pasta certa.
    External(PathHit),
    /// Abrir a pasta que contém o arquivo.
    Folder(PathHit),
    /// Copiar o caminho completo.
    Copy(PathHit),
}

/// O que está sob o mouse: caminho ou link.
#[derive(Debug, Clone)]
enum Hit {
    Path(PathHit),
    Url(UrlHit),
}

impl Hit {
    fn cols(&self) -> Range<usize> {
        match self {
            Self::Path(h) => h.cols.clone(),
            Self::Url(h) => h.cols.clone(),
        }
    }
}

/// Uma linha do menu: avisa a casca, abre o link ou copia.
#[derive(Clone)]
enum Act {
    Emit(PathEvent),
    Browse(String),
    Copy(String),
}

impl EventEmitter<PathEvent> for TerminalView {}

/// Estado do sublinhado e do menu.
#[derive(Debug, Default)]
pub(super) struct PathHover {
    /// Linha da tela e colunas sublinhadas.
    pub underline: Option<(u16, Range<usize>)>,
    menu: Option<(Point<Pixels>, Hit)>,
}

impl TerminalView {
    fn path_at(&self, p: Point<Pixels>) -> Option<(u16, Hit)> {
        let at = self.cell_at(p)?;
        let row = self.row_chars(at.row);
        let col = usize::from(at.col);
        let hit = url_link::find_at(&row, col)
            .map(Hit::Url)
            .or_else(|| path_link::find_at(&row, col).map(Hit::Path));
        hit.map(|h| (at.row, h))
    }

    /// Mouse andou (ou Ctrl mudou): liga/desliga o sublinhado.
    pub(super) fn hover_path(&mut self, p: Point<Pixels>, ctrl: bool, cx: &mut Context<Self>) {
        let now = if ctrl {
            self.path_at(p).map(|(row, h)| (row, h.cols()))
        } else {
            None
        };
        if now != self.paths.underline {
            self.paths.underline = now;
            cx.notify();
        }
    }

    /// Ctrl solto: some o sublinhado.
    pub(super) fn ctrl_released(&mut self, cx: &mut Context<Self>) {
        if self.paths.underline.take().is_some() {
            cx.notify();
        }
    }

    /// Ctrl+clique num caminho: abre no editor. `true` = tratou.
    pub(super) fn ctrl_click(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if !e.modifiers.control || e.modifiers.shift {
            return false;
        }
        match self.path_at(e.position) {
            Some((_, Hit::Path(hit))) => cx.emit(PathEvent::Open(hit)),
            Some((_, Hit::Url(hit))) => cx.open_url(&hit.url),
            None => return false,
        }
        true
    }

    /// Clique direito num caminho: abre o menu. `true` = tratou.
    pub(super) fn path_menu_at(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some((_, hit)) = self.path_at(e.position) else {
            return false;
        };
        self.paths.menu = Some((e.position, hit));
        cx.notify();
        true
    }

    /// O menu do caminho ou do link, se aberto.
    pub(super) fn path_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, hit) = self.paths.menu.clone()?;
        let item = |id: &'static str, label: &'static str, act: Act| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .hover(|s| s.bg(theme::color(HOVER)))
                .cursor_pointer()
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.paths.menu = None;
                        match act.clone() {
                            Act::Emit(ev) => cx.emit(ev),
                            Act::Browse(url) => cx.open_url(&url),
                            Act::Copy(text) => {
                                cx.write_to_clipboard(ClipboardItem::new_string(text))
                            }
                        }
                        cx.notify();
                    }),
                )
        };
        let (title, entries) = entries(hit);
        let items: Vec<_> = entries
            .into_iter()
            .map(|(id, label, act)| item(id, label, act))
            .collect();
        let panel = div()
            .id("path-menu")
            .w(px(260.0))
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
                    .child(title),
            )
            .children(items)
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.paths.menu = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(at).child(panel)).into_any_element())
    }
}

/// O título do menu e as linhas: `(id, rótulo, ação)`.
fn entries(hit: Hit) -> (SharedString, Vec<(&'static str, &'static str, Act)>) {
    match hit {
        Hit::Path(h) => (
            h.path.clone().into(),
            vec![
                (
                    "path-open",
                    t!("terminal.path.open_editor"),
                    Act::Emit(PathEvent::Open(h.clone())),
                ),
                (
                    "path-ext",
                    t!("terminal.path.open_external"),
                    Act::Emit(PathEvent::External(h.clone())),
                ),
                (
                    "path-dir",
                    t!("terminal.path.open_folder"),
                    Act::Emit(PathEvent::Folder(h.clone())),
                ),
                (
                    "path-copy",
                    t!("terminal.path.copy"),
                    Act::Emit(PathEvent::Copy(h)),
                ),
            ],
        ),
        Hit::Url(h) => (
            h.url.clone().into(),
            vec![
                (
                    "link-open",
                    t!("terminal.link.open_browser"),
                    Act::Browse(h.url.clone()),
                ),
                ("link-copy", t!("terminal.link.copy"), Act::Copy(h.url)),
            ],
        ),
    }
}

/// O `sh` que abre o `$EDITOR`: `$1` = arquivo, `$2` = linha (ou vazio).
/// `--` antes do arquivo no vi, vim, nvim e nano. Sem `'` nem `\`, que
/// fish e nushell tratam diferente dentro de aspas simples.
// no-i18n: script de shell.
const EDITOR_SCRIPT: &str = "e=${EDITOR:-vi}; case ${e%% *} in \
    *vi|*vim|*nvim|*nano) d=--;; *) d=;; esac; \
    exec $e ${2:+\"+$2\"} $d \"$1\"";

/// `$EDITOR` abrindo o arquivo na linha: o texto digitado na aba nova.
/// Portátil entre sh, bash, zsh, fish e nushell: só `sh -c '…'` com
/// argumentos posicionais entre aspas simples. `None` se o caminho não
/// for absoluto (viraria opção, como `-c:!cmd` ou `+cmd`) ou tiver `'`,
/// `\` ou caractere de controle (não dá para citar igual em todo shell).
#[must_use]
pub fn editor_command(path: &str, line: Option<u32>) -> Option<String> {
    let unsafe_char = |c: char| c == '\'' || c == '\\' || c.is_control();
    if !path.starts_with('/') || path.chars().any(unsafe_char) {
        return None;
    }
    let line = line.map_or_else(|| "''".to_owned(), |l| l.to_string());
    Some(format!("sh -c '{EDITOR_SCRIPT}' sh '{path}' {line}\n"))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::editor_command;

    /// Roda o comando num `sh` com `EDITOR` = um script que grava os
    /// argumentos que recebeu, um por linha.
    fn run(cmd: &str, editor: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("args");
        let fake = dir.path().join(editor);
        let body = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", out.display());
        std::fs::write(&fake, body).unwrap();
        Command::new("chmod").arg("+x").arg(&fake).status().unwrap();
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd.trim_end())
            .env("EDITOR", &fake)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::read_to_string(out).unwrap()
    }

    #[test]
    fn comando_do_editor_passa_o_arquivo_depois_de_dois_tracos() {
        let cmd = editor_command("/p/a b $x.rs", Some(3)).unwrap();
        assert_eq!(run(&cmd, "nvim"), "+3\n--\n/p/a b $x.rs\n");
        let cmd = editor_command("/p/a.rs", None).unwrap();
        assert_eq!(run(&cmd, "nvim"), "--\n/p/a.rs\n");
        assert_eq!(run(&cmd, "code"), "/p/a.rs\n");
    }

    #[test]
    fn comando_do_editor_recusa_caminho_que_vira_opcao() {
        for bad in [
            "-c:!touch PWN",
            "+!touch PWN",
            "a.rs",
            "/p/it's.rs",
            "/p/a\\b",
        ] {
            assert_eq!(editor_command(bad, Some(1)), None, "{bad}");
        }
    }
}
