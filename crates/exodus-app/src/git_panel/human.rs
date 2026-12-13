//! Erros do git em português de gente, com a próxima ação sugerida
//! (rebase na divergência, forçar ao apagar branch sem merge). Sem GPUI.

use exodus_core::git::GitError;

/// O que oferecer junto do erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Só a mensagem.
    Nothing,
    /// Pull com rebase (branches divergiram).
    Rebase,
    /// Apagar mesmo assim (branch sem merge).
    ForceDelete,
}

/// Um erro pronto para a tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// A frase principal.
    pub title: String,
    /// O que o git disse (primeiras linhas), para quem quer o detalhe.
    pub detail: String,
    /// A ação sugerida.
    pub offer: Offer,
}

/// Até 4 linhas não vazias do texto do git.
fn short(detail: &str) -> String {
    detail
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Traduz `err`.
#[must_use]
pub fn explain(err: &GitError) -> Problem {
    let (title, detail, offer) = match err {
        GitError::Auth(d) => (t!("git.error.auth"), d.as_str(), Offer::Nothing),
        GitError::Rejected(d) => (t!("git.error.rejected"), d.as_str(), Offer::Nothing),
        GitError::Diverged(d) => (t!("git.error.diverged"), d.as_str(), Offer::Rebase),
        GitError::Conflict(d) => (t!("git.error.conflict"), d.as_str(), Offer::Nothing),
        GitError::NotMerged(d) => (t!("git.error.not_merged"), d.as_str(), Offer::ForceDelete),
        GitError::NothingToDo(d) => (t!("git.error.nothing"), d.as_str(), Offer::Nothing),
        GitError::GitMissing => (t!("git.error.missing"), "", Offer::Nothing),
        GitError::NotARepository(d) => (t!("git.error.not_repo"), d.as_str(), Offer::Nothing),
        GitError::WholeFileOnly(d) => (t!("git.error.whole_file"), d.as_str(), Offer::Nothing),
        GitError::Stale(d) => (t!("git.error.stale"), d.as_str(), Offer::Nothing),
        other => return generic(other),
    };
    Problem {
        title: title.to_owned(),
        detail: short(detail),
        offer,
    }
}

fn generic(err: &GitError) -> Problem {
    let detail = match err {
        GitError::Failed { stderr, .. } => stderr.clone(),
        other => other.to_string(),
    };
    Problem {
        title: t!("git.error.failed").to_owned(),
        detail: short(&detail),
        offer: Offer::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_erro_tem_frase_e_oferta() {
        let e = explain(&GitError::Diverged("hint: x\n\nfatal: y".into()));
        assert_eq!(e.offer, Offer::Rebase);
        assert_eq!(e.detail, "hint: x\nfatal: y");
        assert!(
            explain(&GitError::Auth(String::new()))
                .title
                .contains("login")
        );
        assert!(
            explain(&GitError::Rejected(String::new()))
                .title
                .contains("recusou")
        );
        let failed = GitError::Failed {
            command: "x".into(),
            code: 1,
            stderr: "boom".into(),
        };
        assert_eq!(explain(&failed).detail, "boom");
        assert_eq!(
            explain(&GitError::NotMerged(String::new())).offer,
            Offer::ForceDelete
        );
    }
}
