//! A pasta do agente num host remoto, como tar: o que sobe ([`pack`]) e o
//! que desce para o perfil mostrar ([`unpack`]). Quem carrega os bytes é o
//! bloco fs do Rex (`exodus-proto`).

use std::path::Path;

use super::MosesError;
use super::seed::{DIRS, Seed};

/// Onde a pasta mora em qualquer host, a partir do home.
pub const REMOTE_DIR: &str = ".config/exodus/moses";

/// Um tar pronto para subir e o que o server precisa saber dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    /// Os bytes.
    pub tar: Vec<u8>,
    /// Entradas do topo.
    pub roots: usize,
    /// Arquivos e pastas em tudo.
    pub entries: usize,
    /// Bytes de conteúdo.
    pub size: u64,
}

/// O tar de `seeds` dentro de [`REMOTE_DIR`], para subir para o home. Os
/// que são do agente (`keep`) e já existem lá (`present`) ficam de fora.
///
/// # Errors
/// Quando o tar não monta (não acontece com nomes nossos).
pub fn pack(seeds: &[Seed], present: &[String]) -> Result<Bundle, MosesError> {
    let mut b = tar::Builder::new(Vec::new());
    let mut entries = 0;
    let mut size = 0u64;
    let parts: Vec<&str> = REMOTE_DIR.split('/').collect();
    let mut dirs: Vec<String> = (1..=parts.len()).map(|n| parts[..n].join("/")).collect();
    dirs.extend(DIRS.map(|d| format!("{REMOTE_DIR}/{d}")));
    for dir in &dirs {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Directory);
        h.set_mode(0o755);
        h.set_size(0);
        b.append_data(&mut h, format!("{dir}/"), std::io::empty())
            .map_err(|e| MosesError::io(Path::new(dir), e))?;
        entries += 1;
    }
    for seed in seeds {
        if seed.keep && present.iter().any(|p| p == seed.name) {
            continue;
        }
        let bytes = seed.text.as_bytes();
        let mut h = tar::Header::new_gnu();
        h.set_mode(0o644);
        h.set_size(bytes.len() as u64);
        let path = format!("{REMOTE_DIR}/{}", seed.name);
        b.append_data(&mut h, &path, bytes)
            .map_err(|e| MosesError::io(Path::new(&path), e))?;
        entries += 1;
        size += bytes.len() as u64;
    }
    let tar = b
        .into_inner()
        .map_err(|e| MosesError::io(Path::new(REMOTE_DIR), e))?;
    Ok(Bundle {
        tar,
        roots: 1,
        entries,
        size,
    })
}

/// Abre um tar que desceu dentro de `into`. Caminhos que fugiriam da pasta
/// (absolutos, `..`) e links ficam de fora: o tar vem de outra máquina.
///
/// # Errors
/// Tar quebrado, ou um arquivo que não grava.
pub fn unpack(tar: &[u8], into: &Path) -> Result<(), MosesError> {
    std::fs::create_dir_all(into).map_err(|e| MosesError::io(into, e))?;
    let mut archive = tar::Archive::new(tar);
    let entries = archive.entries().map_err(|e| MosesError::io(into, e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| MosesError::io(into, e))?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        // `unpack_in` recusa (false) o que sairia de `into`.
        entry.unpack_in(into).map_err(|e| MosesError::io(into, e))?;
    }
    Ok(())
}

/// Os ids das rotinas num tar que desceu (`routines/<id>.toml`), sem
/// abrir no disco: dizem de quais rotinas baixar as execuções.
#[must_use]
pub fn routine_ids(tar: &[u8]) -> Vec<String> {
    let mut archive = tar::Archive::new(tar);
    let Ok(entries) = archive.entries() else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path().ok()?.to_string_lossy().into_owned();
            let name = path.strip_prefix("routines/")?.strip_suffix(".toml")?;
            super::routine::valid_id(name).then(|| name.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Moses;
    use crate::moses::seed::{Setup, seeds};

    fn names(tar: &[u8]) -> Vec<String> {
        tar::Archive::new(tar)
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn sobe_tudo_menos_a_alma_e_a_memoria_que_ja_existem() {
        let agent = Moses::default();
        let all = seeds(&Setup {
            exodus: None,
            agent: &agent,
        });
        let b = pack(&all, &["SOUL.md".to_owned()]).unwrap();
        let names = names(&b.tar);
        assert!(names.contains(&".config/exodus/moses/AGENTS.md".to_owned()));
        assert!(names.contains(&".config/exodus/moses/MEMORY.md".to_owned()));
        assert!(names.contains(&".config/exodus/moses/routines/".to_owned()));
        assert!(!names.iter().any(|n| n.ends_with("SOUL.md")));
        assert_eq!((b.roots, b.entries), (1, names.len()));
    }

    #[test]
    fn acha_as_rotinas_do_tar() {
        let mut b = tar::Builder::new(Vec::new());
        for path in [
            "routines/backup.toml",
            "routines/../x.toml",
            "MEMORY.md",
            "routines/a b.toml",
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(0);
            h.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
            h.set_cksum();
            b.append(&h, std::io::empty()).unwrap();
        }
        assert_eq!(routine_ids(&b.into_inner().unwrap()), ["backup"]);
    }

    #[test]
    fn abre_o_que_desceu_e_recusa_o_que_foge_da_pasta() {
        let tmp = tempfile::tempdir().unwrap();
        let mut b = tar::Builder::new(Vec::new());
        for (path, text) in [("moses/MEMORY.md", "m"), ("x/../../fora.txt", "!")] {
            let mut h = tar::Header::new_gnu();
            h.set_mode(0o644);
            h.set_size(text.len() as u64);
            // `append_data` recusa `..`: escreve o nome cru, como viria de fora.
            h.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
            h.set_cksum();
            b.append(&h, text.as_bytes()).unwrap();
        }
        let into = tmp.path().join("cache");
        unpack(&b.into_inner().unwrap(), &into).unwrap();
        assert_eq!(
            std::fs::read_to_string(into.join("moses/MEMORY.md")).unwrap(),
            "m"
        );
        assert!(!tmp.path().join("fora.txt").exists());
    }
}
