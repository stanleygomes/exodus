//! Arquivo para host remoto (dono, 2026-12-26): imagem colada e arquivo
//! solto no terminal de outra máquina não existem lá, então o caminho
//! local não serve. O Exodus manda os bytes pelo Rex
//! (`terminal.upload_begin`) e o próprio Rex digita no terminal o caminho
//! onde eles ficaram na máquina do terminal, já escapado para o shell, como
//! se fosse colado. O Claude Code (e qualquer programa) vê o arquivo lá.

use std::path::PathBuf;

use exodus_proto::UploadSource;
use gpui::{AppContext, Context};

use super::TerminalView;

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
        make: impl FnOnce() -> Vec<UploadSource> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = &self.link else { return };
        let control = link.control.clone();
        let (session, block) = (link.target.session.clone(), link.target.block.clone());
        cx.background_spawn(async move {
            let files = make();
            if files.is_empty() {
                return;
            }
            if let Err(e) = control.upload_files(&session, &block, files).await {
                tracing::warn!(error = %e, "envio de arquivo ao host remoto falhou");
            }
        })
        .detach();
    }

    /// Arquivos soltos num terminal remoto. Pasta não vai: o Rex só recebe
    /// arquivo comum.
    pub(super) fn upload_paths(&self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.upload(move || sources(&paths), cx);
    }
}

/// Os arquivos que dá para abrir, na ordem; os outros ficam no log.
fn sources(paths: &[PathBuf]) -> Vec<UploadSource> {
    paths
        .iter()
        .filter_map(|p| match UploadSource::from_path(p) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::warn!(path = %p.display(), error = %e, "arquivo solto não vai");
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasta_e_arquivo_sumido_ficam_de_fora() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.txt");
        std::fs::write(&file, b"oi").unwrap();
        let paths = [tmp.path().to_path_buf(), file, tmp.path().join("nada")];
        let got = sources(&paths);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].name.as_str(), got[0].size), ("a.txt", 2));
    }
}
