//! Caminhos de arquivo e links na tela do terminal (M12; links: dono,
//! 2026-12-14, como no Orca): link sob o mouse ganha sublinhado (caminho
//! só com Ctrl, como no terminal do GNOME); Ctrl+clique abre (caminho no editor do Exodus, link
//! no navegador); clique direito abre o menu. Caminho: editor do Exodus,
//! `$EDITOR` numa aba nova, pasta, copiar. Link: navegador, copiar. Quem
//! resolve o caminho contra a pasta da aba e age é a casca
//! ([`PathEvent`]); o link a vista resolve sozinha.

use gpui::{
    AnyElement, ClipboardItem, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, SharedString, Styled, anchored, deferred, div,
    px,
};

use super::TerminalView;
use super::hit::{Hit, Spans};
use crate::app::theme::{self, FLOAT_BORDER, FLOAT_TINT, HOVER, TEXT};
use crate::editor::path_link::PathHit;

/// O que fazer com o caminho clicado (ou com o texto selecionado).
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
    /// Comparar com o arquivo aberto no cartão ao lado dos terminais.
    Compare(PathHit),
    /// Abrir a seleção formatada no cartão (JSON ou XML, já validada).
    Format(exodus_core::format::Lang, String),
    /// Abrir o JWT selecionado, decodificado, no cartão (já validado).
    DecodeJwt(String),
}

/// Sobre o que é o menu: um caminho ou link, ou o texto selecionado.
#[derive(Debug, Clone)]
enum MenuFor {
    Hit(Hit),
    Selection(String),
}

/// Há um arquivo aberto no cartão ao lado dos terminais (a casca liga e
/// desliga): o menu do caminho ganha "Comparar com o arquivo aberto".
#[derive(Debug, Default, Clone, Copy)]
pub struct OpenFileCard(pub bool);

impl gpui::Global for OpenFileCard {}

