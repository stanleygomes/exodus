//! Validação de um arquivo de tema (`exodus theme check|install`): o que o
//! leitor de [`super::TermTheme::parse_ghostty`] ignoraria calado vira
//! erro (cor que não lê, sem fundo ou texto, nome de embutido) e o que lê
//! mal vira aviso (contraste baixo, chave `exodus-*` desconhecida, paleta
//! incompleta). Quem decide é o código de cada problema; a mensagem sai do
//! catálogo na CLI.

use serde_json::{Value, json};

use super::{Catalog, TermTheme, to_u32};
use crate::app::theme::chrome::Chrome;
use crate::app::theme::contrast;

/// Contraste mínimo do texto sobre o fundo (o dos embutidos).
pub const MIN_TEXT: f32 = 7.0;
/// Contraste mínimo de cor da paleta e texto secundário (WCAG AA).
pub const MIN_COLOR: f32 = 4.5;

/// Um problema do arquivo.
#[derive(Debug, Clone, PartialEq)]
pub enum Issue {
    /// Falta `background` ou `foreground`.
    Missing(&'static str),
    /// Chave conhecida com valor que não lê (linha desde 1).
    BadValue {
        /// A linha.
        line: usize,
        /// A chave.
        key: String,
    },
    /// O nome é de um tema embutido (o embutido ganharia).
    BuiltinName,
    /// Nome vazio, com `/` ou começando com `.`.
    BadName,
    /// Contraste abaixo do mínimo.
    LowContrast {
        /// O que sobre o quê (`foreground/background`, `palette 3`…).
        what: String,
        /// A razão medida.
        ratio: f32,
        /// O mínimo.
        min: f32,
    },
    /// Chave `exodus-*` que a casca não conhece.
    UnknownKey {
        /// A linha.
        line: usize,
        /// A chave.
        key: String,
    },
    /// A paleta não define as 16 cores ANSI (as que faltam ficam as do
    /// motor).
    Palette(usize),
}

impl Issue {
    /// Erro (o tema não entra) ou aviso.
    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(
            self,
            Self::Missing(_) | Self::BadValue { .. } | Self::BuiltinName | Self::BadName
        )
    }

    /// O problema em JSON, com `code`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Missing(key) => json!({ "code": "missing", "key": key }),
            Self::BadValue { line, key } => {
                json!({ "code": "bad_value", "line": line, "key": key })
            }
            Self::BuiltinName => json!({ "code": "builtin_name" }),
            Self::BadName => json!({ "code": "bad_name" }),
            Self::LowContrast { what, ratio, min } => json!({
                "code": "low_contrast",
                "what": what,
                "ratio": (f64::from(*ratio) * 100.0).round() / 100.0,
                "min": min,
            }),
            Self::UnknownKey { line, key } => {
                json!({ "code": "unknown_key", "line": line, "key": key })
            }
            Self::Palette(n) => json!({ "code": "palette", "defined": n }),
        }
    }
}

/// O resultado da validação.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// O nome checado.
    pub name: String,
    /// O tema lido (`None` = nem é tema).
    pub theme: Option<TermTheme>,
    /// Erros e avisos, na ordem do arquivo.
    pub issues: Vec<Issue>,
}

impl Report {
    /// Sem erros: pode instalar.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.theme.is_some() && !self.issues.iter().any(Issue::is_error)
    }

    /// `{name, dark, ok, errors, warnings}`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let pick = |err: bool| -> Vec<Value> {
            self.issues
                .iter()
                .filter(|i| i.is_error() == err)
                .map(Issue::to_json)
                .collect()
        };
        json!({
            "name": self.name,
            "dark": self.theme.as_ref().map(TermTheme::is_dark),
            "ok": self.ok(),
            "errors": pick(true),
            "warnings": pick(false),
        })
    }
}

/// Valida `text` como o tema `name`.
#[must_use]
pub fn check(name: &str, text: &str) -> Report {
    let mut issues = name_issues(name);
    issues.extend(line_issues(text));
    let theme = TermTheme::parse_ghostty(name, text);
    for key in ["background", "foreground"] {
        if !has_key(text, key) {
            issues.push(Issue::Missing(key));
        }
    }
    if let Some(t) = &theme {
        issues.extend(color_issues(t));
    }
    Report {
        name: name.to_owned(),
        theme,
        issues,
    }
}

fn name_issues(name: &str) -> Vec<Issue> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed != name || name.starts_with('.') || name.contains('/') {
        return vec![Issue::BadName];
    }
    let builtin = Catalog::default().all().iter().any(|t| t.name == name);
    if builtin {
        vec![Issue::BuiltinName]
    } else {
        Vec::new()
    }
}

fn has_key(text: &str, key: &str) -> bool {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .any(|(k, _)| k.trim() == key)
}

