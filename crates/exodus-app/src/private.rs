//! Pastas e arquivos só do usuário (0700 e 0600): o que o Exodus grava
//! fora das pastas dele com conteúdo que não é para os outros usuários da
//! máquina (imagem colada, socket do túnel, rascunho com um token).

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Cria `dir` (e as de cima) só para o dono. Recusa um link no lugar da
/// pasta e uma pasta de outro usuário (em `/tmp` qualquer um cria antes).
pub fn dir(dir: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    if !std::fs::symlink_metadata(dir)?.file_type().is_dir() {
        return Err(std::io::Error::other("not a directory")); // no-i18n: log
    }
    // Falha se a pasta é de outro usuário.
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Grava um arquivo novo só para o dono; falha se o nome já existe (não
/// segue link nem sobrescreve).
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().mode() & 0o777
    }

    #[test]
    fn pasta_e_arquivo_so_do_dono() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("a/b");
        dir(&d).unwrap();
        dir(&d).unwrap();
        assert_eq!(mode(&d), 0o700);
        let f = d.join("x");
        write_new(&f, b"oi").unwrap();
        assert_eq!(mode(&f), 0o600);
        assert!(write_new(&f, b"de novo").is_err());
        assert_eq!(std::fs::read(&f).unwrap(), b"oi");
    }

    #[test]
    fn pasta_aberta_fecha_e_link_e_recusado() {
        let tmp = tempfile::tempdir().unwrap();
        let open = tmp.path().join("aberta");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        dir(&open).unwrap();
        assert_eq!(mode(&open), 0o700);
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&open, &link).unwrap();
        assert!(dir(&link).is_err());
    }
}
