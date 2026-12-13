//! Primitivas do driver: esperar, digitar, rodar um comando no shell do
//! terminal e achar o marcador de fim na tela.

use std::time::{Duration, Instant};

use exodus_proto::KeyInput;
use gpui::{AnyWindowHandle, AsyncApp, Context, WeakEntity};

use super::Config;
use crate::probe::Samples;
use crate::terminal_view::TerminalView;
use crate::terminal_view::keys::text_input;

/// Intervalo entre consultas à tela.
const POLL: Duration = Duration::from_millis(20);

/// Quem comanda a vista durante o benchmark.
pub struct Driver<'a> {
    view: WeakEntity<TerminalView>,
    window: AnyWindowHandle,
    cx: &'a mut AsyncApp,
    /// Parâmetros.
    pub cfg: Config,
    marker: u32,
}

impl<'a> Driver<'a> {
    /// Novo driver sobre `view`.
    pub fn new(
        view: WeakEntity<TerminalView>,
        window: AnyWindowHandle,
        cfg: Config,
        cx: &'a mut AsyncApp,
    ) -> Self {
        Self {
            view,
            window,
            cx,
            cfg,
            marker: 0,
        }
    }

    /// Acesso à vista; `None` se ela sumiu.
    pub fn with<R>(
        &mut self,
        f: impl FnOnce(&mut TerminalView, &mut Context<TerminalView>) -> R,
    ) -> Option<R> {
        self.view.update(self.cx, f).ok()
    }

    /// Acesso à janela.
    pub fn with_window<R>(&mut self, f: impl FnOnce(&mut gpui::Window) -> R) -> Option<R> {
        self.window.update(self.cx, |_, w, _| f(w)).ok()
    }

    /// Dorme `ms` milissegundos.
    pub async fn sleep(&self, ms: u64) {
        self.cx
            .background_executor()
            .timer(Duration::from_millis(ms))
            .await;
    }

    /// Espera `cond` ficar verdadeira, até `limit`. `false` = estourou.
    pub async fn wait(
        &mut self,
        limit: Duration,
        cond: impl Fn(&mut TerminalView) -> bool,
    ) -> bool {
        let start = Instant::now();
        while start.elapsed() < limit {
            if self.with(|v, _| cond(v)).unwrap_or(false) {
                return true;
            }
            self.cx.background_executor().timer(POLL).await;
        }
        false
    }

    /// Manda uma tecla.
    pub fn press(&mut self, key: &KeyInput) {
        self.with(|v, cx| v.press(key, cx));
    }

    /// Zera as amostras acumuladas.
    pub fn reset_samples(&mut self) {
        self.with(|v, _| v.probe_mut().take());
    }

    /// Entrega as amostras desde o último `reset_samples`/`samples`.
    pub fn samples(&mut self) -> Samples {
        self.with(|v, _| v.probe_mut().take()).unwrap_or_default()
    }

    /// Digita `cmd` no shell e espera o marcador de fim aparecer na tela.
    /// O marcador é montado com `''` para o eco da linha digitada não
    /// casar com a saída. `false` = estourou o tempo.
    pub async fn run(&mut self, cmd: &str, limit: Duration) -> bool {
        self.marker += 1;
        let id = self.marker;
        let line = format!("{cmd}; echo __EXO_''DONE_{id}__");
        self.press(&text_input(&line));
        self.press(&KeyInput::press("enter", "\r"));
        let needle = format!("__EXO_DONE_{id}__");
        self.wait(limit, move |v| v.screen_contains(&needle)).await
    }

    /// Encerra o app.
    pub fn quit(&mut self) {
        self.cx.update(|cx| cx.quit());
    }
}
