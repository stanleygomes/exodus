//! Qual repositório o painel mostra: o da aba focada (pasta do shell pelo
//! `pwd_changed`, ou a do processo), subindo até achar o `.git`. Sem GPUI
//! e sem rodar git: só `stat` no disco (barato, roda a cada troca de aba).

use std::path::{Path, PathBuf};

/// O que a casca sabe da aba focada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitTarget {
    /// A aba é de um host remoto (o git de lá ainda não é lido).
    pub remote: bool,
    /// Pasta do terminal (`pwd_changed` ou a do processo em primeiro plano).
    pub dir: Option<String>,
    /// Nome do processo em primeiro plano (mudar = o comando acabou ou
    /// começou: hora de reler o status).
    pub process: Option<String>,
    /// Nome do painel de onde veio (o topo do Git diz de quem é; dono,
    /// 2026-12-14). Só texto: mudar não reabre nada.
    pub origin: Option<String>,
    /// O painel focado não é repositório e o Git ficou no anterior.
    pub sticky: bool,
}

/// O que mudou entre dois alvos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetChange {
    /// Nada que interesse.
    Same,
    /// Mesmo repositório, mas o processo mudou: reler o status.
    Refresh,
    /// Outro repositório (ou nenhum, ou remoto): reabrir.
    Reopen(Place),
}

/// Onde o painel está apontado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Aba de host remoto.
    Remote,
    /// Pasta fora de um repositório (ou nenhuma aba).
    NoRepo(Option<String>),
    /// Raiz do repositório (a pasta que contém o `.git`).
    Repo(PathBuf),
}

impl GitTarget {
    /// Onde este alvo aponta.
    #[must_use]
    pub fn place(&self) -> Place {
        if self.remote {
            return Place::Remote;
        }
        match self.dir.as_deref().and_then(|d| find_root(Path::new(d))) {
            Some(root) => Place::Repo(root),
            None => Place::NoRepo(self.dir.clone()),
        }
    }

    /// Compara com o alvo anterior, já sabendo onde ele apontava.
    #[must_use]
    pub fn change_from(&self, old: &Self, old_place: &Place) -> TargetChange {
        if self == old {
            return TargetChange::Same;
        }
        let place = self.place();
        if place != *old_place {
            return TargetChange::Reopen(place);
        }
        if self.process == old.process {
            TargetChange::Same
        } else {
            TargetChange::Refresh
        }
    }
}

/// A branch atual (ou o commit curto, sem branch) lendo o `HEAD` direto
/// do disco: barato o bastante para o cabeçalho de cada painel.
#[must_use]
pub fn head_name(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir(root)?.join("HEAD")).ok()?;
    let head = head.trim();
    let branch = head.strip_prefix("ref: refs/heads/"); // no-i18n: formato do HEAD
    Some(match branch {
        Some(branch) => branch.to_owned(),
        None => head.chars().take(7).collect(),
    })
}

/// A pasta que contém o `.git` (pasta ou arquivo de worktree), subindo
/// a partir de `dir`.
#[must_use]
pub fn find_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// A pasta do git de verdade (`.git/`, ou a apontada pelo arquivo `.git`
/// de um worktree: `gitdir: <caminho>`).
#[must_use]
pub fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let rel = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let path = Path::new(rel);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(dir: &Path, process: &str) -> GitTarget {
        GitTarget {
            remote: false,
            dir: Some(dir.display().to_string()),
            process: Some(process.to_owned()),
            ..GitTarget::default()
        }
    }

    #[test]
    fn le_a_branch_ou_o_commit_do_head() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        assert_eq!(head_name(&repo).as_deref(), Some("feat/x"));
        std::fs::write(repo.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(head_name(&repo).as_deref(), Some("0123456"));
        assert_eq!(head_name(tmp.path()), None);
    }

    #[test]
    fn sobe_ate_o_git_e_le_o_arquivo_de_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();
        assert_eq!(find_root(&repo.join("src/deep")), Some(repo.clone()));
        assert_eq!(git_dir(&repo), Some(repo.join(".git")));
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../r/.git/worktrees/wt\n").unwrap();
        assert_eq!(git_dir(&wt), Some(wt.join("../r/.git/worktrees/wt")));
    }

    #[test]
    fn troca_de_pasta_e_de_processo() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        let a = target(&repo, "zsh");
        let place = a.place();
        assert_eq!(place, Place::Repo(repo.clone()));
        let same_repo = target(&repo.join("src"), "zsh");
        assert_eq!(same_repo.change_from(&a, &place), TargetChange::Same);
        let cargo = target(&repo, "cargo");
        assert_eq!(cargo.change_from(&a, &place), TargetChange::Refresh);
        let out = target(tmp.path(), "zsh");
        assert!(matches!(
            out.change_from(&a, &place),
            TargetChange::Reopen(Place::NoRepo(_))
        ));
        let remote = GitTarget {
            remote: true,
            ..a.clone()
        };
        assert_eq!(
            remote.change_from(&a, &place),
            TargetChange::Reopen(Place::Remote)
        );
    }
}
