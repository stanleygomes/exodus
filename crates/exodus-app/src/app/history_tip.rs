//! Hover da aba com agente: o estado agora ("trabalhando há 12 min") e as
//! últimas execuções daquela aba, lidas do histórico na hora do hover (o
//! banco só é aberto se já existir). Também a dica de texto puro da
//! lateral; as duas abrem logo abaixo do ponteiro.

use exodus_core::agents::{HistoryStore, TabKey, default_history_path};
use gpui::{
    AnyView, App, AppContext, Div, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use super::theme::{self, TEXT, TEXT_DIM};
use crate::workspace::elapsed;

/// Quantas execuções o hover mostra.
const RECENT: usize = 5;

/// O conteúdo do hover.
struct HistoryTip {
    now: Option<String>,
    runs: Vec<String>,
}

/// Distância do balão abaixo do ponteiro: o GPUI põe a dica colada no
/// mouse, em cima do texto da própria linha; descer a deixa logo abaixo.
pub(super) const BELOW_POINTER: f32 = 18.0;

/// O balão das dicas da lateral (vidro flutuante, texto pequeno).
pub(super) fn bubble() -> Div {
    div()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .bg(theme::with_alpha(theme::FLOAT_TINT, theme::FLOAT_OPACITY))
        .border_1()
        .border_color(theme::color(theme::FLOAT_BORDER))
        .font_family(theme::UI_FONT)
        .text_size(px(12.0))
        .text_color(theme::color(TEXT))
        .flex()
        .flex_col()
        .gap(px(2.0))
}

impl Render for HistoryTip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        // Sem estado nem histórico, nada: um balão vazio virava um
        // quadradinho solto em cima da linha.
        if self.now.is_none() && self.runs.is_empty() {
            return div();
        }
        let runs = self.runs.iter().map(|r| {
            div()
                .text_size(px(11.0))
                .text_color(theme::color(TEXT_DIM))
                .child(r.clone())
        });
        div()
            .pt(px(BELOW_POINTER))
            .child(bubble().children(self.now.clone()).children(runs))
    }
}

/// Dica de texto puro (o erro inteiro do host, por exemplo).
struct TextTip(SharedString);

impl Render for TextTip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .pt(px(BELOW_POINTER))
            .child(bubble().max_w(px(320.0)).child(self.0.clone()))
    }
}

/// Monta a dica com `text`.
pub(crate) fn text(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| TextTip(text.clone())).into()
}

/// Monta o hover para a aba `key`; `now` = o estado já em texto.
pub(super) fn builder(
    key: TabKey,
    now: Option<String>,
    now_ms: i64,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let runs = recent_runs(&key, now_ms);
        let now = now.clone();
        cx.new(|_| HistoryTip { now, runs }).into()
    }
}

fn recent_runs(key: &TabKey, now_ms: i64) -> Vec<String> {
    let Some(path) = default_history_path().filter(|p| p.exists()) else {
        return Vec::new();
    };
    match HistoryStore::open(&path).and_then(|s| s.recent_for_tab(key, RECENT)) {
        Ok(runs) => runs.iter().map(|r| elapsed::run_line(r, now_ms)).collect(),
        Err(e) => {
            tracing::debug!(error = %e, "histórico ilegível");
            Vec::new()
        }
    }
}