/// Valores que não leem e chaves `exodus-*` desconhecidas.
fn line_issues(text: &str) -> Vec<Issue> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line_text = line.trim();
        if line_text.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line_text.split_once('=') else {
            continue;
        };
        let (key, value, line) = (key.trim(), value.trim(), i + 1);
        let reads = match key {
            "foreground" | "background" | "cursor-color" => {
                crate::connection::parse_hex(value).is_some()
            }
            "palette" => crate::connection::parse_palette_entry(value).is_some(),
            k if k.starts_with("exodus-") => {
                if !Chrome::default().set(k, 0) {
                    out.push(Issue::UnknownKey {
                        line,
                        key: k.to_owned(),
                    });
                    continue;
                }
                crate::connection::parse_hex(value).is_some()
            }
            _ => true,
        };
        if !reads {
            out.push(Issue::BadValue {
                line,
                key: key.to_owned(),
            });
        }
    }
    out
}

/// Contraste do texto, das cores 1–6 e da casca; paleta incompleta.
fn color_issues(t: &TermTheme) -> Vec<Issue> {
    let bg = to_u32(t.background);
    let mut pairs = vec![(
        "foreground/background".to_owned(),
        to_u32(t.foreground),
        bg,
        MIN_TEXT,
    )];
    for i in 1..=6 {
        if let Some(c) = t.color(i) {
            let what = format!("palette {i}/background"); // no-i18n: código do aviso
            pairs.push((what, to_u32(c), bg, MIN_COLOR));
        }
    }
    let c = &t.chrome;
    for (bg_name, under) in [
        ("sidebar", c.sidebar),
        ("selected", c.selected),
        ("card", c.card),
    ] {
        let Some(under) = under else { continue };
        for (fg_name, over, min) in [
            ("text", c.text, MIN_TEXT),
            ("text-dim", c.text_dim, MIN_COLOR),
        ] {
            if let Some(over) = over {
                pairs.push((
                    format!("exodus-{fg_name}/exodus-{bg_name}"),
                    over,
                    under,
                    min,
                ));
            }
        }
    }
    let mut out: Vec<Issue> = pairs
        .into_iter()
        .filter_map(|(what, a, b, min)| {
            let ratio = contrast(a, b);
            (ratio < min).then_some(Issue::LowContrast { what, ratio, min })
        })
        .collect();
    let defined = (0..16).filter(|i| t.color(*i).is_some()).count();
    if defined < 16 {
        out.push(Issue::Palette(defined));
    }
    out
}

/// O tema no formato do arquivo (testes dos embutidos: passam no
/// `check` como um importado passaria).
#[cfg(test)]
pub fn theme_file(t: &TermTheme) -> String {
    let hex = |c: u32| format!("#{c:06x}");
    let mut text = format!(
        "background = {}\nforeground = {}\n",
        hex(to_u32(t.background)),
        hex(to_u32(t.foreground))
    );
    for (i, c) in &t.palette {
        text.push_str(&format!("palette = {i}={}\n", hex(to_u32(*c))));
    }
    let c = t.chrome;
    for (k, v) in [
        ("sidebar", c.sidebar),
        ("card", c.card),
        ("selected", c.selected),
        ("text", c.text),
        ("text-dim", c.text_dim),
        ("accent", c.accent),
    ] {
        if let Some(v) = v {
            text.push_str(&format!("exodus-{k} = {}\n", hex(v)));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "background = #282a36\nforeground = #f8f8f2\n";

    fn codes(r: &Report) -> Vec<String> {
        r.issues
            .iter()
            .map(|i| i.to_json()["code"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn tema_bom_so_avisa_da_paleta() {
        let r = check("Bom", GOOD);
        assert!(r.ok());
        assert_eq!(codes(&r), ["palette"]);
        assert_eq!(r.to_json()["dark"], true);
    }

    #[test]
    fn erros_que_o_leitor_ignoraria() {
        let r = check(
            "x",
            "background = #12345\nforeground = #ffffff\npalette = 99\n",
        );
        assert!(!r.ok());
        let bad: Vec<usize> = r
            .issues
            .iter()
            .filter_map(|i| match i {
                Issue::BadValue { line, .. } => Some(*line),
                _ => None,
            })
            .collect();
        assert_eq!(bad, [1, 3]);
        assert!(!r.issues.contains(&Issue::Missing("background")));
        let r = check("x", "foreground = #ffffff\n");
        assert!(r.issues.contains(&Issue::Missing("background")));
        assert!(!r.ok());
        assert!(
            check("Exodus Dark", GOOD)
                .issues
                .contains(&Issue::BuiltinName)
        );
        for name in ["", ".oculto", "a/b", " a"] {
            assert!(
                check(name, GOOD).issues.contains(&Issue::BadName),
                "{name:?}"
            );
        }
        assert!(!check("x", "font-size = 12\n").ok());
    }

    #[test]
    fn avisa_contraste_e_chave_desconhecida() {
        let text = "background = #000000\nforeground = #333333\npalette = 1=#111111\n\
                    exodus-sidebr = #000000\nexodus-sidebar = #ffffff\nexodus-text = #eeeeee\n";
        let r = check("x", text);
        assert!(r.ok(), "aviso não é erro");
        let whats: Vec<&str> = r
            .issues
            .iter()
            .filter_map(|i| match i {
                Issue::LowContrast { what, .. } => Some(what.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            whats,
            [
                "foreground/background",
                "palette 1/background",
                "exodus-text/exodus-sidebar"
            ]
        );
        assert!(r.issues.contains(&Issue::UnknownKey {
            line: 4,
            key: "exodus-sidebr".into()
        }));
    }
}
