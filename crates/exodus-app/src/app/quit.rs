//! Fechar a janela (e com ela o app) sem perder edição: com alguma aba de
//! editor modificada (●), o × da barra, o fechar do sistema (Alt+F4, o
//! gerenciador de janelas) e o fim do app perguntam Salvar tudo /
//! Descartar / Cancelar (o diálogo de `confirm`). O GPUI não deixa
//! cancelar o `on_app_quit`; o app só termina quando a última janela
//! fecha, então vigiar o fechamento da janela cobre o quit.
//!
//! A janela reabre com o tamanho, a posição e o maximizado de quando
//! fechou (`window.json`, `exodus_core::window_state`): grava ao fechar e
//! meio segundo depois de cada mudança (cobre o app morto sem fechar). No
//! Wayland a posição é do compositor. Fora de todas as telas, centraliza.

use std::path::PathBuf;
use std::time::Duration;

use exodus_core::window_state::{WindowMode, WindowState};
use gpui::{App, AppContext as _, Bounds, Context, Task, Window, WindowBounds, point, px, size};

use super::Root;
use super::confirm::{Answer, Ask};
use crate::workspace::TabKey;

impl Root {
    /// Na abertura: o fechar do sistema passa por [`Root::may_close`].
    pub(super) fn guard_close(&mut self, window: &Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |r, cx| r.may_close(window, cx))
                .unwrap_or(true)
        });
    }

    /// Na abertura: grava o tamanho meio segundo depois de cada mudança
    /// (a anterior pendente é cancelada).
    pub(super) fn watch_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.window_file(cx) else {
            return;
        };
        let mut pending: Option<Task<()>> = None;
        cx.observe_window_bounds(window, move |_, window, cx| {
            let state = state_of(window.window_bounds());
            let path = path.clone();
            // Trocar a tarefa pendente cancela a anterior.
            drop(pending.replace(cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                cx.background_spawn(async move { save_state(&path, &state) })
                    .await;
            })));
        })
        .detach();
    }

    /// `window.json`; nenhum no modo benchmark (o tamanho dele é outro).
    fn window_file(&self, cx: &App) -> Option<PathBuf> {
        if self.bench.is_some() {
            return None;
        }
        let paths = self.live.read(cx).store().paths()?;
        Some(WindowState::path(paths.state_dir()))
    }

    /// Grava o tamanho agora (fechando).
    fn save_window(&self, window: &Window, cx: &App) {
        if let Some(path) = self.window_file(cx) {
            save_state(&path, &state_of(window.window_bounds()));
        }
    }

    /// Pode fechar já? Com o cartão ou abas modificados, pergunta e diz não.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.ask_dirty_file_card(cx) {
            return false;
        }
        let dirty = self.editors.modified(cx);
        if dirty.is_empty() {
            self.persist_editors(cx);
            self.close_our_tunnels();
            self.save_window(window, cx);
            return true;
        }
        if let Some(first) = dirty.first() {
            self.activate(&first.clone(), window, cx);
        }
        self.open_confirm(Ask::Quit(dirty), String::new(), cx);
        false
    }

    /// O × da barra de título.
    pub(crate) fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }

    /// Resposta do diálogo de fechar. `true` = a janela fechou.
    pub(super) fn answer_quit(
        &mut self,
        a: Answer,
        keys: &[TabKey],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match a {
            Answer::No => false,
            Answer::Discard => {
                self.persist_editors(cx);
                self.close_our_tunnels();
                self.save_window(window, cx);
                window.remove_window();
                true
            }
            Answer::Yes => match self.editors.save_all(keys, cx) {
                None => {
                    self.persist_editors(cx);
                    self.close_our_tunnels();
                    self.save_window(window, cx);
                    window.remove_window();
                    true
                }
                // Não gravou (conflito, erro): mostra a aba com o aviso.
                Some(key) => {
                    self.activate(&key, window, cx);
                    false
                }
            },
        }
    }
}

/// Como abrir: a janela da última vez (se ainda cabe numa tela) ou
/// a padrão centralizada.
pub(super) fn open_bounds(
    paths: Option<&exodus_core::config::Paths>,
    bench: Option<&crate::bench::Config>,
    cx: &App,
) -> WindowBounds {
    let default = window_size(bench);
    let saved = paths
        .filter(|_| bench.is_none())
        .and_then(|p| WindowState::load(&WindowState::path(p.state_dir())));
    let Some(state) = saved else {
        return WindowBounds::Windowed(Bounds::centered(None, default, cx));
    };
    let mut bounds = Bounds {
        origin: point(px(state.x), px(state.y)),
        size: size(px(state.width), px(state.height)),
    };
    let visible = cx.displays().iter().any(|d| d.bounds().intersects(&bounds));
    if !visible {
        bounds = Bounds::centered(None, bounds.size, cx);
    }
    match state.mode {
        WindowMode::Windowed => WindowBounds::Windowed(bounds),
        WindowMode::Maximized => WindowBounds::Maximized(bounds),
        WindowMode::Fullscreen => WindowBounds::Fullscreen(bounds),
    }
}

/// O que gravar das medidas do GPUI.
fn state_of(bounds: WindowBounds) -> WindowState {
    let (b, mode) = match bounds {
        WindowBounds::Windowed(b) => (b, WindowMode::Windowed),
        WindowBounds::Maximized(b) => (b, WindowMode::Maximized),
        WindowBounds::Fullscreen(b) => (b, WindowMode::Fullscreen),
    };
    WindowState {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width),
        height: f32::from(b.size.height),
        mode,
    }
}

fn save_state(path: &std::path::Path, state: &WindowState) {
    if let Err(e) = state.save(path) {
        tracing::warn!(error = %e, "não gravou o window.json");
    }
}

/// Tamanho padrão; no modo benchmark, o da grade alvo (ultrawide).
fn window_size(bench: Option<&crate::bench::Config>) -> gpui::Size<gpui::Pixels> {
    match bench {
        Some(_) => crate::bench::window_size(),
        None => size(px(1100.0), px(680.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grava_tamanho_posicao_e_maximizado() {
        let b = Bounds {
            origin: point(px(10.0), px(20.0)),
            size: size(px(900.0), px(600.0)),
        };
        let s = state_of(WindowBounds::Maximized(b));
        assert_eq!((s.x, s.y, s.width, s.height), (10.0, 20.0, 900.0, 600.0));
        assert_eq!(s.mode, WindowMode::Maximized);
        assert_eq!(
            state_of(WindowBounds::Windowed(b)).mode,
            WindowMode::Windowed
        );
        assert_eq!(
            state_of(WindowBounds::Fullscreen(b)).mode,
            WindowMode::Fullscreen
        );
    }
}
