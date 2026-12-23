//! Onde a skill do Exodus é instalada (`exodus skill install`): cada
//! agente lê a pasta de skills dele. `~/.agents/skills` é a do padrão
//! aberto (agentskills.io), lida pelo Codex e por vários outros, e entra
//! sempre que nenhum agente é escolhido.

use std::path::{Path, PathBuf};

/// Um agente com pasta de skills conhecida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillAgent {
    /// Claude Code: `~/.claude/skills`.
    Claude,
    /// Codex (e o padrão aberto): `~/.agents/skills`.
    Codex,
    /// Antigravity (`agy`): `~/.gemini/config/skills`.
    Antigravity,
    /// GitHub Copilot CLI: `~/.copilot/skills`.
    Copilot,
}

impl SkillAgent {
    /// Todos, na ordem da saída.
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Antigravity, Self::Copilot];

    /// O nome no `--agent`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "agy",
            Self::Copilot => "copilot",
        }
    }

    /// Lê um nome do `--agent` (aceita apelidos).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "claude" | "claude-code" => Self::Claude,
            "codex" | "agents" => Self::Codex,
            "agy" | "antigravity" => Self::Antigravity,
            "copilot" => Self::Copilot,
            _ => return None,
        })
    }

    /// Nome do produto, para gente.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Copilot => "GitHub Copilot",
        }
    }

    /// O `SKILL.md` do Exodus para este agente, em `home`.
    #[must_use]
    pub fn skill_file(self, home: &Path) -> PathBuf {
        home.join(self.skills_dir()).join("exodus").join("SKILL.md")
    }

    /// O agente parece instalado em `home` (a pasta dele existe)? O padrão
    /// aberto (`~/.agents`) também conta para o Codex.
    #[must_use]
    pub fn present(self, home: &Path, exists: impl Fn(&Path) -> bool) -> bool {
        exists(&home.join(self.marker())) || (self == Self::Codex && exists(&home.join(".agents")))
    }

    /// A pasta em `HOME` que diz que o agente está instalado.
    const fn marker(self) -> &'static str {
        match self {
            Self::Claude => ".claude",
            Self::Codex => ".codex",
            Self::Antigravity => ".gemini",
            Self::Copilot => ".copilot",
        }
    }

    /// A pasta de skills, relativa a `HOME`.
    const fn skills_dir(self) -> &'static str {
        match self {
            Self::Claude => ".claude/skills",
            Self::Codex => ".agents/skills",
            Self::Antigravity => ".gemini/config/skills",
            Self::Copilot => ".copilot/skills",
        }
    }
}

/// Os arquivos `SKILL.md` a gravar, com o rótulo de cada um. Sem
/// `agents` nem `dir`: os agentes achados em `home` (pela pasta deles) e
/// sempre o padrão aberto. Caminho repetido sai uma vez.
#[must_use]
pub fn targets(
    home: &Path,
    agents: &[SkillAgent],
    dir: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<(String, PathBuf)> {
    let chosen: Vec<SkillAgent> = if agents.is_empty() && dir.is_none() {
        SkillAgent::ALL
            .into_iter()
            .filter(|a| *a == SkillAgent::Codex || exists(&home.join(a.marker())))
            .collect()
    } else {
        agents.to_vec()
    };
    let mut out: Vec<(String, PathBuf)> = chosen
        .into_iter()
        .map(|a| (a.name().to_owned(), home.join(a.skills_dir())))
        .collect();
    out.extend(dir.map(|d| ("dir".to_owned(), d.to_path_buf())));
    let mut seen = Vec::new();
    out.retain(|(_, d)| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    out.into_iter()
        .map(|(label, d)| (label, d.join("exodus").join("SKILL.md")))
        .collect()
}

/// Grava o `SKILL.md` em `path`, criando as pastas.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::write(path, text)
}

/// Como está a skill num arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Igual à desta versão.
    Current,
    /// De outra versão do Exodus.
    Outdated,
    /// Não instalada.
    Missing,
}

/// O estado do `SKILL.md` em `path` comparado com `text`.
#[must_use]
pub fn state(path: &Path, text: &str) -> State {
    match std::fs::read_to_string(path) {
        Ok(t) if t == text => State::Current,
        Ok(_) => State::Outdated,
        Err(_) => State::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_escolha_instala_nos_achados_e_no_padrao() {
        let home = Path::new("/h");
        let got = targets(home, &[], None, |p| p == Path::new("/h/.claude"));
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["claude", "codex"]);
        assert_eq!(got[1].1, Path::new("/h/.agents/skills/exodus/SKILL.md"));
        let all = targets(home, &[], None, |_| true);
        assert_eq!(all.len(), 4);
        assert_eq!(
            all[2].1,
            Path::new("/h/.gemini/config/skills/exodus/SKILL.md")
        );
    }

    #[test]
    fn arquivo_estado_e_presenca() {
        let dir = tempfile::tempdir().unwrap();
        let path = SkillAgent::Claude.skill_file(dir.path());
        assert!(path.ends_with(".claude/skills/exodus/SKILL.md"));
        assert_eq!(state(&path, "a"), State::Missing);
        write(&path, "a").unwrap();
        assert_eq!(state(&path, "a"), State::Current);
        assert_eq!(state(&path, "b"), State::Outdated);
        assert!(SkillAgent::Claude.present(dir.path(), Path::is_dir));
        assert!(!SkillAgent::Copilot.present(dir.path(), Path::is_dir));
        assert!(SkillAgent::Codex.present(Path::new("/h"), |p| p.ends_with(".agents")));
    }

    #[test]
    fn escolha_e_pasta_valem_e_nao_repetem() {
        let home = Path::new("/h");
        let got = targets(
            home,
            &[SkillAgent::Copilot],
            Some(Path::new("/h/.copilot/skills")),
            |_| false,
        );
        assert_eq!(got.len(), 1);
        let only_dir = targets(home, &[], Some(Path::new("/x")), |_| true);
        assert_eq!(
            only_dir,
            [("dir".to_owned(), PathBuf::from("/x/exodus/SKILL.md"))]
        );
        for a in SkillAgent::ALL {
            assert_eq!(SkillAgent::parse(a.name()), Some(a));
        }
        assert_eq!(
            SkillAgent::parse("antigravity"),
            Some(SkillAgent::Antigravity)
        );
        assert_eq!(SkillAgent::parse("nada"), None);
    }
}
