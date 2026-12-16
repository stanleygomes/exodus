//! Estado da lista de notas do lado do app, sem GPUI: a lista (ordenada
//! por modificação, filtrada pela busca), criar, apagar e a reação ao que
//! muda no disco. Editar a nota é do editor de sempre, no cartão ao lado
//! dos terminais; aqui só se lê a pasta.
//!
//! Nada que varra a pasta roda na thread da UI: ler a lista inteira (ou
//! buscar) é um [`ListJob`] que a vista roda em `background_spawn` e
//! devolve com [`NotesState::apply_list`] (resposta velha é descartada
//! pela geração). Uma nota que mudou (o autosave da aba) atualiza só a
//! entrada dela: um `stat` e o começo do arquivo.

use std::path::{Path, PathBuf};

use exodus_core::notes::{NoteError, NoteStore, NoteSummary};

/// Ler a lista (ou buscar) fora da thread da UI: [`Self::run`] numa
/// thread de fundo, o resultado em [`NotesState::apply_list`].
#[derive(Debug)]
pub struct ListJob {
    store: NoteStore,
    query: String,
    generation: u64,
}

impl ListJob {
    /// Lê a pasta (bloqueia).
    #[must_use]
    pub fn run(self) -> Listed {
        let notes = if self.query.trim().is_empty() {
            self.store.list()
        } else {
            self.store.search(&self.query)
        };
        Listed {
            generation: self.generation,
            notes,
        }
    }
}

/// O resultado de um [`ListJob`].
#[derive(Debug)]
pub struct Listed {
    generation: u64,
    notes: Result<Vec<NoteSummary>, NoteError>,
}

/// A lista de notas e a busca.
pub struct NotesState {
    store: NoteStore,
    notes: Vec<NoteSummary>,
    query: String,
    generation: u64,
}

impl NotesState {
    /// Abre a pasta (cria se faltar), com a lista vazia: leia-a com
    /// [`Self::list_job`] fora da thread da UI.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, NoteError> {
        Ok(Self {
            store: NoteStore::new(root)?,
            notes: Vec::new(),
            query: String::new(),
            generation: 0,
        })
    }

    /// Um pedido de leitura da lista com a busca atual; os anteriores
    /// ficam velhos.
    pub fn list_job(&mut self) -> ListJob {
        self.generation += 1;
        ListJob {
            store: self.store.clone(),
            query: self.query.clone(),
            generation: self.generation,
        }
    }

    /// Põe a lista lida; `false` se era de um pedido velho (descartada).
    pub fn apply_list(&mut self, listed: Listed) -> Result<bool, NoteError> {
        if listed.generation != self.generation {
            return Ok(false);
        }
        self.notes = listed.notes?;
        Ok(true)
    }

    /// Notas visíveis: as mais recentes primeiro; com busca, as que batem
    /// (título antes do conteúdo).
    #[must_use]
    pub fn notes(&self) -> &[NoteSummary] {
        &self.notes
    }

    /// Texto da busca.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Troca a busca; devolve a leitura da lista para rodar no fundo.
    pub fn set_query(&mut self, query: &str) -> ListJob {
        query.clone_into(&mut self.query);
        self.list_job()
    }

    /// O arquivo da nota `id`.
    pub fn path(&self, id: &str) -> Result<PathBuf, NoteError> {
        self.store.path(id)
    }

    /// Cria uma nota vazia (o nome do arquivo sai de `stem`, numerado se
    /// já existe) e a põe na lista; devolve o caminho.
    pub fn create(&mut self, stem: &str) -> Result<PathBuf, NoteError> {
        let id = self.store.create_blank(stem)?;
        self.upsert(&id)?;
        self.store.path(&id)
    }

    /// Manda para a lixeira (`.trash/`); devolve o caminho que era dela.
    pub fn delete(&mut self, id: &str) -> Result<PathBuf, NoteError> {
        let path = self.store.path(id)?;
        self.store.delete(id)?;
        self.notes.retain(|n| n.id != id);
        Ok(path)
    }

    /// Algo mudou na pasta (`paths`, do vigia; vazio = não se sabe o
    /// quê). As notas que o vigia nomeou são atualizadas na hora (só a
    /// entrada delas); sem nomes, devolve a releitura da lista para rodar
    /// no fundo. Temporários e a `.trash/` (começam com ponto) não contam.
    pub fn on_disk_change(&mut self, paths: &[PathBuf]) -> Option<ListJob> {
        if paths.is_empty() {
            return Some(self.list_job());
        }
        let ids: Vec<String> = paths.iter().filter_map(|p| note_id(p)).collect();
        for id in ids {
            if self.upsert(&id).is_err() {
                // Sumiu (apagada ou renomeada fora).
                self.notes.retain(|n| n.id != id);
            }
        }
        None
    }

    /// Atualiza só a entrada de `id`: um `stat` e o começo do arquivo,
    /// sem varrer a pasta.
    fn upsert(&mut self, id: &str) -> Result<(), NoteError> {
        let summary = self.store.summary(id)?;
        let old = self.notes.iter().position(|n| n.id == id);
        if let Some(i) = old {
            self.notes.remove(i);
        }
        if !self.query.trim().is_empty() {
            if self.matches(&summary) {
                self.notes.insert(old.unwrap_or(0), summary);
            }
            return Ok(());
        }
        let at = self
            .notes
            .iter()
            .position(|n| n.modified <= summary.modified)
            .unwrap_or(self.notes.len());
        self.notes.insert(at, summary);
        Ok(())
    }

    /// A nota bate com a busca (título ou conteúdo, todas as palavras).
    fn matches(&self, note: &NoteSummary) -> bool {
        let body = self.store.read(&note.id).unwrap_or_default().to_lowercase();
        let title = note.title.to_lowercase();
        self.query
            .split_whitespace()
            .map(str::to_lowercase)
            .all(|w| title.contains(&w) || body.contains(&w))
    }
}

/// O ID de um `.md` visível: o que pode ser nota (temporários e a
/// `.trash/` começam com ponto).
fn note_id(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let id = name.strip_suffix(".md")?;
    (!id.starts_with('.')).then(|| id.to_owned())
}
