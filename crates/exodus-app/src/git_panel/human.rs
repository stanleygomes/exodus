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
        GitError::Auth(d) => (
            "O remoto pediu login e não havia senha nem chave. Configure uma chave SSH \
             ou um credential helper e tente de novo.",
            d.as_str(),
            Offer::Nothing,
        ),
        GitError::Rejected(d) => (
            "O remoto recusou o envio: ele tem commits que você não tem. Faça pull \
             e envie de novo.",
            d.as_str(),
            Offer::Nothing,
        ),
        GitError::Diverged(d) => (
            "Sua branch e a do remoto divergiram: não dá para só avançar.",
            d.as_str(),
            Offer::Rebase,
        ),
        GitError::Conflict(d) => (
            "Parou em conflito. Resolva os arquivos em Conflitos e marque como \
             resolvido.",
            d.as_str(),
            Offer::Nothing,
        ),
        GitError::NotMerged(d) => (
            "Essa branch tem commits que não estão em nenhuma outra. Apagar perde \
             esses commits.",
            d.as_str(),
            Offer::ForceDelete,
        ),
        GitError::NothingToDo(d) => ("Nada a fazer.", d.as_str(), Offer::Nothing),
        GitError::GitMissing => (
            "O git não está instalado (ou fora do PATH).",
            "",
            Offer::Nothing,
        ),
        GitError::NotARepository(d) => (
            "Esta pasta não é um repositório git.",
            d.as_str(),
            Offer::Nothing,
        ),
        GitError::WholeFileOnly(d) => (
            "Esse arquivo só vai inteiro (novo, apagado, renomeado ou binário): use \
             o stage, unstage ou descarte do arquivo todo.",
            d.as_str(),
            Offer::Nothing,
        ),
        GitError::Stale(d) => (
            "O repositório mudou enquanto a tela mostrava o estado antigo; nada foi \
             feito. Confira a lista atualizada e tente de novo.",
            d.as_str(),
            Offer::Nothing,
        ),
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
        title: "O git falhou.".to_owned(),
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
