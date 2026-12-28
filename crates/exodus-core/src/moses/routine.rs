//! As rotinas do Moses: um `routines/<id>.toml` cada, escrito pela CLI
//! (`exodus moses routine …`), que é quem o agente usa. O painel só lê.
//!
//! ```toml
//! name = "Resumo da manhã"
//! cron = "0 9 * * 1-5"      # ou: at = "2026-12-29 09:00"
//! prompt = "Resuma o que mudou em ~/projetos desde ontem."
//! enabled = true
//! ```

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use super::MosesError;
use super::cron::{Cron, When};

/// Uma rotina.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routine {
    /// O nome do arquivo, sem `.toml` (`resumo-da-manha`).
    pub id: String,
    /// Como a pessoa chama.
    pub name: String,
    /// Quando roda.
    pub when: When,
    /// O que o agente faz.
    pub prompt: String,
    /// Desligada não tem timer.
    pub enabled: bool,
}

impl Routine {
    /// Lê o texto de um arquivo.
    ///
    /// # Errors
    /// TOML quebrado, campo que falta ou quando que não vale.
    pub fn parse(id: &str, text: &str) -> Result<Self, MosesError> {
        let bad = |why: &str| MosesError::BadRoutine(id.to_owned(), why.to_owned());
        let doc: DocumentMut = text.parse().map_err(|_| bad("toml"))?;
        let get = |key: &str| doc.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        let when = match (get("cron"), get("at")) {
            (Some(c), None) => When::Cron(Cron::parse(&c)?),
            (None, Some(at)) => When::once(&at)?,
            _ => return Err(bad("cron or at")),
        };
        Ok(Self {
            id: id.to_owned(),
            name: get("name").unwrap_or_else(|| id.to_owned()),
            when,
            prompt: get("prompt").ok_or_else(|| bad("prompt"))?,
            enabled: doc
                .get("enabled")
                .and_then(toml_edit::Item::as_bool)
                .unwrap_or(true),
        })
    }

    /// O texto do arquivo.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut doc = DocumentMut::new();
        doc["name"] = value(&self.name);
        match &self.when {
            When::Cron(c) => doc["cron"] = value(c.text()),
            When::Once(at) => doc["at"] = value(at),
        }
        doc["prompt"] = value(&self.prompt);
        doc["enabled"] = value(self.enabled);
        doc.to_string()
    }
}

/// A pasta das rotinas.
#[derive(Debug, Clone)]
pub struct RoutineStore {
    dir: PathBuf,
}

/// O que a pasta tem: as que leram e as que não.
#[derive(Debug, Default)]
pub struct Listing {
    /// Em ordem de nome.
    pub routines: Vec<Routine>,
    /// Arquivo e por que não leu.
    pub broken: Vec<(String, MosesError)>,
}

impl RoutineStore {
    /// Sobre `dir` (`moses/routines`).
    #[must_use]
    pub const fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.toml"))
    }

    /// Todas (pasta que não existe = nenhuma).
    #[must_use]
    pub fn list(&self) -> Listing {
        let mut out = Listing::default();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return out;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let Some(id) = toml_id(&path) else { continue };
            match std::fs::read_to_string(&path)
                .map_err(|e| MosesError::io(&path, e))
                .and_then(|t| Routine::parse(&id, &t))
            {
                Ok(r) => out.routines.push(r),
                Err(e) => out.broken.push((id, e)),
            }
        }
        out.routines.sort_by_key(|r| r.name.to_lowercase());
        out
    }

    /// Uma.
    ///
    /// # Errors
    /// Quando não existe ou não lê.
    pub fn get(&self, id: &str) -> Result<Routine, MosesError> {
        let path = self.path(id);
        let text = std::fs::read_to_string(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => MosesError::NoRoutine(id.to_owned()),
            _ => MosesError::io(&path, e),
        })?;
        Routine::parse(id, &text)
    }

    /// Grava (cria ou troca).
    ///
    /// # Errors
    /// Quando não grava.
    pub fn save(&self, routine: &Routine) -> Result<(), MosesError> {
        let path = self.path(&routine.id);
        crate::config::write_atomic(&path, &routine.to_toml())
            .map_err(|e| MosesError::io(&path, std::io::Error::other(e)))
    }

    /// Apaga.
    ///
    /// # Errors
    /// Quando não existe ou não apaga.
    pub fn remove(&self, id: &str) -> Result<(), MosesError> {
        let path = self.path(id);
        std::fs::remove_file(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => MosesError::NoRoutine(id.to_owned()),
            _ => MosesError::io(&path, e),
        })
    }

    /// Um id livre a partir do nome (`Resumo da manhã` → `resumo-da-manha`).
    #[must_use]
    pub fn fresh_id(&self, name: &str) -> String {
        let base = slug(name);
        let base = if base.is_empty() {
            "routine".to_owned()
        } else {
            base
        };
        let mut id = base.clone();
        let mut n = 2;
        while self.path(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }
}

fn toml_id(path: &Path) -> Option<String> {
    (path.extension()? == "toml").then(|| path.file_stem()?.to_str().map(str::to_owned))?
}

/// Só `a-z0-9-`, sem acento (o id vira nome de unidade do systemd).
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = unaccent(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(48).collect()
}

fn unaccent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

/// Um id que pode virar nome de arquivo e de unidade?
#[must_use]
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
