# Exodus

Client desktop Linux do Rex (Rust + GPUI). Projeto independente da
Superlogical. O dono não lê Rust: **qualidade é o que a máquina checa**.

## Docs

[Plano](docs/PLAN.md) · [Design](docs/DESIGN.md) ·
[Qualidade (a lei)](docs/QUALITY.md) ·
[Protocolo do Rex](docs/PROTOCOL.md)

## Estrutura

| Crate | Papel |
| --- | --- |
| `exodus-proto` | Protocolo Rex (control + data). Sem UI. |
| `exodus-term` | libghostty-vt (Zig 0.17) com API segura. |
| `exodus-core` | Lógica sem UI: config, atalhos, agentes, hosts, notas, git. |
| `exodus-cli` | CLI como API: argumentos, protocolo do socket, ferramentas locais. |
| `exodus-app` | GPUI, binário `exodus`. |

Dependências só descem (`app → cli → core → proto`, `app → term`), checado em
`crates/exodus-app/tests/structure.rs`. `bench/` mede desempenho;
`tests/fixtures/` guarda tráfego gravado do Rex.

## Comandos

- `make check`: fmt, clippy `-D warnings`, testes, `cargo deny`, machete e
  typos. É o CI: vermelho não commita.
- `make run-isolated` (Rex descartável), `make run` (Rex real), `make help`.
- `make clean-stale`: o cargo não apaga compilação velha e o `target/`
  enche o disco; isso tira só o que ele não usa mais.
- Toolchain fixo em `rust-toolchain.toml`, Zig 0.17.1 em `~/.local/zig` (o
  `Makefile` já põe no `PATH`).

## Regras de código (viram erro)

- Sem `unwrap`/`expect`/`panic!`, `println!`/`dbg!` fora de teste: use
  `Result` e `tracing`.
- `unsafe` só em `exodus-term/src/ffi/`, com `// SAFETY:`.
- Função ≤ 60 linhas, complexidade cognitiva ≤ 15, arquivo ≤ 400 linhas.
- Todo item `pub` documentado. `thiserror` nas libs, `anyhow` só no app.
- Texto de UI via `t!` com chave em `locales/en.toml` e `pt-BR.toml`.
- Dependência nova: motivo no commit, licença compatível com MIT (nunca GPL).

## Testes

- **Nunca contra o Rex do dono** nem as sessões dele. Integração sobe um
  server próprio:
  `rex server run --listen unix://<tmp>/rex.sock --state-dir <tmp> --restore=false --exit-empty`.
  Sem server próprio, o teste falha; nunca cai no real.
- Protocolo também offline, com `tests/fixtures/`.

## Git e release

- Conventional Commits em português, imperativo, linha ≤ 72 caracteres, sem
  emoji, sem `Co-Authored-By`. Um commit por mudança; `git add <arquivos>`.
- **Commit automático:** ao fechar cada mudança lógica com `make check`
  verde, commite sem pedir confirmação. Só commite o que você mexeu (nunca
  trabalho de outra sessão). Push só quando o dono pedir.
- `master` sempre verde, push direto, nunca `--force`.
- Release só manual (Actions › `release`); `make release-preview` mostra o que
  sairia. **Não lançar antes da v1 fechada.**
