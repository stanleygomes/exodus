//! Versão nova (DESIGN.md § Versão nova): ao abrir e a cada 24 h pergunta
//! ao GitHub pela última release (`curl`, numa thread de fundo). Mais nova
//! que a que roda = uma notificação do sistema (uma vez por versão) e um
//! cartão discreto no pé da lateral com Atualizar, Novidades e `×`.
//!
//! Atualizar roda o instalador de uma linha numa aba nova da sessão em
//! foco (ou da primeira do host local, se o foco for remoto), como
//! programa da aba (sem digitar no shell do usuário; dá para
//! ver o progresso); instalado por `.deb`/AppImage, abre a
//! página da release. Build de desenvolvimento não pergunta, a não ser
//! com `EXODUS_UPDATE_URL` (testes: um JSON local, `file://`).
//!
//! Na primeira abertura depois de atualizar, o mesmo lugar mostra
//! "Atualizado" com o link para a página da release que roda.

use std::path::{Path, PathBuf};
use std::time::Duration;

use exodus_core::update::{self, Install, Release, Seen};
use exodus_proto::{SessionId, shell_layout};
use gpui::{
    AppContext, Context, Div, FontWeight, InteractiveElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Task, div, px,
};
use serde_json::json;

use super::chrome;
use super::theme::{self, ACCENT, CARD_RADIUS, TEXT, TEXT_DIM};
use super::{LOCAL_HOST, Root};
use crate::notify::Cmd;
use crate::press::Press;
use crate::update_check::{self, Check};

/// Intervalo entre as perguntas ao GitHub.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// A release nova achada e o que já foi avisado.
#[derive(Default)]
pub(super) struct UpdateSlot {
    release: Option<Release>,
    seen: Seen,
    seen_path: Option<PathBuf>,
    /// Abriu numa versão nova (cartão de "atualizado" até o `×`).
    updated: bool,
    _task: Option<Task<()>>,
}

impl Root {
    /// Começa a checagem periódica (respeita `[notifications] updates`
    /// a cada volta).
    pub(super) fn start_update_check(&mut self, cx: &mut Context<Self>) {
        if cfg!(debug_assertions) && std::env::var_os(update_check::URL_ENV).is_none() {
            return;
        }
        let path = self
            .live
            .read(cx)
            .store()
            .paths()
            .map(|p| Seen::path(p.state_dir()));
        self.update.seen = path.as_deref().map(Seen::load).unwrap_or_default();
        self.update.seen_path = path;
        if self.update.seen.ran.as_deref() != Some(update_check::CURRENT) {
            self.update.updated = self.update.seen.open(update_check::CURRENT);
            self.save_seen();
        }
        self.update._task = Some(cx.spawn(async move |this, cx| {
            loop {
                match this.update(cx, |r, _| r.config.notifications.updates) {
                    Err(_) => return,
                    Ok(false) => {}
                    Ok(true) => {
                        let found = cx
                            .background_spawn(async { newer(update_check::check()) })
                            .await;
                        if this.update(cx, |r, cx| r.release_found(found, cx)).is_err() {
                            return;
                        }
                    }
                }
                cx.background_executor().timer(EVERY).await;
            }
        }));
    }

    fn release_found(&mut self, found: Option<Release>, cx: &mut Context<Self>) {
        let Some(release) = found else {
            return;
        };
        if self.update.seen.notified.as_ref() != Some(&release.version) {
            if self.config.notifications.enabled {
                let body = t!("update.body", version = release.version);
                self.notifier(cx)
                    .send(Cmd::Plain(t!("update.title").to_owned(), body));
            }
            self.update.seen.notified = Some(release.version.clone());
            self.save_seen();
        }
        self.update.release = Some(release);
        cx.notify();
    }

    fn save_seen(&self) {
        if let Some(path) = &self.update.seen_path
            && let Err(e) = self.update.seen.save(path)
        {
            tracing::warn!(error = %e, "não gravou o update.json");
        }
    }

