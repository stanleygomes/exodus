//! Comparar o arquivo do editor com outro arquivo ou com um texto (a área
//! de transferência), sem git no meio (dono, 2026-12-19: o diff das dev
//! tools do Solomon, dentro do fluxo). O lado novo é o texto atual do
//! editor (mudança não salva conta); o diff abre na mesma tela do "Ver
//! mudanças", só leitura. A leitura do git também passa por aqui, para
//! os dois chegarem iguais à tela.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use exodus_core::git::{CompareSide, FileDiff, LocalRunner, Repo, compare};

use super::changes;
use super::lang::Lang;
use super::syntax::SyntaxTheme;
use crate::git_panel::diff_model::DiffSource;
use crate::text_edit::highlight::Span;

/// Com o que comparar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareWith {
    /// Outro arquivo (lido de novo a cada recarga).
    File(PathBuf),
    /// Um texto fixo (o que estava na área de transferência).
    Text(Arc<str>),
}

impl CompareWith {
    /// O nome do outro lado no cabeçalho do diff.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::File(p) => p.file_name().map_or_else(
                || p.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            ),
            Self::Text(_) => t!("editor.diff.clipboard").to_owned(),
        }
    }
}

/// O diff pronto para a tela.
pub(super) struct Ready {
    pub(super) file: FileDiff,
    pub(super) source: DiffSource,
    /// O repositório (só no diff do git: stage e descartar).
    pub(super) repo: Option<Repo>,
    /// Há staged e não staged.
    pub(super) both: bool,
    pub(super) old_spans: Vec<Vec<Span>>,
    pub(super) new_spans: Vec<Vec<Span>>,
}

/// O que a leitura de fundo devolve.
pub(super) enum Loaded {
    /// Há diferença.
    Ready(Box<Ready>),
    /// Nada mudou (no git) ou os dois lados são iguais (comparar).
    Same,
    /// Não deu para comparar (o motivo vai para o aviso da aba).
    Failed(String),
}

/// Lê o diff que `want` pede (bloqueia: rode fora da thread da janela).
/// `current` é o texto do editor; `None` lê o arquivo do disco.
pub(super) fn load(
    path: &Path,
    want: DiffSource,
    current: Option<String>,
    (lang, theme): (Option<Lang>, &SyntaxTheme),
) -> Loaded {
    let found = match &want {
        DiffSource::Compare(with) => compare_with(path, with, current),
        _ => from_git(path, want),
    };
    match found {
        Ok(Some((mut ready, old, new))) => {
            ready.old_spans = changes::side_spans(lang, theme, &old);
            ready.new_spans = changes::side_spans(lang, theme, &new);
            Loaded::Ready(Box::new(ready))
        }
        Ok(None) => Loaded::Same,
        Err(e) => Loaded::Failed(e),
    }
}

type Found = Result<Option<(Ready, String, String)>, String>;

fn ready(file: FileDiff, source: DiffSource, repo: Option<Repo>, both: bool) -> Ready {
    Ready {
        file,
        source,
        repo,
        both,
        old_spans: Vec::new(),
        new_spans: Vec::new(),
    }
}

fn from_git(path: &Path, want: DiffSource) -> Found {
    let Some(ch) = changes::load(path, want) else {
        return Ok(None);
    };
    let Some(diff) = ch.diff else {
        return Ok(None);
    };
    let new = ch.new_text.unwrap_or_else(|| {
        std::fs::read_to_string(path).unwrap_or_else(|_| changes::side_from_hunks(&diff, true))
    });
    let old = ch
        .old_text
        .unwrap_or_else(|| changes::side_from_hunks(&diff, false));
    Ok(Some((
        ready(diff, ch.source, Some(ch.repo), ch.both),
        old,
        new,
    )))
}

fn compare_with(path: &Path, with: &CompareWith, current: Option<String>) -> Found {
    let new = match current {
        Some(t) => t,
        None => std::fs::read_to_string(path).map_err(|e| e.to_string())?,
    };
    let old = match with {
        CompareWith::File(p) => std::fs::read_to_string(p)
            .map_err(|e| t!("editor.diff.unreadable", name = with.label(), reason = e))?,
        CompareWith::Text(t) => t.to_string(),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (a, b) = (
        CompareSide {
            name: &name,
            bytes: old.as_bytes(),
        },
        CompareSide {
            name: &name,
            bytes: new.as_bytes(),
        },
    );
    let diff = compare(&LocalRunner::new(), a, b)
        .map_err(|e| crate::git_panel::human::explain(&e).title)?;
    let source = DiffSource::Compare(with.clone());
    Ok(diff.map(|d| (ready(d, source, None, false), old, new)))
}
