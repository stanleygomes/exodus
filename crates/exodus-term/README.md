# exodus-term

Motor de terminal do Exodus: API segura sobre a libghostty-vt (crate
`ghostty-vt` 0.9.0+ghostty-vt.1.0.1, Zig 0.17). Sem UI, sem GPU, sem
`unsafe`.

## Snapshot do Rex: plano A funciona

O Rex 1.0.1 (API 31) manda no início do data stream um snapshot `GHOSTSNP`
v1. O decoder da `ghostty-vt` lê esse snapshot direto, sem conversão: o
teste `tests/rex_snapshot.rs` restaura o snapshot gravado de um server
isolado, alimenta o resto do stream e o texto da tela (histórico + tela)
bate linha a linha com o `rex capture` do mesmo bloco, nas telas normal e
alternativa. Cores (paleta, 256, truecolor), negrito, itálico, sublinhado,
reverso e caracteres largos (CJK, emoji) também conferem. Plano B
(`terminal.format` em vt) não foi necessário.

## Uso

```rust
let mut term = Term::new(80, 24, 10_000_000)?; // scrollback em bytes
term.restore_snapshot(&snapshot_bytes)?;       // GHOSTSNP do data stream
term.feed(&vt_bytes);                          // cada pedaço de VT cru
let frame = term.frame()?;                     // uma vez por quadro
for &y in frame.dirty_rows() { /* redesenha frame.rows()[y] */ }
```

- `Term`: `new`, `feed`, `restore_snapshot` (devolve bytes usados),
  `encode_snapshot`, `resize`, `set_theme`, `frame`, `take_events`, `title`,
  `size`, `scroll`/`scroll_to_top`/`scroll_to_bottom`, `scrollbar`,
  `screen_text`, `mouse_tracking`, `alt_screen`, `select`/`select_all`/`clear_selection`/`selection_text`.
- `Frame`: `rows()` (cada `Row` com `cells()`), `dirty_rows()`,
  `is_full_redraw()`, `cursor()`, `foreground()`/`background()`.
- `Cell`: `ch`, `fg`/`bg` já em RGB (reverso aplicado), `flags`
  (`CellFlags`: negrito, itálico, sublinhado, largo, espaçador, fundo padrão,
  selecionado...). Grafema de vários codepoints: `row.cluster(&cell)`.

## Regras para quem usa

- **Thread:** `Term` é `!Send`/`!Sync` (a libghostty-vt não é thread-safe).
  Vive na thread da UI; a rede manda os bytes por canal.
- **Bytes do stream:** `restore_snapshot` com os bytes depois do WELCOME até o
  primeiro `ESC _ rex1;<nonce>;` (bytes a mais são ignorados). O resto vai para
  `feed`. Os APCs `rex1` não mudam nada na grade: quem os interpreta (proto
  ou app) chama `resize`/`set_theme` **na mesma posição do stream** (corte o
  `feed` no APC), senão os bytes seguintes são lidos no tamanho errado.
- **Respostas a consultas** (DA, DSR) são descartadas: quem responde ao app
  é o emulador do servidor.
- **Dirty:** cada `frame()` limpa o estado; linha fora de `dirty_rows()`
  está igual à do quadro anterior. A linha que o cursor deixou também vem suja.

## Desempenho (`--release`, i7-1185G7)

`cargo test -p exodus-term --release --test bench -- --ignored --nocapture`

| Medida | Resultado |
| --- | --- |
| `feed` de 50 MB de saída colorida (300x80, blocos de 64 KB) | ~155 MB/s |
| `frame()` com as 80 linhas sujas (300x80, cores por célula) | ~1,3 ms |
| `frame()` sem mudança | < 0,001 ms |
