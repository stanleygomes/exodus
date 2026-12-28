//! O que o menu da aba Arquivos faz no disco, sem GPUI: criar arquivo e
//! pasta, renomear e mandar para a lixeira (a do sistema, pelo `gio`,
//! que o Nautilus também usa: dá para restaurar de lá).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Por que não deu.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OpError {
    /// Nome vazio, `.`/`..` ou com `/`.
    #[error("bad name")] // no-i18n: erro interno, a UI mostra o t!
    BadName,
    /// Já existe um com esse nome.
    #[error("already exists")] // no-i18n: erro interno, a UI mostra o t!
    Exists,
    /// O disco recusou (permissão, sumiu...).
    #[error("{0}")]
    Io(String),
}

/// O nome é um nome só (sem pasta)?
fn check_name(name: &str) -> Result<&str, OpError> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(OpError::BadName);
    }
    Ok(name)
}

fn free(path: PathBuf) -> Result<PathBuf, OpError> {
    if path.symlink_metadata().is_ok() {
        Err(OpError::Exists)
    } else {
        Ok(path)
    }
}

fn io(e: &std::io::Error) -> OpError {
    OpError::Io(e.to_string())
}

/// Cria o arquivo vazio `name` em `dir` (`dir` é pasta: arquivo novo
/// dentro dela).
pub fn new_file(dir: &Path, name: &str) -> Result<PathBuf, OpError> {
    let path = free(dir.join(check_name(name)?))?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| io(&e))?;
    Ok(path)
}

/// Cria a pasta `name` em `dir`.
pub fn new_folder(dir: &Path, name: &str) -> Result<PathBuf, OpError> {
    let path = free(dir.join(check_name(name)?))?;
    std::fs::create_dir(&path).map_err(|e| io(&e))?;
    Ok(path)
}

/// Renomeia `path` para `name` (na mesma pasta). Mesmo nome: nada.
pub fn rename(path: &Path, name: &str) -> Result<PathBuf, OpError> {
    let name = check_name(name)?;
    let dir = path.parent().ok_or(OpError::BadName)?;
    let to = dir.join(name);
    if to == path {
        return Ok(to);
    }
    let to = free(to)?;
    std::fs::rename(path, &to).map_err(|e| io(&e))?;
    Ok(to)
}

/// Manda `path` para a lixeira do sistema.
pub fn trash(path: &Path) -> Result<(), OpError> {
    let out = Command::new("gio") // no-i18n: programa
        .arg("trash") // no-i18n: subcomando
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| io(&e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(OpError::Io(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cria_renomeia_e_recusa_nome_ruim_ou_repetido() {
        let d = tempfile::tempdir().unwrap();
        let f = new_file(d.path(), " a.txt ").unwrap();
        assert_eq!(f, d.path().join("a.txt"));
        assert_eq!(new_file(d.path(), "a.txt"), Err(OpError::Exists));
        assert_eq!(new_file(d.path(), "x/y"), Err(OpError::BadName));
        assert_eq!(new_folder(d.path(), ".."), Err(OpError::BadName));
        assert_eq!(new_folder(d.path(), "  "), Err(OpError::BadName));
        let sub = new_folder(d.path(), "src").unwrap();
        assert!(sub.is_dir());
        assert_eq!(rename(&f, "src"), Err(OpError::Exists));
        assert_eq!(rename(&f, "a.txt"), Ok(f.clone()));
        let b = rename(&f, "b.txt").unwrap();
        assert!(b.exists() && !f.exists());
    }
}
