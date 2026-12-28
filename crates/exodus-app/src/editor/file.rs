//! Ler e gravar o arquivo de uma aba de editor, sem GPUI.
//!
//! - **Abrir:** binário (byte zero no começo ou UTF-8 inválido) não abre
//!   como texto; acima de [`READ_ONLY_BYTES`] abre só para ler (com
//!   aviso); acima de [`MAX_BYTES`] não abre. Sem permissão de escrita,
//!   só leitura.
//! - **Mudança de fora:** cada leitura/gravação guarda um [`Stamp`]
//!   (modificação, tamanho e hash do conteúdo); antes de gravar, o disco
//!   é conferido: se mudou, a gravação é recusada ([`FileError::Changed`])
//!   até o usuário escolher.
//! - **Gravar:** num arquivo temporário na mesma pasta, com as permissões
//!   do original, e `rename` por cima (nunca deixa o arquivo pela metade).
//!   Link simbólico: grava no destino.

use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Acima disto, só leitura.
pub const READ_ONLY_BYTES: u64 = 20 * 1024 * 1024;
/// Acima disto, não abre.
pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Quanto do começo procurar o byte zero.
const SNIFF_BYTES: usize = 8 * 1024;

/// Erro de arquivo, já no idioma da interface (é mostrado na tela).
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// O arquivo mudou no disco depois da última leitura.
    #[error("{}", t!("editor.error.changed"))]
    Changed,
    /// O arquivo sumiu.
    #[error("{}", t!("editor.error.missing"))]
    Missing,
    /// Outro erro de E/S.
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Como o arquivo estava quando foi lido ou gravado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
    hash: u64,
}

/// O que a leitura deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// Texto.
    Text {
        /// Conteúdo.
        text: String,
        /// Como estava no disco.
        stamp: Stamp,
        /// Por que só leitura, se for.
        read_only: Option<String>,
    },
    /// Binário: não abre como texto.
    Binary,
    /// Grande demais (bytes).
    TooLarge(u64),
}

fn hash_of(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn stamp_of(meta: &std::fs::Metadata, bytes: &[u8]) -> Stamp {
    Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
        hash: hash_of(bytes),
    }
}

/// É binário? (byte zero no começo ou UTF-8 inválido).
#[must_use]
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(SNIFF_BYTES)].contains(&0) || std::str::from_utf8(bytes).is_err()
}

/// O arquivo em disco parece binário? Lê só o começo; um caractere UTF-8
/// cortado no fim da amostra não conta. Erro de leitura: não.
#[must_use]
pub fn looks_binary(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    let read =
        std::fs::File::open(path).and_then(|f| f.take(SNIFF_BYTES as u64).read_to_end(&mut head));
    read.is_ok() && sniff(&head)
}

fn sniff(head: &[u8]) -> bool {
    head.contains(&0) || std::str::from_utf8(head).is_err_and(|e| e.error_len().is_some())
}

