# Qualidade e organização — regras do repo

O dono não lê Rust. Então **qualidade não pode depender de revisão humana do
código**: toda regra aqui é checada por máquina (`make check` + CI) e reprova o
build. Regra que não dá pra automatizar não entra.

## Estrutura (workspace do Cargo)

```
exodus/
├── Cargo.toml            # workspace: versões, lints e perfis num lugar só
├── Cargo.lock            # versionado (é app, não lib)
├── rust-toolchain.toml   # versão fixa do Rust
├── Makefile              # make check / run / bench / fmt
├── AGENTS.md  README.md  LICENSE (MIT)
├── crates/
│   ├── exodus-proto/     # protocolo Rex: control + data. Sem UI, sem GPU.
│   ├── exodus-term/      # libghostty-vt: build (Zig) + FFI + API segura
│   ├── exodus-core/      # lógica sem UI: config, atalhos, detecção, agentes, hosts, notas, git
│   └── exodus-app/       # GPUI: janela, lateral, terminal, configurações
├── bench/                # benchmarks de desempenho (§6 do PLAN)
├── tests/fixtures/       # tráfego gravado do Rex (Fase 0) para testes offline
└── docs/
```

**Dependências só descem:** `app → core, term, proto`; `core → proto`.
`proto` e `term` não se conhecem; nenhum dos três sabe que existe UI (`core`
não usa GPUI: compila e testa rápido). Checado por teste (`cargo metadata`).

## Checagens automáticas (`make check` = CI)

| Ferramenta | O que barra |
| --- | --- |
| `cargo fmt --check` | formatação fora do padrão (formatação é 100% automática) |
| `cargo clippy -- -D warnings` | o linter oficial; qualquer aviso reprova |
| `cargo test` | testes unitários e de integração |
| `cargo deny` | licença incompatível com MIT, dependência com falha de segurança, duplicada ou de fonte estranha |
| `cargo machete` | dependência declarada e não usada |
| `typos` | erro de digitação em código e docs |
| `gitleaks` | segredo no diff (o genesis já instala o hook) |

## Regras de código (lints do workspace, viram erro)

- **Sem `unwrap()`/`expect()`/`panic!`** fora de testes: erro vira `Result` e
  aparece pro usuário, o app não fecha sozinho.
- **`unsafe` só em `exodus-term/src/ffi/`**, cada bloco com comentário
  `// SAFETY:` explicando por que é seguro (lint `undocumented_unsafe_blocks`).
- Erros: `thiserror` nas crates de biblioteca, `anyhow` só no `main` do app.
- Tamanho: função ≤ 60 linhas (`too_many_lines`), arquivo ≤ 400 linhas (teste
  próprio), complexidade cognitiva ≤ 15.
- Nada de `println!` — log com `tracing`, desligado por padrão.
- Docs: todo item `pub` com comentário (`missing_docs`).
- Poucas dependências: cada uma nova precisa de motivo no commit.
  GPUI travado na versão do crates.io (`Cargo.lock`).

## Testes

- **Nunca contra o Rex do dono.** Cada teste de integração sobe um rex server
  próprio e descartável:
  `rex server run --listen unix://<tmp>/rex.sock --state-dir <tmp> --restore=false --exit-empty`
  — outro socket, outro estado, morre sozinho. Sem servidor próprio = teste
  falha, nunca cai no servidor real.
- Protocolo também testado offline, com o tráfego gravado na Fase 0.
- Desempenho é teste: benchmark que piora além da meta reprova.

## Organização do trabalho

- Commits pequenos, Conventional Commits em português, um por mudança lógica.
- `master` sempre verde: CI no GitHub Actions roda `make check` em todo push.
- `AGENTS.md` na raiz (curto, ≤ 80 linhas) com estas regras, pra qualquer agente
  que mexer depois seguir o mesmo padrão.
- Ao fim de cada fase: revisão por um agente independente (sem o contexto de
  quem escreveu) e correção do que ele achar, antes de seguir.

## Como o dono acompanha sem ler Rust

O relatório da manhã (`docs/REPORT.md`) traz, em português e sem jargão:
o que funciona (com prints), números de desempenho contra as metas, resultado do
`make check`, o que falhou e por quê. Se `make check` está verde, o código passou
por todas as regras acima.
