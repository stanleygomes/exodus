//! Sobre: o logo, o nome e a versão em destaque no topo (dono,
//! 2026-12-14), depois atualizações, licença e código. Abrir a tela já
//! pergunta ao GitHub se há versão nova (dono, 2026-12-16).

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Image, ImageFormat, IntoElement, ParentElement,
    Styled, div, img, px,
};

use super::{InstallUpdate, SettingsWindow};
use crate::settings::widgets::{card, dim, primary_button, row, small_button};
use crate::update_check::{self, Check};

/// O "Verificar atualizações".
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum UpdateState {
    /// Ainda não perguntou.
    Idle,
    /// Perguntando ao GitHub.
    Checking,
    /// A resposta.
    Done(Check),
}

/// Tamanho do ícone na tela.
const LOGO_SIZE: f32 = 88.0;

/// O ícone do app (o mesmo do `.desktop`), colorido: vai por `img()`,
/// porque `svg()` pinta numa cor só. O GPUI rasteriza o SVG no tamanho
/// declarado nele (1024) e encolhe na GPU, o que serrilhava as bordas
/// (dono, 2026-12-16): aqui ele declara o tamanho em que aparece.
static LOGO: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| logo(LOGO_SIZE));

/// O ícone do app em `size` px (o Sobre e a boas-vindas).
#[must_use]
pub fn logo(size: f32) -> Arc<Image> {
    let svg = include_str!(
        "../../../../../assets/linux/icons/hicolor/scalable/apps/dev.exodus.Exodus.svg"
    );
    let size = format!(r#"width="{size}" height="{size}""#);
    let svg = svg.replacen(r#"width="1024" height="1024""#, &size, 1);
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

/// Logo, nome e versão no meio, como o Sobre do Mac.
fn hero(version: String) -> impl IntoElement {
    div()
        .pt(px(8.0))
        .pb(px(10.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .child(img(LOGO.clone()).size(px(LOGO_SIZE)))
        .child(
            div()
                .text_size(px(22.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Exodus"), // no-i18n: nome do app
        )
        .child(dim(version))
        .child(dim(t!("settings.about.tagline")))
}

/// Repositório (do `Cargo.toml`).
const REPO: &str = env!("CARGO_PKG_REPOSITORY");

impl SettingsWindow {
    pub(super) fn about_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let version = update_check::CURRENT;
        let line = match option_env!("EXODUS_COMMIT") {
            Some(commit) => t!(
                "settings.about.version_line",
                version = version,
                commit = commit
            ),
            None => t!("settings.about.version_dev", version = version),
        };
        let open = small_button(
            "open-repo",
            t!("settings.about.open"),
            Box::new(cx.listener(|_, _: &ClickEvent, _, cx| cx.open_url(REPO))),
        );
        div()
            .flex()
            .flex_col()
            .child(hero(line))
            .child(card(vec![
                self.update_row(cx),
                row(
                    t!("settings.about.license"),
                    None,
                    dim("MIT").into_any_element(),
                ),
                row(t!("settings.about.code"), Some(REPO.to_owned()), open),
            ]))
            .into_any_element()
    }

    /// Pergunta ao GitHub (uma checagem por vez).
    pub(super) fn check_update(&mut self, cx: &mut Context<Self>) {
        if self.update == UpdateState::Checking {
            return;
        }
        self.update = UpdateState::Checking;
        let found = cx.background_spawn(async { update_check::check() });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |w, cx| {
                w.update = UpdateState::Done(found);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Atualizações: o que a checagem achou e o botão (Verificar ou
    /// Atualizar).
    fn update_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let status = match &self.update {
            UpdateState::Idle => None,
            UpdateState::Checking => Some(t!("settings.about.checking").to_owned()),
            UpdateState::Done(Check::UpToDate) => Some(t!("settings.about.up_to_date").to_owned()),
            UpdateState::Done(Check::Failed) => Some(t!("settings.about.check_failed").to_owned()),
            UpdateState::Done(Check::Newer(r)) => {
                Some(t!("settings.about.available", version = r.version))
            }
        };
        let control = match &self.update {
            UpdateState::Done(Check::Newer(r)) => {
                let r = r.clone();
                primary_button(
                    "install-update",
                    t!("update.install"),
                    Box::new(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(InstallUpdate(r.clone()));
                    })),
                )
            }
            UpdateState::Checking => dim(t!("settings.about.checking")).into_any_element(),
            _ => small_button(
                "check-update",
                t!("settings.about.check"),
                Box::new(cx.listener(|w, _: &ClickEvent, _, cx| w.check_update(cx))),
            ),
        };
        row(t!("settings.about.updates"), status, control)
    }
}