/// Lê o arquivo.
pub fn load(path: &Path) -> Result<Loaded, FileError> {
    let meta = std::fs::metadata(path).map_err(not_found)?;
    if meta.len() > MAX_BYTES {
        return Ok(Loaded::TooLarge(meta.len()));
    }
    let bytes = std::fs::read(path).map_err(not_found)?;
    if is_binary(&bytes) {
        return Ok(Loaded::Binary);
    }
    let stamp = stamp_of(&meta, &bytes);
    let read_only = if meta.len() > READ_ONLY_BYTES {
        Some(t!("editor.big_read_only", mb = meta.len() / (1024 * 1024)))
    } else if meta.permissions().readonly() {
        Some(t!("editor.no_write").to_owned())
    } else {
        None
    };
    let text = String::from_utf8(bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(Loaded::Text {
        text,
        stamp,
        read_only,
    })
}

fn not_found(e: std::io::Error) -> FileError {
    if e.kind() == std::io::ErrorKind::NotFound {
        FileError::Missing
    } else {
        FileError::Io(e)
    }
}

/// O disco ainda tem o que `stamp` viu? (mesma data e tamanho já basta;
/// se mudaram, compara o conteúdo: `touch` não conta como mudança).
pub fn unchanged(path: &Path, stamp: &Stamp) -> Result<bool, FileError> {
    let meta = std::fs::metadata(path).map_err(not_found)?;
    if meta.modified().ok() == stamp.modified && meta.len() == stamp.len {
        return Ok(true);
    }
    if meta.len() != stamp.len {
        return Ok(false);
    }
    let bytes = std::fs::read(path).map_err(not_found)?;
    Ok(hash_of(&bytes) == stamp.hash)
}

/// Grava `text`. Sem `force`, recusa se o disco mudou desde `expected`
/// (`None` = arquivo novo). Devolve o carimbo novo.
pub fn save(
    path: &Path,
    text: &str,
    expected: Option<&Stamp>,
    force: bool,
) -> Result<Stamp, FileError> {
    if !force
        && let Some(stamp) = expected
        && !unchanged(path, stamp).or_else(|e| match e {
            FileError::Missing => Ok(false),
            other => Err(other),
        })?
    {
        return Err(FileError::Changed);
    }
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic(&target, text.as_bytes())?;
    let meta = std::fs::metadata(&target)?;
    Ok(stamp_of(&meta, text.as_bytes()))
}

/// Nome do temporário ao lado do alvo, com sufixo aleatório (o
/// `RandomState` do std é semeado pelo sistema): ninguém prevê o nome
/// para plantar um link antes.
fn temp_path(target: &Path) -> PathBuf {
    use std::hash::BuildHasher;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let random = std::collections::hash_map::RandomState::new().hash_one(std::process::id());
    target.with_file_name(format!(".{name}.exodus-{random:016x}"))
}

/// Cria o temporário com `create_new` (falha se já existe, sem seguir
/// link) e já com o modo do original.
fn create_temp(target: &Path, mode: u32) -> std::io::Result<(PathBuf, std::fs::File)> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut last = None;
    for _ in 0..8 {
        let tmp = temp_path(target);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)
        {
            Ok(f) => return Ok((tmp, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other(t!("editor.error.no_free_name"))))
}

/// Grava num temporário e troca pelo `rename`: modo (sem a máscara do
/// processo) e, quando dá, dono e grupo do original (`fchown`). Atributos
/// estendidos (xattr, ACL) não são copiados: precisaria de dependência.
fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), FileError> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(target).ok();
    let mode = meta.as_ref().map_or(0o666, |m| m.mode() & 0o7777);
    let (tmp, mut f) = create_temp(target, mode)?;
    let result = (|| {
        f.write_all(bytes)?;
        if let Some(m) = &meta {
            f.set_permissions(m.permissions())?;
            // Sem permissão (arquivo de outro dono) fica o nosso.
            let _ = std::os::unix::fs::fchown(&f, Some(m.uid()), Some(m.gid()));
        }
        f.sync_all()?;
        std::fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(result?)
}

/// O evento do vigia da pasta (`paths`) diz respeito a `file`? Vazio =
/// erro do vigia, que conta (melhor conferir). Outros arquivos da pasta
/// (um log escrito sem parar ao lado) não acordam a aba.
#[must_use]
pub fn touches(paths: &[PathBuf], file: &Path) -> bool {
    paths.is_empty() || paths.iter().any(|p| p.file_name() == file.file_name())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(l: Loaded) -> (String, Stamp, Option<String>) {
        match l {
            Loaded::Text {
                text,
                stamp,
                read_only,
            } => (text, stamp, read_only),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn fareja_binario_sem_ler_tudo() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0, 0xff]).unwrap();
        assert!(looks_binary(&png));
        let txt = dir.path().join("a.txt");
        std::fs::write(&txt, "ação\n").unwrap();
        assert!(!looks_binary(&txt));
        assert!(!looks_binary(&dir.path().join("nada")));
        // "ç" cortado no fim da amostra continua texto.
        assert!(!sniff(&"aç".as_bytes()[..2]));
    }

    #[test]
    fn abre_texto_e_recusa_binario() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.rs");
        std::fs::write(&p, "fn a() {}\n// ação 👍\n").unwrap();
        let (text, _, ro) = text_of(load(&p).unwrap());
        assert!(text.contains("ação 👍") && ro.is_none());
        let bin = dir.path().join("b.bin");
        std::fs::write(&bin, [1u8, 2, 0, 3]).unwrap();
        assert_eq!(load(&bin).unwrap(), Loaded::Binary);
        std::fs::write(&bin, [0xffu8, 0xfe, b'a']).unwrap();
        assert_eq!(load(&bin).unwrap(), Loaded::Binary, "UTF-8 inválido");
        assert!(matches!(
            load(&dir.path().join("x")),
            Err(FileError::Missing)
        ));
    }

    #[test]
    fn grande_abre_so_para_ler() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.log");
        let line = "x".repeat(1023) + "\n";
        let f = std::fs::File::create(&p).unwrap();
        let mut w = std::io::BufWriter::new(f);
        for _ in 0..(READ_ONLY_BYTES / 1024 + 1) {
            w.write_all(line.as_bytes()).unwrap();
        }
        drop(w);
        let (_, _, ro) = text_of(load(&p).unwrap());
        assert!(ro.unwrap().contains("só leitura"));
    }

    #[test]
    fn salvar_com_mudanca_de_fora_e_recusado() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "um").unwrap();
        let (_, stamp, _) = text_of(load(&p).unwrap());
        let stamp = save(&p, "dois", Some(&stamp), false).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "dois");
        std::fs::write(&p, "de fora!").unwrap();
        assert!(!unchanged(&p, &stamp).unwrap());
        assert!(matches!(
            save(&p, "tres", Some(&stamp), false),
            Err(FileError::Changed)
        ));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "de fora!");
        save(&p, "tres", Some(&stamp), true).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tres");
    }

    #[test]
    fn mesmo_conteudo_reescrito_nao_conta_como_mudanca() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "igual").unwrap();
        let (_, stamp, _) = text_of(load(&p).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&p, "igual").unwrap();
        assert!(unchanged(&p, &stamp).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn gravar_mantem_permissao_e_segue_o_link() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("run.sh");
        std::fs::write(&real, "echo").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = dir.path().join("link.sh");
        symlink(&real, &link).unwrap();
        save(&link, "echo oi", None, false).unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "echo oi");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[cfg(unix)]
    #[test]
    fn temporario_nao_previsivel_e_nao_segue_link() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.txt");
        let (a, b) = (temp_path(&target), temp_path(&target));
        assert_ne!(a, b, "nome aleatório");
        // Um link plantado no nome não é seguido: `create_new` recusa.
        let victim = dir.path().join("vitima");
        std::fs::write(&victim, "intacto").unwrap();
        symlink(&victim, &a).unwrap();
        assert!(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&a)
                .is_err()
        );
        save(&target, "novo", None, false).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "intacto");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "novo");
    }

    #[test]
    fn vigia_so_acorda_com_o_proprio_arquivo() {
        let file = Path::new("/p/main.rs");
        assert!(touches(&[PathBuf::from("/p/main.rs")], file));
        assert!(touches(
            &[PathBuf::from("/p/.tmp1"), PathBuf::from("/p/main.rs")],
            file
        ));
        assert!(touches(&[], file), "erro do vigia confere");
        assert!(!touches(&[PathBuf::from("/p/build.log")], file));
    }
}
