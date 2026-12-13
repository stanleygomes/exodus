# exodus-core

Lógica sem interface do Exodus. Cada área é um módulo próprio em `src/`
(`config`, `keymap`, `detect`, `agents`, `hosts`, `notes`, `git`), com testes
que rodam sem GPUI e sem servidor gráfico.

Pode depender de `exodus-proto` (tipos e eventos do Rex). Não pode depender de
`exodus-term`, `exodus-app` nem de GPUI — checado em
`crates/exodus-app/tests/structure.rs`.
