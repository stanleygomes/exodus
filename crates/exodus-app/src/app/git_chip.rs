//! O chip de git no cabeçalho de cada painel (dono, 2026-12-14): `⎇
//! branch` nos painéis que estão num repositório, nada nos outros. O do
//! painel que o Git está mostrando fica azul; clicar abre o Git dele.
//!
//! Lê só o disco (`stat` subindo até o `.git` e o `HEAD`), guardado por
//! pasta por [`TTL`]: o cabeçalho redesenha muito e a branch muda pouco.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use exodus_proto::BlockId;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::theme::{self, ACCENT, GROUP_BG, HOVER, TEXT_DIM};
use super::{Root, TabKey};
use crate::git_panel::target::{find_root, head_name};
use crate::press::Press;
use crate::workspace::Tab;

/// Quanto tempo uma leitura vale.
const TTL: Duration = Duration::from_secs(2);

/// O que o chip mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Chip {
    /// Raiz do repositório.
    pub root: PathBuf,
    /// Branch (ou commit curto).
    pub branch: String,
}

/// Leituras recentes, por pasta do terminal.
#[derive(Default)]
pub(super) struct Chips(RefCell<HashMap<String, (Instant, Option<Chip>)>>);

impl Chips {
    /// O chip da pasta `dir` (lido de novo se a leitura passou do TTL).
    pub(super) fn get(&self, dir: &str) -> Option<Chip> {
        let now = Instant::now();
        let mut map = self.0.borrow_mut();
        if let Some((at, chip)) = map.get(dir)
            && now.duration_since(*at) < TTL
        {
            return chip.clone();
        }
        let chip = read(Path::new(dir));
        // Sem crescer para sempre: pastas velhas saem quando passam do TTL.
        map.retain(|_, (at, _)| now.duration_since(*at) < TTL);
        map.insert(dir.to_owned(), (now, chip.clone()));
        chip
    }
}

fn read(dir: &Path) -> Option<Chip> {
    let root = find_root(dir)?;
    let branch = head_name(&root)?;
    Some(Chip { root, branch })
}

impl Root {
    /// O chip `⎇ branch` do painel `block` (pasta `pane`), ou nada fora de
    /// repositório e em host remoto. Azul = é o que o Git está mostrando.
    pub(super) fn git_chip(
        &self,
        key: &TabKey,
        pane: &Tab,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.host_is_local(&key.host) {
            return None;
        }
        let dir = pane
            .cwd
            .as_deref()
            .or_else(|| pane.process.as_ref().and_then(|p| p.cwd.as_deref()))?;
        let chip = self.panel.chips.get(dir)?;
        let linked = self.panel.open
            && self.panel_shows_git(cx)
            && self
                .panel
                .git_source
                .as_ref()
                .is_some_and(|(k, b)| k == key && b.as_ref().is_none_or(|b| b == block));
        let repo = chip
            .root
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let (k, b) = (key.clone(), block.clone());
        Some(
            div()
                .id(SharedString::from(format!("git-chip:{block}")))
                .flex_shrink_1()
                .min_w_0()
                .max_w(px(180.0))
                .h(px(22.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .rounded(px(theme::PILL_RADIUS))
                .text_size(px(12.0))
                .map(|d| {
                    if linked {
                        d.bg(theme::color(ACCENT))
                            .text_color(theme::solid(0xFF_FFFF))
                    } else {
                        d.bg(theme::color(GROUP_BG))
                            .text_color(theme::color(TEXT_DIM))
                            .hover(|s| s.bg(theme::color(HOVER)))
                    }
                })
                .tooltip(super::history_tip::text(t!(
                    "git.chip_tip",
                    repo = repo,
                    branch = chip.branch
                )))
                // Sem isso o cabeçalho arrastaria a janela ou o painel.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_press(cx.listener(move |this, _, window, cx| {
                    this.open_git_for(&k, &b, window, cx);
                }))
                .child(div().truncate().child(format!("⎇ {}", chip.branch))), // no-i18n: símbolo + branch
        )
    }
}
