//! As colunas da lista quando o painel está largo (maximizado ou
//! esticado), como a lista do Finder: data de modificação, tamanho e
//! tipo. Estreito, fica só o nome. O texto das células é daqui, sem GPUI.

use std::path::Path;
use std::time::UNIX_EPOCH;

use gpui::{IntoElement, ParentElement, SharedString, Styled, div, px};

use super::kind::{self, Kind};
use crate::app::theme::{self, BORDER, TEXT_DIM};

/// A partir desta largura a lista ganha as colunas.
pub const WIDE: f32 = 560.0;
/// Larguras das colunas: data, tamanho, tipo.
const DATE_W: f32 = 128.0;
const SIZE_W: f32 = 72.0;
const KIND_W: f32 = 96.0;

/// Tamanho e data de um caminho (para as colunas).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meta {
    /// Bytes (só arquivo).
    pub size: Option<u64>,
    /// Modificado, em segundos Unix.
    pub modified: Option<i64>,
}

impl Meta {
    /// Lê do disco (segue link, como a árvore).
    #[must_use]
    pub fn of(path: &Path) -> Self {
        std::fs::metadata(path).map_or_else(|_| Self::default(), |m| Self::from_fs(&m))
    }

    /// Do `metadata` já lido.
    #[must_use]
    pub fn from_fs(m: &std::fs::Metadata) -> Self {
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok());
        Self {
            size: m.is_file().then_some(m.len()),
            modified,
        }
    }
}

/// O tamanho como o Finder escreve (base 1000).
#[must_use]
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"]; // no-i18n: unidades
    if bytes < 1000 {
        return format!("{bytes} B"); // no-i18n: unidade
    }
    let mut v = bytes as f64 / 1000.0;
    let mut unit = 0;
    while v >= 1000.0 && unit < UNITS.len() - 1 {
        v /= 1000.0;
        unit += 1;
    }
    if v < 10.0 {
        format!("{v:.1} {}", UNITS[unit])
    } else {
        format!("{v:.0} {}", UNITS[unit])
    }
}

/// O tipo: "Pasta", "Imagem" ou a extensão em maiúsculas.
#[must_use]
pub fn kind_text(path: &Path, dir: bool) -> String {
    match kind::of(path, dir) {
        Kind::Folder => t!("files.col.folder").to_owned(),
        Kind::Image => t!("files.col.image").to_owned(),
        _ => path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| t!("files.col.document").to_owned()),
    }
}

fn cell(w: f32, text: String) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(w))
        .pl(px(8.0))
        .truncate()
        .child(SharedString::from(text))
}

/// As três células de uma linha.
pub fn cells(path: &Path, dir: bool, meta: Meta) -> impl IntoElement {
    let date = meta
        .modified
        .and_then(crate::git_panel::history::local_time)
        .unwrap_or_default();
    let size = meta.size.map(size_text).unwrap_or_else(|| "—".to_owned()); // no-i18n: glifo
    div()
        .flex_none()
        .flex()
        .text_size(px(12.0))
        .opacity(0.7)
        .child(cell(DATE_W, date))
        .child(cell(SIZE_W, size))
        .child(cell(KIND_W, kind_text(path, dir)))
}

impl super::FilesView {
    /// Mede a largura da lista a cada quadro; passou de [`WIDE`] (ou
    /// voltou), redesenha com ou sem as colunas.
    pub(super) fn width_probe(&self, cx: &mut gpui::Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let wide = self.wide;
        gpui::canvas(
            move |bounds, _, app| {
                let now = f32::from(bounds.size.width) >= WIDE;
                if now != wide {
                    app.defer(move |app| {
                        let _ = view.update(app, |v, cx| {
                            v.wide = now;
                            cx.notify();
                        });
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}

/// O cabeçalho das colunas, em cima da lista.
pub fn header() -> impl IntoElement {
    let title = |w: Option<f32>, text: &'static str| {
        let d = div().pl(px(8.0)).truncate().child(text);
        match w {
            Some(w) => d.flex_none().w(px(w)),
            None => d.flex_1().min_w_0().pl(px(44.0)),
        }
    };
    div()
        .flex_none()
        .h(px(24.0))
        .mx(px(6.0))
        .pr(px(8.0))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(theme::color(BORDER))
        .text_size(px(11.5))
        .text_color(theme::color(TEXT_DIM))
        .child(title(None, t!("files.col.name")))
        .child(title(Some(DATE_W), t!("files.col.modified")))
        .child(title(Some(SIZE_W), t!("files.col.size")))
        .child(title(Some(KIND_W), t!("files.col.kind")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamanho_como_o_finder() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(999), "999 B");
        assert_eq!(size_text(1_500), "1.5 KB");
        assert_eq!(size_text(42_000), "42 KB");
        assert_eq!(size_text(3_200_000), "3.2 MB");
        assert_eq!(size_text(7_000_000_000), "7.0 GB");
    }

    #[test]
    fn tipo_pela_extensao() {
        assert_eq!(kind_text(Path::new("a/main.rs"), false), "RS");
        assert_eq!(
            kind_text(Path::new("LICENSE"), false),
            t!("files.col.document")
        );
        assert_eq!(kind_text(Path::new("src"), true), t!("files.col.folder"));
        assert_eq!(kind_text(Path::new("a.PNG"), false), t!("files.col.image"));
    }

    #[test]
    fn meta_do_disco() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a");
        std::fs::write(&f, "1234").unwrap();
        let m = Meta::of(&f);
        assert_eq!(m.size, Some(4));
        assert!(
            m.modified
                .is_some_and(|t| (crate::git_panel::history::now() - t).abs() < 60)
        );
        assert_eq!(Meta::of(d.path()).size, None);
    }
}
