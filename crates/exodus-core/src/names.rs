//! Nomes aleatórios para sessões novas (dono, 2026-12-16: "aquele padrão
//! que mistura palavras com hífen", como os do Docker): adjetivo e
//! substantivo em inglês (dono: palavras em inglês), `brave-tiger`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// Adjetivos (minúsculos, só ASCII).
const ADJECTIVES: &[&str] = &[
    "amber", "ancient", "bold", "brave", "bright", "calm", "clever", "cosmic", "crisp", "curious",
    "daring", "eager", "electric", "fancy", "fearless", "gentle", "golden", "happy", "hidden",
    "humble", "jolly", "keen", "kind", "lively", "lucky", "lunar", "mellow", "misty", "noble",
    "polar", "proud", "quick", "quiet", "rapid", "rustic", "silent", "silver", "sleepy", "smooth",
    "solar", "steady", "swift", "tidy", "vivid", "wild", "wise", "witty", "zesty",
];

/// Substantivos.
const NOUNS: &[&str] = &[
    "badger", "bear", "breeze", "brook", "canyon", "cedar", "comet", "coral", "crane", "dune",
    "eagle", "ember", "falcon", "fern", "fjord", "forest", "fox", "glacier", "harbor", "hawk",
    "heron", "island", "lagoon", "lake", "lynx", "maple", "meadow", "meteor", "moon", "nebula",
    "oak", "ocean", "orbit", "otter", "owl", "panda", "pine", "planet", "raven", "reef", "river",
    "rocket", "sparrow", "spruce", "summit", "tiger", "valley", "willow", "wolf",
];

/// Tentativas de achar um par livre antes de juntar uma terceira palavra.
const TRIES: usize = 32;

/// Um número aleatório (a semente aleatória da biblioteca padrão; não
/// serve para segredo, só para variar nomes).
#[must_use]
pub fn random_seed() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Um gerador simples (xorshift) a partir de `seed`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        let i = usize::try_from(self.next() % list.len() as u64).unwrap_or(0);
        list.get(i).copied().unwrap_or("x")
    }
}

/// Um nome que não está em `taken` (sem diferenciar maiúsculas):
/// `adjetivo-substantivo`; se os pares sorteados estão todos usados, uma
/// terceira palavra (`brave-tiger-moon`) e, no limite, um número.
#[must_use]
pub fn session_name(taken: &[&str], seed: u64) -> String {
    let used = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    let mut rng = Rng(seed);
    for _ in 0..TRIES {
        let name = format!("{}-{}", rng.pick(ADJECTIVES), rng.pick(NOUNS));
        if !used(&name) {
            return name;
        }
    }
    for _ in 0..TRIES {
        let name = format!(
            "{}-{}-{}",
            rng.pick(ADJECTIVES),
            rng.pick(NOUNS),
            rng.pick(NOUNS)
        );
        if !used(&name) {
            return name;
        }
    }
    let base = format!("{}-{}", rng.pick(ADJECTIVES), rng.pick(NOUNS));
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|n| !used(n))
        .unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formato_de_duas_palavras_sem_acento() {
        for seed in 1..200 {
            let name = session_name(&[], seed);
            let parts: Vec<&str> = name.split('-').collect();
            assert_eq!(parts.len(), 2, "{name}");
            assert!(ADJECTIVES.contains(&parts[0]) && NOUNS.contains(&parts[1]));
            assert!(name.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
        }
    }

    #[test]
    fn mesma_semente_mesmo_nome_e_varia_com_a_semente() {
        assert_eq!(session_name(&[], 42), session_name(&[], 42));
        let names: std::collections::HashSet<String> =
            (1..50).map(|s| session_name(&[], s * 7919)).collect();
        assert!(names.len() > 30, "pouca variação: {}", names.len());
    }

    #[test]
    fn nao_repete_nome_usado() {
        let first = session_name(&[], 7);
        let upper = first.to_uppercase();
        let second = session_name(&[upper.as_str()], 7);
        assert_ne!(second.to_lowercase(), first);
    }

    #[test]
    fn listas_sem_repeticao_e_sem_acento() {
        for list in [NOUNS, ADJECTIVES] {
            let set: std::collections::HashSet<_> = list.iter().collect();
            assert_eq!(set.len(), list.len());
            assert!(
                list.iter()
                    .all(|w| w.chars().all(|c| c.is_ascii_lowercase()))
            );
        }
    }
}
