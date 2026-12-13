//! A lista de hosts do Rex principal (o local) e o que fazer com ela:
//! quais máquinas conectar ([`HostBook::remotes`] + [`plan`]) e as edições
//! da tela Hosts ([`send_edit`] + [`HostBook::finish`]).
//!
//! A lógica de lista, hash e validação é do `exodus_core::hosts`
//! ([`HostSync`]); aqui fica a cola com o control.

use exodus_core::hosts::{
    Host, HostCache, HostDiagnostic, HostEdit, HostError, HostList, HostOp, HostSync, PutResult,
    RemoveResult,
};
use exodus_proto::{Control, ErrorKind};
use serde_json::{Value, json};

/// Nome do evento que o Rex manda quando a lista muda.
pub const HOSTS_CHANGED: &str = "hosts_changed";

/// Uma máquina remota a conectar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// `id` da lista (`host:<uuid>`); também é o ID do host no modelo.
    pub id: String,
    /// Nome.
    pub label: String,
    /// Endereços, como vieram.
    pub endpoints: Vec<String>,
}

/// O que mudar nas conexões para seguir a lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Host novo: criar e conectar.
    Add(Remote),
    /// Endereços mudaram: reconectar.
    Readdress(Remote),
    /// Só o nome mudou.
    Rename {
        /// Host.
        id: String,
        /// Nome novo.
        label: String,
    },
    /// Saiu da lista: desconectar e tirar da lateral.
    Remove(String),
}

/// Diferença entre as conexões de agora e as que a lista pede.
#[must_use]
pub fn plan(current: &[Remote], wanted: &[Remote]) -> Vec<Change> {
    let mut out = Vec::new();
    for w in wanted {
        match current.iter().find(|c| c.id == w.id) {
            None => out.push(Change::Add(w.clone())),
            Some(c) if c.endpoints != w.endpoints => out.push(Change::Readdress(w.clone())),
            Some(c) if c.label != w.label => out.push(Change::Rename {
                id: w.id.clone(),
                label: w.label.clone(),
            }),
            Some(_) => {}
        }
    }
    for c in current {
        if !wanted.iter().any(|w| w.id == c.id) {
            out.push(Change::Remove(c.id.clone()));
        }
    }
    out
}

/// A lista sincronizada e quem é a máquina local.
#[derive(Debug, Clone, Default)]
pub struct HostBook {
    sync: HostSync,
    /// `host_id` do Rex local (`server.status`): a entrada da lista que
    /// aponta para esta máquina não vira conexão remota.
    local_id: Option<String>,
    /// Avisos do último `hosts.list` (fora do hash e do cache).
    diagnostics: Vec<HostDiagnostic>,
}

impl HostBook {
    /// Começa da cópia guardada no `config.toml`.
    #[must_use]
    pub fn from_cache(cache: HostCache) -> Self {
        Self {
            sync: HostSync::from_cache(cache),
            local_id: None,
            diagnostics: Vec::new(),
        }
    }

    /// O que gravar no `[hosts]`.
    #[must_use]
    pub fn cache(&self) -> &HostCache {
        self.sync.cache()
    }

    /// A lista e as regras de edição.
    #[must_use]
    pub const fn sync(&self) -> &HostSync {
        &self.sync
    }

    /// Guarda o `host_id` do Rex local.
    pub fn set_local_id(&mut self, id: Option<String>) {
        self.local_id = id;
    }

    /// Adota um `hosts.list`; `true` se a lista mudou.
    pub fn apply_list(&mut self, mut list: HostList) -> bool {
        self.diagnostics = std::mem::take(&mut list.diagnostics);
        !self.sync.apply_list(list).is_empty()
    }

    /// Avisos do Rex sobre os hosts declarados.
    #[must_use]
    pub fn diagnostics(&self) -> &[HostDiagnostic] {
        &self.diagnostics
    }

    /// Um `hosts_changed`: precisa listar de novo? (payload estranho = sim)
    #[must_use]
    pub fn needs_list(&self, payload: &Value) -> bool {
        self.sync.on_hosts_changed(payload).unwrap_or(true)
    }

    /// As máquinas remotas: a lista sem a própria máquina local.
    #[must_use]
    pub fn remotes(&self) -> Vec<Remote> {
        self.sync
            .hosts()
            .iter()
            .filter(|h| !self.is_local(h))
            .map(|h| Remote {
                id: h.id.clone(),
                label: h.label.clone(),
                endpoints: h.endpoints.clone(),
            })
            .collect()
    }

    /// A entrada da lista é esta máquina?
    #[must_use]
    pub fn is_local(&self, host: &Host) -> bool {
        self.local_id.is_some() && host.host_id == self.local_id
    }