    /// O `×`: esconde o cartão desta versão (volta na próxima).
    fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = &self.update.release else {
            return;
        };
        self.update.seen.dismissed = Some(release.version.clone());
        self.save_seen();
        cx.notify();
    }

    /// O "Atualizar" do Sobre: a versão que ele achou, já instalando.
    pub(super) fn update_to(&mut self, release: Release, cx: &mut Context<Self>) {
        self.update.release = Some(release);
        self.run_update(cx);
    }

    /// Atualizar: instalador numa aba nova, ou a página da release.
    fn run_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.update.release.clone() else {
            return;
        };
        match install_kind() {
            Install::OneLine => {
                let layout = shell_layout(Some(json!({
                    "command": ["bash", "-c", install_script(&release.version), "exodus", t!("update.restart")],
                    "exit": { "on_completion": false },
                })));
                match self.local_session() {
                    Some(at) => self.new_tab_with(at, Some(t!("update.session")), layout, cx),
                    None => self.create_session_with(LOCAL_HOST, t!("update.session"), layout, cx),
                }
            }
            Install::Other => cx.open_url(&release.notes_url),
        }
    }

    /// Onde abre a aba do instalador: a sessão em foco, se for do host
    /// local; senão a primeira sessão local. Sessão nova só sem nenhuma
    /// (dono, 2026-12-23: cada Atualizar criava uma sessão).
    fn local_session(&self) -> Option<(String, SessionId)> {
        if let Some(k) = self
            .active
            .as_ref()
            .filter(|k| k.host == LOCAL_HOST && !k.is_local())
        {
            return Some((k.host.clone(), k.session.clone()));
        }
        let host = self.ws.host(LOCAL_HOST)?;
        Some((host.id.clone(), host.sessions.first()?.id.clone()))
    }

    /// O cartão do pé da lateral: versão nova não dispensada ou, sem
    /// ela, "atualizado" na primeira abertura da versão nova.
    pub(super) fn update_card(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let fresh = self
            .update
            .release
            .as_ref()
            .filter(|r| self.update.seen.dismissed.as_ref() != Some(&r.version));
        if let Some(release) = fresh {
            let actions = self.update_actions(release.notes_url.clone(), cx);
            let close = cx.listener(|this, _, _, cx| this.dismiss_update(cx));
            return Some(card(t!("update.title"), &release.version, close, actions));
        }
        if !self.update.updated {
            return None;
        }
        let close = cx.listener(|this, _, _, cx| this.dismiss_updated(cx));
        Some(card(
            t!("update.updated"),
            update_check::CURRENT,
            close,
            self.updated_actions(cx),
        ))
    }

    /// Fecha o "atualizado" (só volta na próxima versão).
    fn dismiss_updated(&mut self, cx: &mut Context<Self>) {
        self.update.updated = false;
        cx.notify();
    }

    /// O link para a página da release que roda (e fecha o cartão).
    fn updated_actions(&self, cx: &mut Context<Self>) -> Div {
        div().pt(px(4.0)).child(
            div()
                .id("update-changes")
                .text_color(theme::color(ACCENT))
                .hover(|s| s.underline())
                .on_press(cx.listener(|this, _, _, cx| {
                    cx.open_url(&release_page(update_check::CURRENT));
                    this.dismiss_updated(cx);
                }))
                .child(t!("update.changes")),
        )
    }

    /// Atualizar (botão azul) e Novidades (link para a release).
    fn update_actions(&self, notes: String, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .pt(px(4.0))
            .child(
                div()
                    .id("update-run")
                    .px(px(10.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .bg(theme::color(ACCENT))
                    .text_color(gpui::white())
                    .font_weight(FontWeight::MEDIUM)
                    .hover(|s| s.opacity(0.9))
                    .on_press(cx.listener(|this, _, _, cx| this.run_update(cx)))
                    .child(t!("update.install")),
            )
            .child(
                div()
                    .id("update-notes")
                    .text_color(theme::color(ACCENT))
                    .hover(|s| s.underline())
                    .on_press(move |_, _, cx| cx.open_url(&notes))
                    .child(t!("update.notes")),
            )
    }
}

/// O cartão: título, `×`, "Exodus X.Y.Z" e as ações. Fica embaixo da
/// busca, empurrando a lista.
fn card(
    title: &'static str,
    version: &str,
    close: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    actions: Div,
) -> Stateful<Div> {
    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(TEXT))
                .child(title),
        )
        .child(
            chrome::small_svg_button("update-close", chrome::icon::CLOSE)
                .tooltip(super::history_tip::text(t!("update.dismiss")))
                .on_press(close),
        );
    div()
        .id("update")
        .mx(px(8.0))
        .mt(px(2.0))
        .mb(px(8.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .rounded(px(CARD_RADIUS))
        .border_1()
        // Embaixo da busca, tingido com o destaque do tema (dono,
        // 2026-12-17: no rodapé ficava escondido).
        .border_color(theme::with_alpha(ACCENT >> 8, 0.45))
        .bg(theme::with_alpha(ACCENT >> 8, 0.14))
        .text_size(px(12.0))
        .child(head)
        .child(
            div()
                .text_color(theme::color(TEXT_DIM))
                .child(t!("update.version", version = version)),
        )
        .child(actions)
}

/// A página da release `version` no GitHub (a tag é `v` + versão).
fn release_page(version: &str) -> String {
    format!("{}/releases/tag/v{version}", env!("CARGO_PKG_REPOSITORY"))
}

/// Mostra o comando, roda o instalador e, se deu certo, o texto de
/// reiniciar (`$1`, fora do script: sem aspas a escapar). A aba fica
/// aberta no fim para ler a saída. A versão vai explícita: sem ela o
/// instalador pega o `latest`, que pula as pré-releases. `EXODUS_FROM_APP`
/// cala o aviso de PATH: a sessão roda com o PATH do serviço do Rex, não o
/// do shell da pessoa (dono, 2026-12-23: avisava à toa).
fn install_script(version: &str) -> String {
    let c = update::install_command(version);
    // no-i18n: script de shell (o texto traduzido chega em `$1`)
    format!(r#"export EXODUS_FROM_APP=1; echo "\$ {c}"; echo; {c} && {{ echo; echo "$1"; }}"#)
}

/// Como este binário foi instalado.
fn install_kind() -> Install {
    let (Ok(exe), Some(home)) = (std::env::current_exe(), std::env::var_os("HOME")) else {
        return Install::Other;
    };
    let appimage = std::env::var_os("APPIMAGE").is_some();
    update::install_kind(&exe, Path::new(&home), appimage)
}

/// Só a versão mais nova interessa ao aviso.
fn newer(check: Check) -> Option<Release> {
    match check {
        Check::Newer(r) => Some(r),
        Check::UpToDate | Check::Failed => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pagina_da_release_que_roda() {
        assert_eq!(
            super::release_page("1.0.0-beta.8"),
            "https://github.com/stanleygomes/exodus/releases/tag/v1.0.0-beta.8"
        );
    }
}
