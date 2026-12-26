//! Arquivo para host remoto (dono, 2026-12-26): imagem colada e arquivo
//! solto no terminal de outra máquina não existem lá, então o caminho
//! local não serve. O Exodus manda os bytes pelo Rex
//! (`terminal.upload_begin`) e o próprio Rex digita no terminal o caminho
//! onde eles ficaram na máquina do terminal, já escapado para o shell, como
//! se fosse colado. O Claude Code (e qualquer programa) vê o arquivo lá.
//!
//! Falhou (ou algo não pôde ir, como pasta): a vista emite
//! [`UploadFailed`] e a casca mostra o aviso.

use std::path::PathBuf;

use exodus_proto::UploadSource;
use gpui::{AppContext, Context};

use super::TerminalView;

/// Por que um envio ao host remoto não aconteceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadFailure {
    /// Pasta: o Rex só recebe arquivo comum.
    Folder,
    /// O arquivo não abriu nesta máquina.
    Unreadable,
    /// O envio caiu ou o host recusou (texto do erro).
    Send(String),
}

/// Um envio ao host remoto falhou: `name` é o primeiro arquivo atingido e
/// `count` quantos ficaram sem ir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadFailed {
    /// Nome do (primeiro) arquivo.
    pub name: String,
    /// Quantos arquivos não foram.
    pub count: usize,
    /// Motivo.
    pub why: UploadFailure,
}

impl gpui::EventEmitter<UploadFailed> for TerminalView {}

/// O que vai, e o que ficou de fora antes de começar.
#[derive(Default)]
pub(super) struct Prepared {
    files: Vec<UploadSource>,
    skipped: Option<UploadFailed>,
}

impl Prepared {
    /// Um arquivo já pronto (imagem colada).
    pub(super) fn one(file: UploadSource) -> Self {
        Self {
            files: vec![file],
            skipped: None,
        }
    }
}

impl TerminalView {
    /// O terminal roda nesta máquina: um caminho daqui vale lá.
    pub(super) fn is_local(&self) -> bool {
        // Túnel SSH também é socket Unix, mas a máquina é outra.
        matches!(&self.endpoint, exodus_proto::Endpoint::Unix(sock)
            if !crate::fleet::ssh::is_tunnel(sock))
    }

    /// Manda os arquivos que `make` monta (fora da thread da tela) para a
    /// máquina do terminal, num lote só: o Rex digita os caminhos juntos
    /// quando o último chega.
    pub(super) fn upload(
        &self,
        make: impl FnOnce() -> Prepared + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = &self.link else { return };
        let control = link.control.clone();
        let (session, block) = (link.target.session.clone(), link.target.block.clone());
        let work = cx.background_spawn(async move {
            let Prepared { files, skipped } = make();
            let sent = match files.first() {
                Some(first) => {
                    let (name, count) = (first.name.clone(), files.len());
                    let res = control.upload_files(&session, &block, files).await;
                    res.err().map(|e| failed(name, count, &e))
                }
                None => None,
            };
            [skipped, sent]
        });
        cx.spawn(async move |this, cx| {
            for problem in work.await.into_iter().flatten() {
                this.update(cx, |_, cx| cx.emit(problem)).ok();
            }
        })
        .detach();
    }

    /// Arquivos soltos num terminal remoto. Pasta não vai: o Rex só recebe
    /// arquivo comum.
    pub(super) fn upload_paths(&self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.upload(move || prepare(&paths), cx);
    }
}

fn failed(name: String, count: usize, e: &exodus_proto::Error) -> UploadFailed {
    tracing::warn!(error = %e, "envio de arquivo ao host remoto falhou");
    UploadFailed {
        name,
        count,
        why: UploadFailure::Send(reason(e)),
    }
}

/// O texto do erro para o aviso: recusa do server vai só com a mensagem
/// dele (sem código e status).
fn reason(e: &exodus_proto::Error) -> String {
    match e {
        exodus_proto::Error::Server(s) => s.message.clone(),
        other => other.to_string(),
    }
}

/// Os arquivos que dá para abrir, na ordem; os outros viram um aviso (o
/// primeiro dá o nome e o motivo).
fn prepare(paths: &[PathBuf]) -> Prepared {
    let mut out = Prepared::default();
    for p in paths {
        let why = if p.is_dir() {
            UploadFailure::Folder
        } else {
            match UploadSource::from_path(p) {
                Ok(s) => {
                    out.files.push(s);
                    continue;
                }
                Err(e) => {
                    tracing::warn!(path = %p.display(), error = %e, "arquivo solto não abre");
                    UploadFailure::Unreadable
                }
            }
        };
        let skip = out.skipped.get_or_insert_with(|| UploadFailed {
            name: name_of(p),
            count: 0,
            why,
        });
        skip.count += 1;
    }
    out
}

fn name_of(p: &std::path::Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_e_arquivo_sumido_viram_aviso() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.txt");
        std::fs::write(&file, b"oi").unwrap();
        let dir = tmp.path().join("fotos");
        std::fs::create_dir(&dir).unwrap();
        let got = prepare(&[dir, file, tmp.path().join("nada")]);
        assert_eq!(got.files.len(), 1);
        assert_eq!(
            (got.files[0].name.as_str(), got.files[0].size),
            ("a.txt", 2)
        );
        let skip = got.skipped.unwrap();
        assert_eq!((skip.name.as_str(), skip.count), ("fotos", 2));
        assert_eq!(skip.why, UploadFailure::Folder);
    }

    #[test]
    fn tudo_certo_nao_avisa() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.txt");
        std::fs::write(&file, b"oi").unwrap();
        assert!(prepare(&[file]).skipped.is_none());
    }
}
