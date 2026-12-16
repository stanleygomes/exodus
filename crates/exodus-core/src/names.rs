//! Nomes aleatórios para sessões novas (dono, 2026-12-16: "aquele padrão
//! que mistura palavras com hífen", como os do Docker): substantivo e
//! adjetivo em português, sem acento, `lobo-veloz`. Os adjetivos não
//! mudam com o gênero, então a concordância nunca sai errada.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// Substantivos (minúsculos, sem acento).
const NOUNS: &[&str] = &[
    "rio", "vento", "lobo", "sol", "lua", "mar", "pedra", "folha", "nuvem", "raio", "fogo", "gelo",
    "areia", "onda", "serra", "vale", "bosque", "farol", "cometa", "estrela", "coruja", "raposa",
    "tigre", "corvo", "urso", "gato", "peixe", "cedro", "pinho", "musgo", "orvalho", "trilha",
    "ponte", "porto", "ilha", "lago", "campo", "jardim", "cristal", "quartzo", "granito", "coral",
    "eco", "pluma", "brasa", "neblina", "aurora", "norte", "rocha", "duna", "noite", "sombra",
    "luz", "chuva", "neve", "brisa", "jaguar", "tucano", "arara", "bambu", "cacto", "oliva",
    "cereja",
];

/// Adjetivos que servem para masculino e feminino.
const ADJECTIVES: &[&str] = &[
    "azul",
    "verde",
    "leve",
    "forte",
    "feliz",
    "veloz",
    "sutil",
    "gentil",
    "firme",
    "breve",
    "livre",
    "nobre",
    "doce",
    "alegre",
    "audaz",
    "tenaz",
    "sagaz",
    "fiel",
    "cinza",
    "prata",
    "quente",
    "suave",
    "grande",
    "constante",
    "brilhante",
    "valente",
    "prudente",
    "paciente",
    "contente",
    "radiante",
    "elegante",
    "humilde",
    "vibrante",
    "ardente",
    "celeste",
    "silvestre",
    "campestre",
    "rebelde",
    "solene",
    "perene",
    "fugaz",
    "capaz",
    "jovem",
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
/// `substantivo-adjetivo`; se os pares sorteados estão todos usados, uma
/// terceira palavra (`lobo-veloz-norte`) e, no limite, um número.
#[must_use]
pub fn session_name(taken: &[&str], seed: u64) -> String {
    let used = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    let mut rng = Rng(seed);
    for _ in 0..TRIES {
        let name = format!("{}-{}", rng.pick(NOUNS), rng.pick(ADJECTIVES));
        if !used(&name) {
            return name;
        }
    }
    for _ in 0..TRIES {
        let name = format!(
            "{}-{}-{}",
            rng.pick(NOUNS),
            rng.pick(ADJECTIVES),
            rng.pick(NOUNS)
        );
        if !used(&name) {
            return name;
        }
    }
    let base = format!("{}-{}", rng.pick(NOUNS), rng.pick(ADJECTIVES));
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
            assert!(NOUNS.contains(&parts[0]) && ADJECTIVES.contains(&parts[1]));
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
