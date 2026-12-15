//! Versão nova (DESIGN.md § Versão nova): ao abrir e a cada 24 h pergunta
//! ao GitHub pela última release (`curl`, numa thread de fundo). Mais nova
//! que a que roda = uma notificação do sistema (uma vez por versão) e um
//! cartão discreto no pé da lateral com Atualizar, Novidades e `×`.
//!
//! Atualizar roda o instalador de uma linha numa sessão nova do host
//! local, como programa da aba (sem digitar no shell do usuário; dá para
//! ver o progresso); instalado por `.deb`/AppImage, abre a
//! página da release. Build de desenvolvimento não pergunta, a não ser
//! com `EXODUS_UPDATE_URL` (testes: um JSON local, `file://`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use exodus_core::update::{self, Install, Release, Seen};
use exodus_proto::shell_layout;
use gpui::{
    AppContext, Context, Div, FontWeight, InteractiveElement, ParentElement, Stateful, Styled,
    Task, div, px,
};
use serde_json::json;

use super::chrome;
use super::theme::{self, ACCENT, BORDER, CARD_RADIUS, GROUP_BG, TEXT, TEXT_DIM};
use super::{LOCAL_HOST, Root};
use crate::notify::Cmd;
use crate::press::Press;

/// Intervalo entre as perguntas ao GitHub.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Troca a URL do `releases/latest` (e liga a checagem em debug).
const URL_ENV: &str = "EXODUS_UPDATE_URL";

/// A release nova achada e o que já foi avisado.
#[derive(Default)]
pub(super) struct UpdateSlot {
    release: Option<Release>,
    seen: Seen,
    seen_path: Option<PathBuf>,
    _task: Option<Task<()>>,
}

impl Root {
    /// Começa a checagem periódica (respeita `[notifications] updates`
    /// a cada volta).
    pub(super) fn start_update_check(&mut self, cx: &mut Context<Self>) {
        let custom = std::env::var(URL_ENV).ok();
        if cfg!(debug_assertions) && custom.is_none() {
            return;
        }
        let url = custom.unwrap_or_else(|| update::LATEST_URL.to_owned());
        let path = self
            .live
            .read(cx)
            .store()
            .paths()
            .map(|p| Seen::path(p.state_dir()));
        self.update.seen = path.as_deref().map(Seen::load).unwrap_or_default();
        self.update.seen_path = path;
        self.update._task = Some(cx.spawn(async move |this, cx| {
            loop {
                match this.update(cx, |r, _| r.config.notifications.updates) {
                    Err(_) => return,
                    Ok(false) => {}
                    Ok(true) => {
                        let url = url.clone();
                        let found = cx.background_spawn(async move { fetch(&url) }).await;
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
        let Some(release) =
            found.filter(|r| update::is_newer(&r.version, env!("CARGO_PKG_VERSION")))
        else {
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

    /// Atualizar: instalador numa sessão nova, ou a página da release.
    fn run_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.update.release.clone() else {
            return;
        };
        match install_kind() {
            Install::OneLine => {
                let layout = shell_layout(Some(json!({
                    "command": ["bash", "-c", install_script(), "exodus", t!("update.restart")],
                    "exit": { "on_completion": false },
                })));
                self.create_session_with(LOCAL_HOST, t!("update.session"), layout, cx);
            }
            Install::Other => cx.open_url(&release.notes_url),
        }
    }

    /// O cartão do pé da lateral, se há versão nova não dispensada.
    pub(super) fn update_card(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let release = self.update.release.as_ref()?;
        if self.update.seen.dismissed.as_ref() == Some(&release.version) {
            return None;
        }
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(TEXT))
                    .child(t!("update.title")),
            )
            .child(
                chrome::small_svg_button("update-close", chrome::icon::CLOSE)
                    .on_press(cx.listener(|this, _, _, cx| this.dismiss_update(cx))),
            );
        Some(
            div()
                .id("update")
                .mx(px(8.0))
                .mb(px(6.0))
                .p(px(10.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .rounded(px(CARD_RADIUS))
                .border_1()
                .border_color(theme::color(BORDER))
                .bg(theme::color(GROUP_BG))
                .text_size(px(12.0))
                .child(head)
                .child(
                    div()
                        .text_color(theme::color(TEXT_DIM))
                        .child(t!("update.version", version = release.version)),
                )
                .child(self.update_actions(release.notes_url.clone(), cx)),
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

/// Mostra o comando, roda o instalador e, se deu certo, o texto de
/// reiniciar (`$1`, fora do script: sem aspas a escapar). A aba fica
/// aberta no fim para ler a saída.
fn install_script() -> String {
    let c = update::INSTALL_COMMAND;
    // no-i18n: script de shell (o texto traduzido chega em `$1`)
    format!(r#"echo "\$ {c}"; echo; {c} && {{ echo; echo "$1"; }}"#)
}

/// Como este binário foi instalado.
fn install_kind() -> Install {
    let (Ok(exe), Some(home)) = (std::env::current_exe(), std::env::var_os("HOME")) else {
        return Install::Other;
    };
    let appimage = std::env::var_os("APPIMAGE").is_some();
    update::install_kind(&exe, Path::new(&home), appimage)
}

/// Baixa e lê o `releases/latest` (falha de rede = nada de novo).
fn fetch(url: &str) -> Option<Release> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "-m", "20", "--proto", "=https,file"])
        // no-i18n: cabeçalho HTTP
        .args(["-H", "Accept: application/vnd.github+json", url])
        .output();
    match out {
        Ok(out) if out.status.success() => {
            update::parse_latest(&String::from_utf8_lossy(&out.stdout))
        }
        Ok(_) => None,
        Err(e) => {
            tracing::debug!(error = %e, "curl indisponível para checar versão");
            None
        }
    }
}
