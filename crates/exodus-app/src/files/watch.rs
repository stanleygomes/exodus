//! A aba Arquivos se atualiza sozinha: vigia (sem polling) a raiz, as
//! pastas abertas e o `.git` do repositório (o estado muda ali). Uma
//! rajada de eventos (build, `git checkout`) vira uma releitura só.

use std::time::Duration;

use gpui::Context;

use super::FilesView;

/// Espera depois do primeiro aviso, juntando os seguintes.
const DEBOUNCE: Duration = Duration::from_millis(250);

impl FilesView {
    /// Refaz o vigia com as pastas mostradas agora (abriu ou fechou uma
    /// pasta, trocou de lugar, achou o repositório).
    pub(super) fn rewatch(&mut self, cx: &mut Context<Self>) {
        self.watch = None;
        let Some(tree) = &self.tree else {
            return;
        };
        let git = self.marks.git_dir();
        let dirs = tree.shown_dirs().chain(git.as_deref());
        let (watcher, rx) = match crate::dir_watch::watch_all(dirs) {
            Ok(pair) => pair,
            Err(e) => {
                tracing::debug!(error = %e, "arquivos: sem vigia da pasta");
                return;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor().timer(DEBOUNCE).await;
                while rx.try_recv().is_ok() {}
                if this.update(cx, |v, cx| v.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        self.watch = Some((watcher, task));
    }
}
