# exodus-app

Binário `exodus`: janela GPUI (0.3, travado) com um terminal do Rex. M3 =
um terminal só; a lateral e as abas (M5) entram em `app/` sem mexer no
terminal.

## Rodar

```sh
make run                 # rex server isolado e descartável (/bin/sh)
EXODUS_SHELL=/bin/zsh make run
make run-rex             # o Rex de verdade (socket local), release
exodus --endpoint unix:///abs/rex.sock --session <id|rótulo>
```

Sem `--session`: a primeira sessão; sem nenhuma, cria `exodus` com o shell
de login. Log: `EXODUS_LOG=debug`. Tempo de pintura por quadro:
`EXODUS_TRACE_FRAMES=1` (p50/p99/max no log a cada 2 s).

## Estrutura

| Pasta | O quê |
| --- | --- |
| `src/connection/` | cola proto ↔ term sem UI: escolher sessão/bloco, aplicar o stream no `Term`, tema (texto → `Rgb`) |
| `src/terminal_view/` | a vista: `link.rs` (tarefas de rede, reconexão), `element.rs` + `cache.rs` (pintura), `runs.rs` (linha → trechos), `input.rs`/`keys.rs`/`ime.rs` (entrada), `selection.rs`, `metrics.rs`, `font.rs` |
| `src/app/` | janela: fundo, cartão inset, cabeçalho com título e estado |
| `src/trace.rs` | p50/p99 do quadro (base do M4) |

## Como desenha (desempenho)

- O `Term` (`!Send`) fica na thread da UI. O stream chega por canal; uma
  tarefa junta lotes (até 512 eventos / 2 MB), aplica e chama `cx.notify()`
  uma vez por lote, depois devolve a vez ao executor (a UI desenha entre
  lotes). Parado = nenhum redesenho, nenhum timer (cursor não pisca).
- Cache por linha da grade: só as linhas de `Frame::dirty_rows()` são
  moldadas de novo (`shape_line` com `force_width` = largura da célula,
  ligaduras desligadas). Caractere largo: o grafema + um espaço na coluna
  do espaçador mantêm o alinhamento.
- Fundo: um retângulo por trecho de mesma cor (fundo padrão não pinta).
- Cursor: bloco (com o caractere redesenhado na cor do fundo), barra,
  sublinhado; vazado sem foco.

## Entrada

- Tecla → `client.key`. O GPUI dá o nome da tecla no layout (`a`, `!`,
  `enter`), não o código físico: `keys.rs` converte assumindo o layout US
  (`!` → `digit_1` + shift). Layout não-US pode mandar código físico
  errado; o `text` vai certo.
- Atalhos do app: Ctrl+Shift+C copia a seleção, Ctrl+Shift+V cola
  (`block.event` paste; bracketed paste é do server). O resto vai cru.
- IME/compose: texto confirmado vai como tecla com `text`
  (`EntityInputHandler`); o texto em composição ainda não aparece na tela.
- Mouse: arrastar seleciona (duplo clique = palavra, triplo = linha); soltar
  copia para a seleção primária. Se o programa ligou o mouse, os eventos vão
  por `block.event` `mouse`/`wheel` (Shift força a seleção local). Roda: no
  histórico local; na tela alternativa ou com mouse ligado, vai pro programa.
- Foco/ativação da janela → `own_block` (Take) → `terminal.resize` com a
  grade que cabe (respiro de 12 px), com debounce de 60 ms. Tamanho vindo de
  outro dono: desenha no tamanho do server (sobra = fundo; falta = corta).

## Reconexão

- Queda do data stream: o proto retoma sozinho do byte exato. Stream
  encerrado (`ReconnectRequired`/falha/`Resync`): pede ticket novo e reabre
  (snapshot novo substitui o estado; o quadro antigo fica na tela até lá).
  Cabeçalho mostra "reconectando…".
- Queda do control: reconecta com o `reconnect_token`, reanexa e reabre.

## Pegadinhas do GPUI 0.3 (para o M5)

- `IntoElement` já vem implementado para todo `Element`: não implemente.
- Pintar precisa de `&mut App`, então não dá para ler a entidade e pintar
  ao mesmo tempo: o cache sai da vista (`mem::take`) e volta depois.
- `Task<Result<..>>::detach_and_log_err` precisa do trait `TaskExt` no
  escopo; `cx.background_spawn` precisa de `AppContext`.
- `on_scroll_wheel`/`ScrollWheelEvent` estão obsoletos: use `on_scroll` /
  `ScrollEvent`. `ScrollDelta::Lines` positivo = rolar para cima.
- O GPUI tira o Shift de símbolos (`shift-1` chega como `!` sem shift).
- No Wayland, tecla com `key_char` e sem Ctrl/Alt vai também para o input
  handler se o evento propagar: `cx.stop_propagation()` no `on_key_down`.
- Tarefa que fica com dados prontos no canal nunca devolve a vez ao
  executor: precisa de um `yield_now` entre lotes.

## Pendências conhecidas

- Barra de título própria (client-side decorations): ainda a do sistema.
- Formato de `block.event` `mouse`/`wheel` não está no `llms.txt`; achado
  testando (rex 1.0.1): `{action: press|release|motion, button: left|right|
  middle, x, y (células, 0 = canto), mods}` e `{delta_x, delta_y,
  delta_mode: pixel|line|page, x, y, mods}`. Campo desconhecido é ignorado
  em silêncio. O botão esquerdo só chega ao programa se o client for dono
  do bloco (direito e roda chegam sempre). Teste: `tests/connection.rs`.
- Cursor piscante e texto em composição do IME não são desenhados.
- Layout de teclado não-US: código físico aproximado (ver Entrada).