    /// Aplica o fim de uma edição ([`send_edit`]).
    pub fn finish(&mut self, done: EditDone) -> Result<(), String> {
        if let Some(list) = done.relisted {
            self.apply_list(list);
        }
        match done.result? {
            Applied::Put(put) => self.sync.apply_put(*put),
            Applied::Removed { id, result } => self.sync.apply_remove(&id, &result),
        }
        Ok(())
    }
}

/// Resultado de uma edição mandada ao Rex principal.
#[derive(Debug)]
pub struct EditDone {
    /// A lista relida no conflito (aplicar antes do resultado).
    pub relisted: Option<HostList>,
    /// O que o server guardou, ou o erro em texto humano.
    pub result: Result<Applied, String>,
}

/// O que o server confirmou.
#[derive(Debug)]
pub enum Applied {
    /// `hosts.put`.
    Put(Box<PutResult>),
    /// `hosts.remove`.
    Removed {
        /// Host removido.
        id: String,
        /// Resposta.
        result: RemoveResult,
    },
}

/// `hosts.list`.
pub async fn list(control: &Control) -> exodus_proto::Result<HostList> {
    control.call("hosts.list", json!({})).await
}

/// `host_id` do server (`server.status`), para reconhecer a própria máquina.
pub async fn server_host_id(control: &Control) -> Option<String> {
    let status: Value = control.call("server.status", json!({})).await.ok()?;
    status["host_id"].as_str().map(str::to_owned)
}

/// Manda a edição ao Rex principal, validada contra `sync` (uma cópia: o
/// future não segura o modelo). No `conflict` (409) relê a lista e
/// resolve a mesma edição de novo uma vez, como o core define: se o nome
/// estiver mesmo em uso, falha aqui com o texto do erro.
pub async fn send_edit(control: Control, mut sync: HostSync, edit: HostEdit) -> EditDone {
    let first = match sync.resolve(&edit) {
        Ok(op) => send(&control, &op).await,
        Err(e) => return failed(None, &e),
    };
    match first {
        Err(e) if is_conflict(&e) => {}
        other => {
            return EditDone {
                relisted: None,
                result: other.map_err(|e| server_text(&e)),
            };
        }
    }
    let fresh = match list(&control).await {
        Ok(l) => l,
        Err(e) => {
            return EditDone {
                relisted: None,
                result: Err(server_text(&e)),
            };
        }
    };
    sync.apply_list(fresh.clone());
    let result = match sync.resolve(&edit) {
        Ok(op) => send(&control, &op).await.map_err(|e| server_text(&e)),
        Err(e) => Err(edit_text(&e)),
    };
    EditDone {
        relisted: Some(fresh),
        result,
    }
}

fn failed(relisted: Option<HostList>, e: &HostError) -> EditDone {
    EditDone {
        relisted,
        result: Err(edit_text(e)),
    }
}

async fn send(control: &Control, op: &HostOp) -> exodus_proto::Result<Applied> {
    let payload = op
        .payload()
        .map_err(|e| exodus_proto::Error::Protocol(e.to_string()))?;
    Ok(match op {
        HostOp::Put(_) => Applied::Put(Box::new(control.call(op.method(), payload).await?)),
        HostOp::Remove(id) => Applied::Removed {
            id: id.clone(),
            result: control.call(op.method(), payload).await?,
        },
    })
}

fn is_conflict(e: &exodus_proto::Error) -> bool {
    matches!(e, exodus_proto::Error::Server(s) if s.kind() == ErrorKind::Conflict)
}

fn server_text(e: &exodus_proto::Error) -> String {
    match e {
        exodus_proto::Error::Server(s) if !s.message.is_empty() => s.message.clone(),
        other => other.to_string(),
    }
}

/// Erro de validação local, no idioma da interface.
#[must_use]
pub fn edit_text(e: &HostError) -> String {
    match e {
        HostError::ReadOnly(_) => t!("host.error.read_only").to_owned(),
        HostError::Unknown(_) => t!("host.error.unknown").to_owned(),
        HostError::InvalidLabel(why) => t!("host.error.invalid_label", reason = label_reason(why)),
        HostError::LabelTaken { .. } => t!("host.error.label_taken").to_owned(),
        HostError::NoEndpoints => t!("host.error.no_endpoints").to_owned(),
        HostError::Malformed(_) => t!("host.error.malformed").to_owned(),
    }
}

/// O motivo que o Rex manda (inglês, é contrato) no idioma da interface.
fn label_reason(why: &str) -> &str {
    // no-i18n: os textos do Rex são a chave do `match`.
    match why {
        "empty" => t!("host.error.label_empty"),
        "starts or ends with white space" => t!("host.error.label_space"),
        "longer than 64 characters" => t!("host.error.label_long"),
        other => other,
    }
}

#[cfg(test)]
mod tests;
