//! Estado das notas do lado do app, sem GPUI: a lista (ordenada por
//! modificação, filtrada pela busca), a nota aberta com autosave
//! (`exodus_core::notes::NoteSession`) e a reação ao que muda no disco.
//! A vista (`view.rs`) só desenha e repassa eventos; os testes passam por
//! aqui.
//!
//! Nada que varra a pasta roda na thread da UI: ler a lista inteira (ou
//! buscar) é um [`ListJob`] que a vista roda em `background_spawn` e
//! devolve com [`NotesState::apply_list`] (resposta velha é descartada
//! pela geração). O que o próprio app muda (salvar, criar, renomear,
//! apagar) atualiza só a entrada da nota, e o eco disso no vigia não
//! relê a lista.

use std::path::{Path, PathBuf};

use exodus_core::notes::{
    Clock, External, NoteError, NoteSession, NoteStore, NoteSummary, Resolution, SaveOutcome,
};

/// O que mudou na nota aberta depois de uma mudança no disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskChange {
    /// Nada para a nota aberta (ou nenhuma aberta).
    None,
    /// Recarregou (não havia edição local): o editor mostra este texto.
    Reloaded(String),
    /// Mudou no disco com edição local: perguntar qual fica.
    Conflict,
    /// O arquivo sumiu (apagado ou renomeado fora): a nota fechou.
    Removed,
}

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

/// As notas: lista, busca e a nota aberta.
pub struct NotesState<C: Clock + Clone> {
    store: NoteStore,
    clock: C,
    notes: Vec<NoteSummary>,
    query: String,
    session: Option<NoteSession<C>>,
    generation: u64,
}