/// Uma linha do menu: `(id, rótulo, ação)`.
pub(super) type Entry = (&'static str, SharedString, Act);

/// O que uma linha do menu faz: avisa a casca, abre o link ou copia.
#[derive(Clone)]
pub(super) enum Act {
    Emit(PathEvent),
    Browse(String),
    Copy(String),
}

impl EventEmitter<PathEvent> for TerminalView {}

/// Estado do sublinhado e do menu.
#[derive(Debug, Default)]
pub(super) struct PathHover {
    /// Trechos sublinhados (um link pode ocupar várias linhas).
    pub underline: Spans,
    /// Ctrl em cima de algo clicável: cursor de mãozinha.
    pointer: bool,
    /// Link marcado pelo programa (OSC 8) sob o mouse: o endereço de
    /// verdade, que o texto na tela não mostra.
    tip: Option<(Point<Pixels>, SharedString)>,
    menu: Option<(Point<Pixels>, MenuFor)>,
}

impl TerminalView {
    fn path_at(&self, p: Point<Pixels>) -> Option<(Spans, Hit)> {
        self.hit_at(self.cell_at(p)?)
    }

    /// Mouse andou (ou Ctrl mudou): liga/desliga o sublinhado. Link
    /// sublinha sempre (como no terminal do GNOME); caminho só com Ctrl.
    pub(super) fn hover_path(&mut self, p: Point<Pixels>, ctrl: bool, cx: &mut Context<Self>) {
        let now = match self.path_at(p) {
            Some((spans, Hit::Url(_))) => spans,
            Some((spans, Hit::Path(_))) if ctrl => spans,
            _ => Spans::new(),
        };
        let pointer = ctrl && !now.is_empty();
        let marked = self.cell_at(p).and_then(|at| self.marked_link_at(at));
        let tip = marked.map(|url| (p, SharedString::from(url)));
        if now != self.paths.underline || pointer != self.paths.pointer || tip != self.paths.tip {
            self.paths.underline = now;
            self.paths.pointer = pointer;
            self.paths.tip = tip;
            cx.notify();
        }
    }

    /// O mouse saiu do terminal: nada sublinhado nem endereço à mostra.
    pub(super) fn leave_links(&mut self, cx: &mut Context<Self>) {
        if !self.paths.underline.is_empty() || self.paths.tip.is_some() {
            self.paths.underline.clear();
            self.paths.pointer = false;
            self.paths.tip = None;
            cx.notify();
        }
    }

    /// O endereço do link marcado sob o mouse, ao lado dele: o programa
    /// escolhe o texto, então quem clica vê para onde vai.
    fn link_tip(&self) -> Option<AnyElement> {
        let (at, url) = self.paths.tip.clone()?;
        let at = gpui::point(at.x + px(12.0), at.y + px(18.0));
        let tip = div()
            .max_w(px(520.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(theme::with_alpha(FLOAT_TINT, 0.97))
            .border_1()
            .border_color(theme::color(FLOAT_BORDER))
            .text_size(px(12.0))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .truncate()
            .child(url);
        Some(deferred(anchored().position(at).child(tip)).into_any_element())
    }

    /// Cursor do mouse: mãozinha com Ctrl sobre link ou caminho (o
    /// Ctrl+clique abre), senão o de texto.
    pub(super) const fn mouse_cursor(&self) -> gpui::CursorStyle {
        if self.paths.pointer {
            gpui::CursorStyle::PointingHand
        } else {
            gpui::CursorStyle::IBeam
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
        self.paths.menu = Some((e.position, MenuFor::Hit(hit)));
        cx.notify();
        true
    }

    /// Clique direito com texto selecionado que alguma ferramenta entende
    /// (JSON): abre o menu da seleção. `true` = tratou.
    pub(super) fn selection_menu_at(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.term.selection_text().ok().flatten() else {
            return false;
        };
        if super::selection_menu::entries(&text).len() < 2 {
            return false;
        }
        self.paths.menu = Some((e.position, MenuFor::Selection(text)));
        cx.notify();
        true
    }

    /// O menu do caminho ou do link, se aberto.
    pub(super) fn path_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some((at, hit)) = self.paths.menu.clone() else {
            return self.link_tip();
        };
        let item = |id: &'static str, label: SharedString, act: Act| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .hover(|s| s.bg(theme::color(HOVER)))
                .cursor_pointer()
                .truncate()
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
        let card = cx.try_global::<OpenFileCard>().is_some_and(|g| g.0);
        let (title, entries) = entries(hit, card);
        let items: Vec<_> = entries
            .into_iter()
            .map(|(id, label, act)| item(id, label, act))
            .collect();
        let panel = div()
            .id("path-menu")
            .w(px(320.0))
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
fn entries(menu: MenuFor, card: bool) -> (SharedString, Vec<Entry>) {
    let hit = match menu {
        MenuFor::Hit(hit) => hit,
        MenuFor::Selection(text) => {
            return (
                t!("terminal.selection.title").into(),
                super::selection_menu::entries(&text),
            );
        }
    };
    match hit {
        Hit::Path(h) => (h.path.clone().into(), path_entries(h, card)),
        Hit::Url(h) => {
            let mut lines = vec![(
                "link-open",
                t!("terminal.link.open_browser").into(),
                Act::Browse(h.url.clone()),
            )];
            // Escapes e parâmetros do link, como na seleção.
            lines.extend(super::selection_menu::url_entries(&h.url));
            let copy = t!("terminal.link.copy").into();
            lines.push(("link-copy", copy, Act::Copy(h.url.clone())));
            (h.url.into(), lines)
        }
    }
}

/// As linhas do menu de um caminho; `card`: há arquivo aberto no cartão
/// para comparar.
fn path_entries(h: PathHit, card: bool) -> Vec<Entry> {
    let compare = card.then(|| {
        (
            "path-compare",
            t!("terminal.path.compare").into(),
            Act::Emit(PathEvent::Compare(h.clone())),
        )
    });
    let mut out = vec![
        (
            "path-open",
            t!("terminal.path.open_editor").into(),
            Act::Emit(PathEvent::Open(h.clone())),
        ),
        (
            "path-ext",
            t!("terminal.path.open_external").into(),
            Act::Emit(PathEvent::External(h.clone())),
        ),
        (
            "path-dir",
            t!("terminal.path.open_folder").into(),
            Act::Emit(PathEvent::Folder(h.clone())),
        ),
        (
            "path-copy",
            t!("terminal.path.copy").into(),
            Act::Emit(PathEvent::Copy(h)),
        ),
    ];
    // Logo abaixo de "abrir no editor".
    if let Some(c) = compare {
        out.insert(1, c);
    }
    out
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
