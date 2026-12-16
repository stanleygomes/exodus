//! Boas-vindas do primeiro acesso (dono, 2026-12-16): sem tela nova, as
//! etapas aparecem no cartão do terminal, no jeito das telas "O que há de
//! novo" da Apple (título, subtítulo e três recursos com ícone). Continuar
//! avança, Pular (discreto) encerra; nos dois casos o terminal volta e um
//! marcador em `~/.local/state/exodus/welcome` faz ela não voltar mais.
//!
//! Enter/→ avançam, ← volta, Esc pula. Enquanto está na tela, o foco é
//! dela: digitar não cai no shell escondido atrás.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Styled, Window, div, img, prelude::FluentBuilder, px, svg,
};

use super::Root;
use super::theme::{self, ACCENT, HOVER, TEXT, TEXT_DIM};
use crate::motion::MotionExt as _;
use crate::press::Press as _;

/// Nome do marcador na pasta de estado.
const MARKER: &str = "welcome";
/// Largura da coluna (as linhas longas cansam a leitura).
const COLUMN_W: f32 = 440.0;

mod steps;

use steps::{Feature, steps};

/// Tamanho do logo na primeira etapa.
const LOGO_SIZE: f32 = 104.0;

static LOGO: std::sync::LazyLock<std::sync::Arc<gpui::Image>> =
    std::sync::LazyLock::new(|| crate::settings::window::info::logo(LOGO_SIZE));

/// Altura do Pular (a última etapa guarda o espaço dele).
const SKIP_H: f32 = 26.0;

/// Quantas etapas há.
const STEPS: usize = 4;

/// A boas-vindas na casca: o progresso e o foco dela.
pub(super) struct Welcome {
    progress: Progress,
    focus: FocusHandle,
}

impl Welcome {
    /// Lê o marcador; `quiet` (medição, passeio de QA) nunca mostra.
    pub(super) fn load(quiet: bool, cx: &mut Context<Root>) -> Self {
        let marker = exodus_core::config::Paths::from_env()
            .ok()
            .map(|p| p.state_dir().join(MARKER));
        Self {
            progress: Progress::at(marker, quiet),
            focus: cx.focus_handle(),
        }
    }

    /// Está na tela?
    pub(super) const fn showing(&self) -> bool {
        self.progress.showing()
    }
}

/// A etapa na tela (`None` = já vista ou desligada) e o marcador.
struct Progress {
    step: Option<usize>,
    marker: Option<PathBuf>,
}

impl Progress {
    fn at(marker: Option<PathBuf>, quiet: bool) -> Self {
        let seen = marker.as_deref().is_none_or(std::path::Path::exists);
        Self {
            step: (!quiet && !seen).then_some(0),
            marker,
        }
    }

    const fn showing(&self) -> bool {
        self.step.is_some()
    }

    /// Avança; da última etapa, encerra.
    fn next(&mut self) {
        self.step = self.step.map(|s| s + 1).filter(|s| *s < STEPS);
        if self.step.is_none() {
            self.finish();
        }
    }

    fn back(&mut self) {
        self.step = self.step.map(|s| s.saturating_sub(1));
    }

    /// Encerra (fim ou Pular) e grava o marcador.
    fn finish(&mut self) {
        self.step = None;
        let Some(marker) = &self.marker else { return };
        let written = marker
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(marker, "1\n"));
        if let Err(e) = written {
            tracing::warn!(error = %e, "não gravou o marcador da boas-vindas");
        }
    }
}

/// O que a tecla faz na boas-vindas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    Next,
    Back,
    Skip,
}

fn key_move(e: &KeyDownEvent) -> Option<Move> {
    let k = &e.keystroke;
    if e.is_held || k.modifiers.modified() {
        return None;
    }
    match k.key.as_str() {
        "enter" | "right" => Some(Move::Next),
        "left" => Some(Move::Back),
        "escape" => Some(Move::Skip),
        _ => None,
    }
}

