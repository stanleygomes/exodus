# Exodus

Client desktop para Linux (Rust + GPUI) do Rex Server. Projeto independente da
Superlogical. O dono não lê Rust: **qualidade é o que a máquina checa**.

## Leia antes de mexer

| O quê | Doc |
| --- | --- |
| Plano, fases, metas de desempenho | [docs/PLAN.md](docs/PLAN.md) |
| Visual e interação | [docs/DESIGN.md](docs/DESIGN.md) |
| Regras de qualidade (a lei) | [docs/QUALITY.md](docs/QUALITY.md) |
| Marcos e critério de pronto | [docs/EXECUTION.md](docs/EXECUTION.md) |
| Protocolo do Rex | [docs/phase0/SPEC.md](docs/phase0/SPEC.md) |

## Estrutura (workspace do Cargo)

- `crates/exodus-proto`: protocolo Rex (control + data). Sem UI, sem GPU.
- `crates/exodus-term`: libghostty-vt (crate `ghostty-vt`, Zig 0.17) + API segura.
- `crates/exodus-app`: GPUI, binário `exodus`.
- `bench/` (desempenho), `tests/fixtures/` (tráfego gravado do Rex).
- **Dependências só descem:** `app -> term, proto`. `proto` e `term` não se
  conhecem (teste em `crates/exodus-app/tests/structure.rs`).

## Toolchain

Rust fixo em `rust-toolchain.toml`, Zig 0.17.1 em `~/.local/zig`. O `Makefile`
já põe `~/.cargo/bin` e `~/.local/zig` no `PATH`. Primeiro build baixa o
código da libghostty-vt (precisa de rede).

## `make check` é obrigatório (é o mesmo do CI)

`fmt --check` · `clippy -D warnings` · `test` · `cargo deny` · `cargo machete` ·
`typos`. Vermelho = não commita. Outros: `make run` (Rex real),
`make run-isolated` (Rex descartável), `make test`, `make fmt`, `make bench`,
`make help`.

## Lints (viram erro; `Cargo.toml` + `clippy.toml`)

- Sem `unwrap`/`expect`/`panic!` fora de teste: erro vira `Result`.
- `unsafe` só em `exodus-term/src/ffi/`, sempre com `// SAFETY:`.
- Função ≤ 60 linhas, complexidade cognitiva ≤ 15, arquivo ≤ 400 linhas.
- Sem `println!`/`eprintln!`/`dbg!`: log com `tracing`.
- Todo item `pub` documentado (`missing_docs`).
- Erros: `thiserror` nas libs, `anyhow` só no app.
- Dependência nova precisa de motivo no commit; licença só compatível com MIT
  (`deny.toml`, nunca GPL).

## Testes

- **Nunca contra o Rex do dono** (nem as sessões dele). Teste de integração
  sobe um server próprio e descartável:
  `rex server run --listen unix://<tmp>/rex.sock --state-dir <tmp> --restore=false --exit-empty`.
  Sem server próprio = teste falha, nunca cai no real.
- Protocolo também offline, com `tests/fixtures/`.

## Git

- Conventional Commits **em português**, imperativo, linha ≤ 72 caracteres
  (tipo e escopo inclusos), sem emoji, sem `Co-Authored-By`.
- Um commit por mudança lógica. `git add <arquivos>` (nunca `-A`).
- `master` sempre verde; push direto no `master`, nunca `--force`.

## Release
Só manual: Actions › `release` › Run workflow (versão vazia = automática pelos
Conventional Commits: feat → minor, fix/perf → patch, `!` → major). Atualiza o
`CHANGELOG.md` (commit no master), cria a tag
`vX.Y.Z`, a release com changelog e anexa o `.tar.gz` Linux (`bin/package.sh`).
`make release-preview` mostra o que sairia. **Não lançar antes da v1 fechada.**