impl<C: Clock + Clone> NotesState<C> {
    /// Abre a pasta (cria se faltar), com a lista vazia: leia-a com
    /// [`Self::list_job`] fora da thread da UI.
    pub fn open(root: impl Into<PathBuf>, clock: C) -> Result<Self, NoteError> {
        Ok(Self {
            store: NoteStore::new(root)?,
            clock,
            notes: Vec::new(),
            query: String::new(),
            session: None,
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

    /// Relê a lista agora, bloqueando (testes; a vista usa o job).
    pub fn refresh(&mut self) -> Result<(), NoteError> {
        let job = self.list_job();
        self.apply_list(job.run()).map(|_| ())
    }

    /// Atualiza só a entrada de `id` (depois de salvar, criar ou
    /// renomear): um `stat` e o começo do arquivo, sem varrer a pasta.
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
        let body = match self.session.as_ref().filter(|s| s.id() == note.id) {
            Some(s) => s.content().to_lowercase(),
            None => self.store.read(&note.id).unwrap_or_default().to_lowercase(),
        };
        let title = note.title.to_lowercase();
        self.query
            .split_whitespace()
            .map(str::to_lowercase)
            .all(|w| title.contains(&w) || body.contains(&w))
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

    /// A nota aberta.
    #[must_use]
    pub fn current(&self) -> Option<&NoteSession<C>> {
        self.session.as_ref()
    }

    /// ID da nota aberta.
    #[must_use]
    pub fn current_id(&self) -> Option<&str> {
        self.session.as_ref().map(NoteSession::id)
    }

    /// Abre a nota `id` (salva a anterior antes); devolve o texto dela.
    pub fn select(&mut self, id: &str) -> Result<String, NoteError> {
        if self.current_id() == Some(id)
            && let Some(s) = &self.session
        {
            return Ok(s.content().to_owned());
        }
        self.settle()?;
        let session = NoteSession::open(self.store.clone(), id, self.clock.clone())?;
        let text = session.content().to_owned();
        self.session = Some(session);
        Ok(text)
    }

    /// Fecha a nota aberta (salva antes).
    pub fn close(&mut self) -> Result<(), NoteError> {
        self.settle()?;
        self.session = None;
        Ok(())
    }

    /// Salva a aberta; com conflito sem resolver, recusa (`Conflict`) e a
    /// mantém aberta: trocar de nota não pode perder a edição local.
    fn settle(&mut self) -> Result<(), NoteError> {
        match self.flush()? {
            SaveOutcome::Conflict => Err(NoteError::Conflict),
            _ => Ok(()),
        }
    }

    /// Fim do app: salva; com conflito sem resolver, guarda a edição local
    /// numa nota nova "<id> (conflito)" em vez de perdê-la.
    pub fn shutdown(&mut self) {
        let outcome = self.flush();
        let Some(session) = self.session.take() else {
            return;
        };
        match outcome {
            Ok(SaveOutcome::Conflict) => self.rescue(&session),
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "nota não salvou ao fechar"),
        }
    }

    /// Guarda a edição local de uma nota em conflito numa nota nova.
    fn rescue(&self, session: &NoteSession<C>) {
        let title = t!("notes.conflict_title", name = session.id());
        let rescued = self
            .store
            .create(&title)
            .and_then(|n| self.store.write(&n.id, session.content()));
        if let Err(e) = rescued {
            tracing::warn!(error = %e, "nota em conflito não foi guardada");
        }
    }

    /// Cria uma nota e a abre; devolve o ID.
    pub fn create(&mut self, title: &str) -> Result<String, NoteError> {
        let title = if title.trim().is_empty() {
            t!("notes.default_title")
        } else {
            title
        };
        self.settle()?;
        let note = self.store.create(title)?;
        self.select(&note.id)?;
        self.upsert(&note.id)?;
        Ok(note.id)
    }

    /// Renomeia; se for a aberta, ela continua aberta com o ID novo.
    /// Devolve o ID novo e, se era a aberta, o texto novo (o título do
    /// `# ` muda junto).
    pub fn rename(&mut self, id: &str, title: &str) -> Result<(String, Option<String>), NoteError> {
        let was_open = self.current_id() == Some(id);
        if was_open {
            self.flush()?;
            if self.session.as_ref().is_some_and(NoteSession::has_conflict) {
                return Err(NoteError::Conflict);
            }
        }
        let new_id = self.store.rename(id, title)?;
        let text = if was_open {
            self.session = None;
            Some(self.select(&new_id)?)
        } else {
            None
        };
        self.notes.retain(|n| n.id != id);
        self.upsert(&new_id)?;
        Ok((new_id, text))
    }

    /// Manda para a lixeira (`.trash/`); se era a aberta, fecha sem salvar.
    pub fn delete(&mut self, id: &str) -> Result<(), NoteError> {
        self.store.delete(id)?;
        if self.current_id() == Some(id) {
            self.session = None;
        }
        self.notes.retain(|n| n.id != id);
        Ok(())
    }

    /// O editor mudou o texto da nota aberta.
    pub fn edit(&mut self, text: &str) {
        if let Some(s) = self.session.as_mut() {
            s.edit(text);
        }
    }

    /// Salva se o debounce passou (chamado pelo timer).
    pub fn tick(&mut self) -> Result<SaveOutcome, NoteError> {
        let outcome = match self.session.as_mut() {
            Some(s) => s.tick()?,
            None => return Ok(SaveOutcome::Idle),
        };
        if outcome == SaveOutcome::Saved {
            self.upsert_current()?;
        }
        Ok(outcome)
    }

    /// Salva agora (trocar de nota, fechar o app).
    pub fn flush(&mut self) -> Result<SaveOutcome, NoteError> {
        match self.session.as_mut() {
            Some(s) => s.flush(),
            None => Ok(SaveOutcome::Idle),
        }
    }

    fn upsert_current(&mut self) -> Result<(), NoteError> {
        match self.current_id().map(str::to_owned) {
            Some(id) => self.upsert(&id),
            None => Ok(()),
        }
    }

    /// Algo mudou na pasta (`paths`, do vigia; vazio = não se sabe o
    /// quê): confere a nota aberta e, se mudou outra nota, devolve a
    /// releitura da lista para rodar no fundo. O eco do próprio save (a
    /// nota aberta e o arquivo temporário) não relê nada.
    pub fn on_disk_change(
        &mut self,
        paths: &[PathBuf],
    ) -> Result<(DiskChange, Option<ListJob>), NoteError> {
        let own = self.current_id().and_then(|id| self.store.path(id).ok());
        let foreign = paths.is_empty()
            || paths
                .iter()
                .any(|p| is_note_file(p) && Some(p) != own.as_ref());
        let change = self.check_open()?;
        if matches!(change, DiskChange::Reloaded(_)) && !foreign {
            self.upsert_current()?;
        }
        Ok((change, foreign.then(|| self.list_job())))
    }

    fn check_open(&mut self) -> Result<DiskChange, NoteError> {
        let Some(session) = self.session.as_mut() else {
            return Ok(DiskChange::None);
        };
        Ok(match session.check_external()? {
            External::Unchanged => DiskChange::None,
            External::Reloaded(text) => DiskChange::Reloaded(text),
            External::Conflict { .. } => DiskChange::Conflict,
            External::Removed if session.is_dirty() => DiskChange::None,
            External::Removed => {
                self.session = None;
                DiskChange::Removed
            }
        })
    }

    /// Resolve o conflito; com "usar a do disco", devolve o texto novo.
    pub fn resolve(&mut self, how: Resolution) -> Result<Option<String>, NoteError> {
        let Some(session) = self.session.as_mut() else {
            return Ok(None);
        };
        session.resolve(how)?;
        let text = matches!(how, Resolution::UseDisk).then(|| session.content().to_owned());
        self.upsert_current()?;
        Ok(text)
    }
}

/// Um `.md` visível: o que pode ser nota (temporários e a `.trash/`
/// começam com ponto).
fn is_note_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".md") && !n.starts_with('.'))
}

impl<C: Clock + Clone> Drop for NotesState<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}