impl Root {
    /// O foco fica na boas-vindas enquanto ela está na tela (o terminal
    /// que abre atrás tenta levá-lo).
    pub(super) fn keep_welcome_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let free = self.search.is_none() && self.confirm.is_none() && self.settings.is_none();
        if self.welcome.showing() && free && !self.welcome.focus.is_focused(window) {
            window.focus(&self.welcome.focus, cx);
        }
    }

    fn welcome_move(&mut self, m: Move, window: &mut Window, cx: &mut Context<Self>) {
        match m {
            Move::Next => self.welcome.progress.next(),
            Move::Back => self.welcome.progress.back(),
            Move::Skip => self.welcome.progress.finish(),
        }
        if !self.welcome.showing() {
            self.focus_terminal(window, cx);
        }
        cx.notify();
    }

    /// A etapa na tela, se há (o cartão mostra ela no lugar do terminal).
    pub(super) fn welcome_body(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.welcome.progress.step?;
        let all = steps();
        let step = all.get(at)?;
        let last = at + 1 == STEPS;
        let column = step_column(at, step);
        let body = div()
            .id("welcome")
            .track_focus(&self.welcome.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if let Some(m) = key_move(e) {
                    cx.stop_propagation();
                    this.welcome_move(m, window, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .p(px(32.0))
            // Texto no meio do espaço livre e botões fixos embaixo: trocar
            // de etapa não mexe no Continuar.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pb(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(column),
            )
            .child(self.welcome_footer(at, last, cx));
        Some(body.into_any_element())
    }

    /// Pontos das etapas, Continuar (destaque) e Pular (discreto).
    fn welcome_footer(&self, at: usize, last: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let label = if last {
            t!("welcome.start")
        } else {
            t!("welcome.continue")
        };
        div()
            .flex_none()
            .pb(px(16.0))
            .w(px(280.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(dots(at))
            .child(
                div()
                    .id("welcome-continue")
                    .mt(px(6.0))
                    .w_full()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(theme::color(ACCENT))
                    .hover(|s| s.opacity(0.9))
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(gpui::white())
                    .on_press(cx.listener(|this, _, window, cx| {
                        this.welcome_move(Move::Next, window, cx);
                    }))
                    .child(label),
            )
            // Sem Pular na última, o espaço dele fica (nada sobe).
            .when(last, |d| d.child(div().h(px(SKIP_H))))
            .when(!last, |d| {
                d.child(
                    div()
                        .id("welcome-skip")
                        .h(px(SKIP_H))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(px(6.0))
                        .hover(|s| s.bg(theme::color(HOVER)))
                        .text_size(px(13.0))
                        .text_color(theme::color(TEXT_DIM))
                        .on_press(cx.listener(|this, _, window, cx| {
                            this.welcome_move(Move::Skip, window, cx);
                        }))
                        .child(t!("welcome.skip")),
                )
            })
    }
}

/// Logo (só na primeira), título, subtítulo e os recursos da etapa.
fn step_column(at: usize, step: &steps::Step) -> impl IntoElement {
    div()
        .w(px(COLUMN_W))
        .flex()
        .flex_col()
        .items_center()
        // O logo em destaque abre a primeira etapa (dono, 2026-12-16).
        .when(at == 0, |d| {
            d.child(img(LOGO.clone()).size(px(LOGO_SIZE)).mb(px(22.0)))
        })
        .child(
            div()
                .text_size(px(28.0))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::color(TEXT))
                .text_center()
                .child(step.title),
        )
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(15.0))
                .text_color(theme::color(TEXT_DIM))
                .text_center()
                .child(step.subtitle),
        )
        .child(
            div()
                .mt(px(36.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(22.0))
                .children(step.features.iter().map(|f| feature(*f))),
        )
        .reveal(("welcome-step", at))
}

/// Uma linha de recurso: ícone no destaque, título forte e descrição.
fn feature((icon, title, text): Feature) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(16.0))
        .child(
            svg()
                .data(icon)
                .flex_none()
                .mt(px(2.0))
                .size(px(26.0))
                .text_color(theme::color(ACCENT)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::color(TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(19.0))
                        .text_color(theme::color(TEXT_DIM))
                        .child(text),
                ),
        )
}

/// Os pontos das etapas: o atual aceso.
fn dots(at: usize) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .gap(px(7.0))
        .children((0..STEPS).map(|i| {
            let token = if i == at { TEXT } else { TEXT_DIM };
            div()
                .size(px(7.0))
                .rounded_full()
                .bg(theme::color(token))
                .when(i != at, |d| d.opacity(0.35))
        }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn welcome(dir: &std::path::Path, quiet: bool) -> Progress {
        Progress::at(Some(dir.join("state/welcome")), quiet)
    }

    #[test]
    fn primeira_vez_mostra_e_ao_fim_nao_volta() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = welcome(dir.path(), false);
        assert_eq!(w.step, Some(0));
        w.back();
        assert_eq!(w.step, Some(0), "não volta antes da primeira");
        for _ in 1..STEPS {
            w.next();
        }
        assert_eq!(w.step, Some(STEPS - 1));
        w.next();
        assert!(!w.showing());
        assert!(!welcome(dir.path(), false).showing(), "marcador gravado");
    }

    #[test]
    fn pular_grava_e_medicao_nao_mostra() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!welcome(dir.path(), true).showing());
        let mut w = welcome(dir.path(), false);
        w.finish();
        assert!(!welcome(dir.path(), false).showing());
    }

    #[test]
    fn teclas() {
        let down = |text: &'static str| KeyDownEvent {
            keystroke: gpui::Keystroke::parse(text).unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        assert_eq!(key_move(&down("enter")), Some(Move::Next));
        assert_eq!(key_move(&down("left")), Some(Move::Back));
        assert_eq!(key_move(&down("escape")), Some(Move::Skip));
        assert_eq!(key_move(&down("ctrl-enter")), None);
        assert_eq!(key_move(&down("a")), None);
    }
}
