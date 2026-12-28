//! O que fazer com um caminho clicado no terminal (M12): resolve contra a
//! pasta da aba e abre no editor do Exodus (no cartão ao lado dos
//! terminais; binário abre a pasta), no `$EDITOR` numa aba nova do Rex
//! (na pasta do arquivo) ou a pasta pelo sistema (`xdg-open`).

use std::path::{Path, PathBuf};

use exodus_proto::shell_layout;
use gpui::{Context, Window};
use serde_json::json;

use super::{LOCAL_HOST, Root};
use crate::editor::file::looks_binary;
use crate::editor::path_link::{PathHit, resolve};
use crate::terminal_view::path_hover::{PathEvent, editor_command};
use crate::workspace::TabKey;

impl Root {
    /// Um caminho clicado na aba `key`.
    pub(super) fn on_path_event(
        &mut self,
        key: &TabKey,
        e: &PathEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hit = match e {
            PathEvent::Open(h)
            | PathEvent::External(h)
            | PathEvent::Folder(h)
            | PathEvent::Compare(h) => h,
            PathEvent::Copy(h) => return self.copy_hit(key, h, cx),
            PathEvent::Format(lang, text) => return self.open_formatted(*lang, text, window, cx),
            PathEvent::DecodeJwt(text) => return self.open_jwt(text, window, cx),
        };
        let Some(path) = self.resolve_hit(key, hit) else {
            return;
        };
        let local = key.host == LOCAL_HOST;
        match e {
            PathEvent::Open(_) => self.open_path_hit(key, path, hit, window, cx),
            PathEvent::External(_) => self.open_external(key, &path, hit, cx),
            PathEvent::Compare(_) | PathEvent::Folder(_) if !local => {
                tracing::info!("comparar ou abrir pasta de host remoto: sem suporte");
            }
            PathEvent::Compare(_) => self.compare_in_card(path, window, cx),
            PathEvent::Folder(_) => open_folder(&path, cx),
            PathEvent::Copy(_) | PathEvent::Format(..) | PathEvent::DecodeJwt(_) => {}
        }
    }

    /// Abrir no editor. Local: no cartão ao lado dos terminais, na mesma
    /// aba (dono, 2026-12-18); imagem também (o cartão mostra); outro
    /// binário (PDF, zip) abre a pasta pelo sistema (dono, 2026-12-28). Remoto: o
    /// cartão só lê disco local, vai em aba.
    fn open_path_hit(
        &mut self,
        key: &TabKey,
        path: PathBuf,
        hit: &PathHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = hit.line.map(|l| (l, hit.col.unwrap_or(1)));
        let image = crate::editor::image::is_viewable_image(&path);
        if key.host == LOCAL_HOST && !image && looks_binary(&path) {
            open_folder(&path, cx);
        } else if key.host == LOCAL_HOST {
            self.open_file_card(path, at, window, cx);
        } else {
            self.open_editor(path, at, Some(key.clone()), window, cx);
        }
    }

    /// Copia o caminho completo, se resolve; senão como está escrito.
    fn copy_hit(&self, key: &TabKey, h: &PathHit, cx: &mut Context<Self>) {
        let full = self.resolve_hit(key, h);
        let text = full.map_or_else(|| h.path.clone(), |p| p.to_string_lossy().into_owned());
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    }

    /// O caminho absoluto (no host local, só se existir). Sem a pasta da
    /// aba, um relativo não resolve e é recusado.
    fn resolve_hit(&self, key: &TabKey, hit: &PathHit) -> Option<PathBuf> {
        let tab = self.ws.tab(key)?;
        let path = resolve(&hit.path, tab.cwd.as_deref(), tab.home.as_deref());
        let ok = path
            .as_ref()
            .is_some_and(|p| key.host != LOCAL_HOST || p.exists());
        if !ok {
            tracing::info!("caminho clicado não resolve ou não existe");
        }
        path.filter(|_| ok)
    }

    /// Aba nova na sessão de `key`, na pasta do arquivo, rodando o
    /// `$EDITOR` nele.
    fn open_external(&mut self, key: &TabKey, path: &Path, hit: &PathHit, cx: &mut Context<Self>) {
        let Some(command) = editor_command(&path.to_string_lossy(), hit.line) else {
            tracing::info!("caminho não dá para passar ao $EDITOR com segurança");
            return;
        };
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let dir: PathBuf = path
            .parent()
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf);
        let layout = shell_layout(Some(json!({ "cwd": dir.to_string_lossy() })));
        let fut = control.new_window(&key.session, None, layout);
        let (host, session) = (key.host.clone(), key.session.clone());
        cx.spawn(async move |this, cx| {
            let w = match fut.await {
                Ok(w) => w,
                Err(e) => return tracing::warn!(error = %e, "aba do $EDITOR falhou"),
            };
            if let Some(block) = w.block_ids.first()
                && let Err(e) = control.write(&session, block, &command).await
            {
                tracing::warn!(error = %e, "não digitou o $EDITOR");
            }
            let key = TabKey {
                host,
                session,
                window: w.window_id,
            };
            let _ = this.update(cx, |r, cx| r.expect_tab(key, cx));
        })
        .detach();
    }
}

/// A pasta do arquivo pelo sistema (o GPUI chama o `xdg-open`).
fn open_folder(path: &Path, cx: &Context<Root>) {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    cx.open_with_system(dir);
}
