//! Tela Hosts sem GPUI: o que cada linha mostra ([`HostLine`]) e o
//! formulário de adicionar/renomear ([`HostForm`]), validado contra a
//! lista do jeito que o server valida (`exodus_core::hosts`).

use exodus_core::hosts::{Host, HostEdit, HostSync};

use crate::fleet::book::edit_text;

/// Que tipo de máquina é a linha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Esta máquina (socket local; também é o Rex principal).
    Local,
    /// Remota, editável.
    Remote,
    /// Remota declarada no config do Rex: somente leitura.
    Declared,
}

/// Cor do estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Conectado.
    Good,
    /// Conectando ou fora do ar, tentando de novo.
    Waiting,
    /// Erro que não passa sozinho.
    Bad,
}

/// Uma máquina como a tela Hosts mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLine {
    /// ID (o da lista do Rex; `local` para esta máquina).
    pub id: String,
    /// Nome.
    pub label: String,
    /// Endereço (socket, ou a URL em uso / os endereços da lista).
    pub address: String,
    /// Estado da conexão, em texto.
    pub status: String,
    /// Cor do estado.
    pub tone: Tone,
    /// Local, remota ou declarada.
    pub kind: LineKind,
}

/// Campo do formulário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Nome.
    Label,
    /// Endereços.
    Endpoints,
}

/// O que o formulário faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Host novo.
    Add,
    /// Renomear este host.
    Rename(String),
}

/// Formulário aberto na tela Hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostForm {
    /// Adicionar ou renomear.
    pub mode: Mode,
    /// Nome digitado.
    pub label: String,
    /// Endereços digitados (vírgula ou espaço separa).
    pub endpoints: String,
    /// Campo com o teclado.
    pub field: Field,
    /// Erro da última tentativa.
    pub error: Option<String>,
}

impl HostForm {
    /// Formulário vazio de host novo.
    #[must_use]
    pub const fn add() -> Self {
        Self {
            mode: Mode::Add,
            label: String::new(),
            endpoints: String::new(),
            field: Field::Label,
            error: None,
        }
    }

    /// Renomear: só o nome, já preenchido.
    #[must_use]
    pub fn rename(id: &str, label: &str) -> Self {
        Self {
            mode: Mode::Rename(id.to_owned()),
            label: label.to_owned(),
            endpoints: String::new(),
            field: Field::Label,
            error: None,
        }
    }

    /// O formulário tem o campo de endereços?
    #[must_use]
    pub const fn has_endpoints(&self) -> bool {
        matches!(self.mode, Mode::Add)
    }

    /// Texto digitado ou colado (quebras de linha viram espaço).
    pub fn type_text(&mut self, text: &str) {
        let clean = text.replace(['\n', '\r', '\t'], " ");
        self.focused_mut().push_str(&clean);
        self.error = None;
    }

    /// Apaga o último caractere do campo.
    pub fn backspace(&mut self) {
        self.focused_mut().pop();
        self.error = None;
    }

    /// Tab: troca de campo.
    pub fn next_field(&mut self) {
        if self.has_endpoints() {
            self.field = match self.field {
                Field::Label => Field::Endpoints,
                Field::Endpoints => Field::Label,
            };
        }
    }

    fn focused_mut(&mut self) -> &mut String {
        match self.field {
            Field::Label => &mut self.label,
            Field::Endpoints => &mut self.endpoints,
        }
    }

    /// Os endereços digitados, separados.
    #[must_use]
    pub fn endpoint_list(&self) -> Vec<String> {
        self.endpoints
            .split([',', ' '])
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// A edição pronta, validada contra a lista (as mesmas regras do
    /// server); o erro fica no formulário.
    pub fn submit(&mut self, sync: &HostSync) -> Option<HostEdit> {
        let edit = match &self.mode {
            Mode::Add => HostEdit::Put(Box::new(Host {
                label: self.label.clone(),
                endpoints: self.endpoint_list(),
                added_from: Some("Exodus (Linux)".to_owned()), // no-i18n: dado do Rex
                ..Host::default()
            })),
            Mode::Rename(id) => HostEdit::Rename {
                id: id.clone(),
                label: self.label.clone(),
            },
        };
        match sync.resolve(&edit) {
            Ok(_) => Some(edit),
            Err(e) => {
                self.error = Some(edit_text(&e));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use exodus_core::hosts::{HostCache, HostEdit};

    use super::*;

    fn sync_with(label: &str, declared: bool) -> HostSync {
        HostSync::from_cache(HostCache {
            hosts: vec![Host {
                id: "host:1".into(),
                label: label.into(),
                endpoints: vec!["vps.example.ts.net".into()],
                source: declared.then(|| "init.lua:3".to_owned()),
                ..Host::default()
            }],
            ..HostCache::default()
        })
    }

    #[test]
    fn adicionar_valida_como_o_server() {
        let sync = sync_with("vps", false);
        let mut f = HostForm::add();
        assert_eq!(f.submit(&sync), None);
        assert_eq!(f.error.as_deref(), Some("nome inválido (vazio)"));
        f.type_text("VPS");
        f.next_field();
        f.type_text("lab.example.ts.net");
        assert_eq!(f.submit(&sync), None);
        assert_eq!(f.error.as_deref(), Some("já existe um host com esse nome"));
        f.next_field();
        f.backspace();
        f.backspace();
        f.backspace();
        f.type_text("lab ");
        assert_eq!(f.submit(&sync), None, "espaço no fim");
        f.backspace();
        f.next_field();
        f.type_text(",\n100.64.0.9:8443 ");
        let Some(HostEdit::Put(host)) = f.submit(&sync) else {
            panic!("devia aceitar: {:?}", f.error)
        };
        assert_eq!(host.label, "lab");
        assert_eq!(host.endpoints, ["lab.example.ts.net", "100.64.0.9:8443"]);
        assert!(host.id.is_empty(), "o server cria o id");
    }

    #[test]
    fn sem_endereco_nao_vai() {
        let mut f = HostForm::add();
        f.type_text("novo");
        assert_eq!(f.submit(&HostSync::default()), None);
        assert_eq!(f.error.as_deref(), Some("falta o endereço"));
    }

    #[test]
    fn renomear_so_tem_o_nome_e_respeita_somente_leitura() {
        let mut f = HostForm::rename("host:1", "vps");
        f.next_field();
        assert_eq!(f.field, Field::Label, "renomear não tem endereços");
        f.type_text("2");
        assert_eq!(
            f.submit(&sync_with("vps", false)),
            Some(HostEdit::Rename {
                id: "host:1".into(),
                label: "vps2".into()
            })
        );
        assert_eq!(f.submit(&sync_with("vps", true)), None);
        assert_eq!(
            f.error.as_deref(),
            Some("declarado no config do Rex: somente leitura")
        );
    }
}
