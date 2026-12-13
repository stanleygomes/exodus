//! Estado das notas do lado do app, sem GPUI: a lista (ordenada por
//! modificação, filtrada pela busca), a nota aberta com autosave
//! (`exodus_core::notes::NoteSession`) e a reação ao que muda no disco.
//! A vista (`view.rs`) só desenha e repassa eventos; os testes passam por
//! aqui.

use std::path::PathBuf;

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

/// As notas: lista, busca e a nota aberta.
pub struct NotesState<C: Clock + Clone> {
    store: NoteStore,
    clock: C,
    notes: Vec<NoteSummary>,
    query: String,
    session: Option<NoteSession<C>>,
}

impl<C: Clock + Clone> NotesState<C> {
    /// Abre a pasta (cria se faltar) e lê a lista.
    pub fn open(root: impl Into<PathBuf>, clock: C) -> Result<Self, NoteError> {
        let mut state = Self {
            store: NoteStore::new(root)?,
            clock,
            notes: Vec::new(),
            query: String::new(),
            session: None,
        };
        state.refresh()?;
        Ok(state)
    }

    /// Relê a lista (com o filtro da busca).
    pub fn refresh(&mut self) -> Result<(), NoteError> {
        self.notes = if self.query.trim().is_empty() {
            self.store.list()?
        } else {
            self.store.search(&self.query)?
        };
        Ok(())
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

    /// Troca a busca e relê a lista.
    pub fn set_query(&mut self, query: &str) -> Result<(), NoteError> {
        query.clone_into(&mut self.query);
        self.refresh()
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
        let title = format!("{} (conflito)", session.id());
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
            "Nota"
        } else {
            title
        };
        self.settle()?;
        let note = self.store.create(title)?;
        self.select(&note.id)?;
        self.refresh()?;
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
        self.refresh()?;
        Ok((new_id, text))
    }

    /// Manda para a lixeira (`.trash/`); se era a aberta, fecha sem salvar.
    pub fn delete(&mut self, id: &str) -> Result<(), NoteError> {
        self.store.delete(id)?;
        if self.current_id() == Some(id) {
            self.session = None;
        }
        self.refresh()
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
            self.refresh()?;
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

    /// Algo mudou na pasta: relê a lista e confere a nota aberta.
    pub fn on_disk_change(&mut self) -> Result<DiskChange, NoteError> {
        self.refresh()?;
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
        self.refresh()?;
        Ok(text)
    }
}

impl<C: Clock + Clone> Drop for NotesState<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}
