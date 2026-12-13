# exodus-app

Binário `exodus`: janela GPUI (0.3, travado) com a casca do Rex (M5):
barra de título própria, lateral host → sessões → abas, um terminal por
aba num cartão inset e o painel direito recolhível (Git, M11 · Notas, M10).
Várias máquinas (M8): a máquina local e os hosts remotos da lista do
Rex, cada um com sua conexão.

## Rodar

```sh
make run                 # o Rex de verdade (socket local), release
make run-isolated        # rex server isolado e descartável (/bin/sh)
EXODUS_SHELL=/bin/zsh make run-isolated
exodus --endpoint unix:///abs/rex.sock --session <id|rótulo>
```

Sem `--session`: a primeira sessão; sem nenhuma, cria `exodus` com o shell
de login. Abas e sessões novas usam o shell de login do server. Log: `EXODUS_LOG=debug`. Tempo de pintura por quadro:
`EXODUS_TRACE_FRAMES=1` (p50/p99/max no log a cada 2 s).

## Estrutura

| Pasta | O quê |
| --- | --- |
| `src/fleet/` | várias máquinas **sem GPUI**: `book.rs` (lista do Rex principal, plano de conexões, edição com releitura no conflito), `endpoints.rs` (`endpoints` → `https://`, o primeiro que responder), `link.rs` (erro → texto humano, espera da próxima tentativa) |
| `src/connection/` | cola proto ↔ term sem UI: escolher sessão/bloco, aplicar o stream no `Term`, tema (texto → `Rgb`) |
| `src/terminal_view/` | a vista: `link.rs` (stream), `control.rs` (eventos, dono, reconexão), `retry.rs`/`resize.rs` (políticas sem UI, testadas), `element.rs` + `cache.rs` (pintura), `runs.rs`, `input.rs`/`keys.rs`/`ime.rs`/`paste.rs` (entrada; `ime.rs` também pinta o preedit), `blink.rs` (timer do pisca), `selection.rs`, `metrics.rs`, `font.rs`, `find/` (busca, Ctrl+Shift+F) |
| `src/workspace/` | modelo da lateral **sem GPUI** (testado sem janela): `apply.rs` (eventos, views, dados da aba), `icons.rs` (`exodus-core::detect` + `list_dir`), `order.rs` (Manual/Nome/Atividade, arrastar), `view.rs` (view do Rex → abas), `panes.rs` (painéis de abas com splits), `editors.rs` (abas locais), `requests.rs` (fila por sessão), `find.rs` (busca global), `net.rs` (pedidos de cada efeito e ações com desfazer), `agents.rs` (eventos → `exodus-core::agents`, Ctrl+Shift+J), `elapsed.rs` (textos de tempo) |
| `src/app/` | a janela: `hub.rs` (um control por host), `fleet.rs` (lista de hosts, remotos, tela Hosts), `tabs.rs` (vistas vivas), `editors.rs` (abas de editor na casca), `path_open.rs` (caminho clicado no terminal), `actions.rs` (atalhos e cliques), `chrome.rs` (decoração própria), `sidebar.rs`/`rows.rs`/`pane.rs`, `tabstrip.rs` + `strip_tip.rs` (barra de abas), `badge.rs` (ícone da aba, empilhado com splits), `pane_menu.rs` (menu dos painéis), `drag.rs`, `card.rs`, `hidden.rs` (aba escondida que pesa), `confirm.rs`/`quit.rs`, `settings_link.rs`, `panel.rs` (painel: abrir, borda, config), `search.rs`, `menu.rs`, `theme.rs` + `theme/light.rs` (tokens, regras do vidro, modo claro), `keys.rs`, `tour.rs`, `agents.rs` (notificações, dock, histórico, relógio), `attention.rs`, `history_tip.rs` |
| `src/text_edit/` | editor de texto reutilizável (notas e o editor de arquivos). Sem GPUI: `buffer.rs` (rope, diário de trocas), `model.rs` + `history.rs` (várias seleções, transações, desfazer), `edit.rs`, `ops.rs` (comentar, mover/duplicar linha, recuo, Ctrl+D, ir para linha), `search.rs`, `measure.rs` (larguras: mono por caractere, proporcional pela linha moldada), `layout.rs` (quebra **incremental por linha**), `highlight.rs` (trait do realce), `keys.rs`. GPUI: `view.rs`, `commands.rs`, `input.rs`, `ime.rs`, `element.rs`, `gutter.rs` (números e marcas do git), `blink.rs` (pisca do cursor) |
| `src/editor/` | abas de editor (M12). Sem GPUI: `lang.rs` (linguagem pelo nome/shebang), `syntax/` (tree-sitter: gramáticas sob demanda, captura → cor do tema, realce incremental), `file.rs` (ler/gravar, binário, grande, mudança de fora), `saved.rs` (lista salva), `path_link.rs` (caminhos na tela do terminal), `keys.rs` (mapa `editor.*` → comando), `changes.rs` (diff e marcas do git). GPUI: `tab.rs` (a aba), `actions.rs` (salvar, vigiar, avisos), `find_bar.rs` (Ctrl+F/H/G), `diff_pane.rs` + `diff_rows.rs` ("ver mudanças"), `style.rs` |
| `src/notes/` | notas globais: `state.rs` (camada sem GPUI sobre `exodus-core::notes`), `markdown.rs` (realce), `preview.rs` (pulldown-cmark → blocos), `watch.rs` (notify), `index.rs` (busca global), vista em `view.rs`/`list.rs`/`page.rs` |
| `src/git_panel/` | aba Git (M11). Sem GPUI: `target.rs` (repositório da aba focada), `groups.rs`, `diff_model.rs` + `words.rs` (linhas, seleção, palavras alteradas), `ops.rs` (cada mudança como dado), `snapshot.rs`, `history.rs`, `branches.rs`, `message.rs` (contador de 72), `human.rs` (erros em português), `watch.rs`; testes em `tests.rs`. GPUI: `view.rs`, `tasks.rs` (git em thread de fundo), `render.rs` e um `*_view.rs` por tela |
| `src/panel/` | painel direito: `PanelView` (abas Git · Notas) e `width.rs` (limites, arrasto, decisão do resize) |
| `src/notify/` | notificações nativas e contador da dock: `center.rs` (lógica atrás da trait `DesktopBus`), `dbus.rs` (zbus) |
| `src/settings/` | Configurações (M7). Sem GPUI: `store.rs` (config ao vivo), `themes.rs` (embutidos + Ghostty), `look.rs` (fonte/tema/cursor dos terminais), `shortcuts.rs` (tela Atalhos), `import.rs` (prévia do "Importar do VS Code"), `edit.rs` (cada controle = um `Edit`), `host_form.rs` (linhas e formulário da tela Hosts). Com GPUI: `hosts.rs` (ponte casca ↔ tela Hosts), `live.rs` (entidade + globais), `window.rs` + `window/` (uma página por categoria), `widgets.rs` |
| `src/power/` | impedir suspensão: `wanted` (Nunca/Agente/Sempre), `Guard` atrás da trait `InhibitBus`, `portal.rs` (zbus: portal `Inhibit` + logind) |
| `src/glass/` | vidro Automático: `wayland.rs` (globais do compositor), `gnome.rs` (extensões pelo D-Bus do Shell), `translucent` |
| `src/icons.rs` | glifos do Simple Icons (`assets/simple-icons/`) e do Devicon (`assets/devicon/`) por id do `exodus-core::detect`; licenças no `LICENSE.md` de cada pasta, que vai junto nos pacotes |
| `src/blink.rs` | fase do cursor piscante (terminal e editor), sem GPUI |
| `src/trace.rs` | p50/p99 do quadro (base do M4) |

## Como desenha (desempenho)

- O `Term` (`!Send`) fica na thread da UI. O stream chega por canal; uma
  tarefa junta lotes (até 512 eventos / 2 MB), aplica e chama `cx.notify()`
  uma vez por lote, depois devolve a vez ao executor (a UI desenha entre
  lotes). Parado = nenhum redesenho e nenhum timer; o único timer é o do
  cursor piscante, e só com a janela ativa e o terminal focado.
- Cache por linha da grade: só as linhas de `Frame::dirty_rows()` são
  moldadas de novo (`shape_line` com `force_width` = largura da célula,
  ligaduras desligadas). Caractere largo: o grafema + um espaço na coluna
  do espaçador mantêm o alinhamento.
- Fundo: um retângulo por trecho de mesma cor (fundo padrão não pinta).
- Cursor: bloco (com o caractere redesenhado na cor do fundo), barra,
  sublinhado; vazado sem foco (ou com a janela inativa). `cursor_blink`:
  pisca a cada 600 ms (`blink.rs`, fase em `crate::blink`); tecla, saída
  e preedit reacendem; cursor escondido pelo programa ou fora da tela
  solta o timer, que volta no próximo quadro em que ele aparecer.

## Entrada

- Tecla → `client.key`. O GPUI dá o nome da tecla no layout (`a`, `!`,
  `enter`), não o código físico: `keys.rs` converte assumindo o layout US
  (`!` → `digit_1` + shift). Layout não-US pode mandar código físico
  errado; o `text` vai certo.
- Atalhos do app: Ctrl+Shift+C copia a seleção, Ctrl+Shift+V cola
  (`block.event` paste, em pedaços de 256 KB que cabem no limite de 1 MiB
  da mensagem, na ordem). Bracketed paste é do server, que troca o ESC de
  um `ESC[201~` colado por espaço (`tests/edges.rs`). O resto vai cru.
- IME/compose: texto confirmado vai como tecla com `text`
  (`EntityInputHandler`); o texto em composição sai sublinhado a partir
  do cursor (fundo do terminal por baixo, barra no fim) e
  `bounds_for_range` põe a caixa de candidatos sobre o trecho pedido
  (`ime::columns_before`: UTF-16 → colunas, largo = 2; testado).
- Mouse: arrastar seleciona (duplo clique = palavra, triplo = linha); soltar
  copia para a seleção primária. Se o programa ligou o mouse, os eventos vão
  por `block.event` `mouse`/`wheel` (Shift força a seleção local). Roda: no
  histórico local; na tela alternativa ou com mouse ligado, vai pro programa.
- Janela ativa **e** terminal com foco → `own_block` (Take); sem isso não
  rouba o bloco de quem está usando. Como dono: `terminal.resize` com a
  grade que cabe (respiro de 12 px), debounce de 60 ms com geração própria;
  se o server ficar noutro tamanho, pede de novo (até 2 vezes). Quem não é
  dono: desenha no tamanho do server (sobra = fundo; falta = corta).
- Mouse para o programa: `motion` só ao mudar de célula; roda/touchpad
  acumula frações e manda linhas inteiras.

## Buscar no terminal (Ctrl+Shift+F)

- Ação `terminal.find` do mapa de atalhos do `exodus-core` (padrão
  Ctrl+Shift+F; a casca deixa essa ação com o terminal). Barra flutuante
  no topo do cartão com o vidro desenhado dos flutuantes (tokens de
  `app/theme.rs`); o campo é opaco.
- Com a barra aberta o teclado vai para ela: Enter/F3 = próxima (mais
  antiga, para cima), Shift+Enter/Shift+F3 = anterior, Esc fecha, Alt+C
  liga maiúsculas exatas, Ctrl+Shift+V cola no campo. Seleção de uma linha
  vira o texto ao abrir. Contagem "1 de 17" (1 = a mais nova).
- Destaque: todas em amarelo translúcido, a atual em laranja, por baixo do
  texto; ir para uma ocorrência rola até ela (centraliza se fora da tela).
- Busca incremental numa tarefa (4 passos da libghostty-vt por rodada,
  ~3 ms no pior caso com 16 mil linhas, 4 ms de pausa): histórico grande
  não trava o quadro. As ocorrências são lidas no fim da busca. Saída nova com a
  barra aberta atualiza com debounce de 120 ms, sem mudar a atual nem o
  scroll. Lógica sem GPUI em `find/state.rs` e `find/keys.rs` (testada).
- Campo simples: o texto entra no fim e Backspace apaga o último (sem
  mover cursor, sem selecionar no campo). Sem regex.

## Reconexão

- Queda do data stream: o proto retoma sozinho do byte exato. Stream
  encerrado (`ReconnectRequired`/falha/`Resync`/erro no lote): pede ticket
  novo e reabre com o recuo de `retry.rs` (snapshot novo substitui o
  estado). Cabeçalho: "reconectando…"; 10 falhas seguidas (stream que
  durou 5 s zera) ou sessão/bloco sumido = fechado, com o erro.
- Queda do control: reconecta com o `reconnect_token`, reanexa e reabre;
  teclas digitadas no meio ficam numa fila (256) e vão no reanexo.
- `Gap`/`Overflow` do control: relê `session.view`, título e processo.
  Na casca, reconectar ou perder eventos relê a lista de sessões e os
  dados de todas as abas com bloco (processo, pasta, título e
  `program_status`): agente que mudou durante a queda não fica preso.
- Motor do terminal não iniciou: o erro aparece no cartão (o app fica).

## Casca (M5)

- **Dados ao vivo:** um control por host assina tudo (`session.attach_all`
  com `event_scope: all`) e anexa cada sessão (fechar/destruir exige estar
  anexado: 409 `conflict`). Eventos → `Workspace::apply_event` → efeitos
  (`session.view`, `terminal.process/pwd/title/program_status`,
  `list_dir`) → `apply_outcome`. `session.attach`/`view` passam pela fila
  do host (`workspace::requests`): um por sessão, o do meio guarda o mais
  forte (Attach vence View), Attach que falha é refeito 3 vezes e cada
  conexão é uma geração (resposta do control antigo é ignorada).
  Mudança de outro client aparece pelo evento; nada de polling.
- **Terminais:** a vista usa o control da casca (`TerminalView::new_shared`,
  `terminal_view/hub.rs`); a casca repassa os eventos da sessão e a
  reconexão. Vista criada na primeira visita; ficam vivas as 8 mais
  recentes (`tabs::MAX_LIVE_TERMINALS`; cada `Term` com histórico custa
  ~11 MB), a que sai solta o `Term` e volta com snapshot. Aba escondida
  fica fora da árvore e não desenha, mas aplica o stream na thread da UI:
  a que passa de 150 ms/s (`yes` tomava ~70% da thread) é solta e volta
  com snapshot (`app/hidden.rs`). A checagem (1 s) só roda enquanto
  alguma escondida recebe saída; o primeiro lote depois disso a religa. A lateral é uma vista em cache
  (`app/pane.rs`): os lotes do terminal não a refazem. Troca medida no
  log: `troca de aba us=`.
  `EXODUS_TOUR=1` visita todas as abas e loga RSS e vistas vivas.
- **Atalhos:** `exodus-core::keymap` (com `[keybindings]` do config) num
  `capture_key_down` da raiz, antes do terminal: nova aba, fechar
  (desfazível: `undoable` + `client.undo_close`), reabrir (sem tecla
  padrão no keymap; botão ↺ no rodapé), nova sessão, próxima/anterior,
  Alt+1..9 (vai ao programa se ele está na tela alternativa), busca
  (Ctrl+Shift+K), lateral (Ctrl+Shift+B). Repetição de tecla segurada é
  engolida (segurar Ctrl+Shift+W não fecha em cascata). Configurações
  (Ctrl+,) e zoom da fonte também são da casca; copiar/colar e buscar
  continuam no terminal (pelo mesmo mapa ativo).
- **Última aba:** com `close_last = "close-session"`, fechar pede
  confirmação (`app/confirm.rs`) e manda `session.destroy` com
  `undoable`; o Rex guarda a sessão inteira (tudo rodando) ~1 min e o
  `client.undo_close` a devolve com o mesmo ID (testado contra o server
  isolado). Fechar fica na lateral, nas pílulas e no atalho; a barra
  com a lateral aberta não tem ×.
- **Abas de editor (M12):** `TabKind::Editor` (abas locais, ID
  `local:editor:N`, que nunca vão ao Rex e sobrevivem às views). Abertura
  leve: janela, lateral, conexão e a aba focada; nada pesado no caminho.
- **Ordem:** abas e sessões na ordem do server (`move_window` e
  `session.move`, que sincronizam com Mac/iPhone; aplicadas já no modelo
  e relidas se o pedido falhar). Só o modo (Manual/Nome/Atividade) fica
  no `[sessions]` do `config.toml` (o `order` antigo é ignorado com
  aviso). Nome/Atividade são vista; arrastar com eles ativos vira Manual.
- **Ícones:** `exodus-core::detect` com `list_dir` (cache por host e
  pasta; `pwd`/`process_changed` relê a pasta, a velha vale até a nova
  chegar; listagem que falhou não fica). Desenho (`app::badge`): glifo SVG
  do Simple Icons 16.41 ou, onde ele é share-alike ou não tem a marca, do
  Devicon 2.18 (`crate::icons`, embutido; o GPUI rasteriza só o que
  aparece) em branco ou preto sobre a cor da marca, com gradiente e borda
  de 1 px, quadrado travado (mín. = máx.) e cantos de 22%; terminal genérico = `>_` verde em SVG (`assets/ui/prompt.svg`);
  sem SVG, a sigla de `workspace::icons::glyph`. Cores do core conferidas
  com o pacote oficial (teste `icons.rs`).
- **Abas com splits** (feitos no Mac/iPhone): a aba mostra só o bloco
  focado; os outros blocos da janela viram painéis (`workspace/panes.rs`)
  com processo, pasta, título e ícone próprios, seguidos pelos eventos do
  Rex. O ícone da aba fica empilhado (o focado na frente, até dois
  cartões atrás). Clicar nele (ou no `⌄` do hover) abre o menu dos painéis
  (`app/pane_menu.rs`); escolher um manda `session.focus_block` e a view
  nova troca o bloco da aba, igual nos outros clients. Para testar num
  server isolado: `rex window focus` recebe a posição da janela a partir
  de 1, não o ID.
- **Vidro:** `glass::translucent` (modo do config + suporte detectado,
  ver Configurações) troca o fundo da janela entre
  `WindowBackgroundAppearance::Blurred` e `Opaque` na hora e pinta a
  lateral a 94% (mínimo 90%); terminal sempre opaco; flutuantes com vidro
  desenhado a 90%. Contraste ≥ 4,5:1 no pior caso testado em `theme.rs`,
  nos dois modos.
- **Barra de título** (`app/card.rs`): lateral aberta = `sessão › nome
  — título`; recolhida (Ctrl+Shift+B) = abrir lateral, as abas da sessão
  atual como pílulas (`app/tabstrip.rs`), `+` e, nos dois modos, o botão
  do painel (aceso aberto, dica "Painel (Ctrl+Shift+E)"). Pílula: 32 px,
  largura do conteúdo entre 132 e 240 px; clique troca, × no hover e
  botão do meio fecham (`close_tab`), arrastar reordena (`Dragged` da
  lateral, `move_window`), marcas de `rows::state_marks`, ícone cinza
  quando inativa. Sem espaço, a fila rola (roda vertical vira
  horizontal) e `follow_strip` rola até a ativa quando ela muda, então
  aba nova aparece na hora. A pílula segura o `mouse_down` esquerdo (o
  clique e o arrasto dela rodam antes) para a barra não mover a janela.
  Hover = `app/strip_tip.rs` (nome, tempo do agente e os painéis com
  caminho e estado).
- **Nome da aba:** rótulo dado à janela; senão, com agente ou programa
  no primeiro plano, o título do terminal (OSC 0/2) e o ícone diz quem é
  (`order::titled`); senão processo/shell + caminho. Título de shell
  parado não conta (só copia a pasta). A linha mostra só `•••`; o tempo
  vai para a dica.
- **Janela:** `WindowDecorations::Client`; botões pelo `cx.button_layout()`
  (o GPUI lê o `button-layout` do portal), arrastar/duplo clique/menu na
  área vazia do topo, bordas de redimensionar próprias. Solta: faixa de
  sombra de 12 px (`set_client_inset`, também redimensiona) e cantos de
  10 px (`chrome::window_frame`); maximizada ou colada, retângulo. Com
  decoração do servidor, nada disso é desenhado.

## Painel direito e notas (M10)

- **Painel:** Ctrl+Shift+E (`panel.toggle`) abre/fecha um cartão igual ao
  do terminal, à direita, com as abas fixas Git · Notas. Arrastar a borda
  esquerda muda a largura (220–1200 px, sempre sobram 320 px para o
  terminal); soltar grava `[panel] width` e trocar de aba grava `[panel]
  tab` (pela `LiveConfig`, sem eco). Nada é criado antes do primeiro uso: a vista
  nasce no primeiro Ctrl+Shift+E (ou ao abrir uma nota pela busca) e as
  notas e o Git só quando a aba deles aparece.
- **Terminal:** abrir o painel **reduz** o cartão do terminal (não
  sobrepõe). A grade nova vai ao Rex pelo `terminal.resize` com o
  debounce de 60 ms que já existia; arrastar a borda manda um pedido só;
  fechar devolve a mesma grade (`panel/width.rs`, testado). Medido com
  `EXODUS_TOUR=panel EXODUS_TRACE_FRAMES=1` (abre/fecha 10 vezes): grade
  93×30 ↔ 49×30, um resize por troca, quadro p99 ≤ 7,6 ms (debug).
- **Notas** (`~/.config/exodus/notes/*.md`): lista por modificação com
  título, prévia e "há N min"; busca (título e conteúdo); criar,
  renomear e apagar (vai para `.trash/` do core). Editor mono opaco com
  realce leve de Markdown (marcadores apagados, nada escondido) e
  alternância edição/prévia (títulos, parágrafos, listas, código,
  citações, links clicáveis). Autosave do core (500 ms) por timer; flush
  ao trocar de nota, ao voltar à lista, ao sair do app (`on_app_quit`) e
  ao soltar a vista (`Drop`). Vigia `notify` na pasta: sem edição local
  recarrega; com edição, aviso "manter a minha / usar a do disco".
  Nada de varrer a pasta na thread da UI: lista e busca rodam em
  `background_spawn` (resposta velha descartada pela geração); salvar,
  criar, renomear e apagar atualizam só a entrada (`NoteStore::summary`,
  que lê 8 KB); o eco do próprio save no vigia não relê a lista; com o
  painel fechado ou na aba Git o vigia só junta os caminhos e confere
  ao voltar. Medido com 2500 notas (debug, cache quente): o Ctrl+Shift+K
  fazia 31–58 ms de I/O na thread da UI e cada tecla da busca 35–87 ms;
  agora zero, e atualizar a entrada salva custa 0,02 ms.
- **Editor** (`text_edit/`): rope (`ropey`), posições em bytes UTF-8,
  grafemas e palavras (`unicode-segmentation`); seleção com mouse
  (duplo = palavra, triplo = linha, Shift estende, arrastar rola),
  copiar/recortar/colar (soltar copia para a primária), desfazer/refazer
  agrupando digitação, quebra visual, IME com texto em composição
  sublinhado. Só as linhas visíveis são moldadas. A quebra é incremental:
  cada mudança refaz só as linhas lógicas tocadas (o diário de trocas do
  modelo diz quais). Medida (`measure.rs`): fonte mono soma caractere a
  caractere (ASCII nem mede); proporcional (os campos em Inter, com
  kerning) molda a linha lógica inteira pelo GPUI e guarda o x de cada
  caractere num cache refeito só nas linhas tocadas (0,15–0,7 ms por
  tecla num campo, debug).
- **Busca global:** grupo "Notas" (`Item::note`, lido da pasta numa
  thread de fundo quando a busca abre, 64 KB por nota; o flutuante
  aparece na hora com as abas); Enter abre a nota no painel.

## Editor de arquivos (M12)

- **Abrir:** Ctrl+clique num caminho do terminal (`arq`, `arq:linha`,
  `arq:linha:col`: rustc/cargo, pytest e traceback do Python, node, tsc,
  go, gcc, Claude Code), resolvido contra a pasta da aba; com Ctrl, o
  caminho sob o mouse ganha sublinhado. Clique direito no caminho: abrir
  no editor do Exodus, no `$EDITOR` numa aba nova do Rex (na pasta do
  arquivo, digitando `sh -c '…' sh '/arq' linha`, que roda igual em
  sh, bash, zsh, fish e nushell e passa `--` antes do arquivo no
  vi/vim/nvim/nano) ou a pasta pelo sistema (o GPUI usa o `xdg-open`).
  Só caminho absoluto chega ao `$EDITOR` (sem a pasta da aba, ou com `'`
  ou `\` no nome, recusa: `-c:!cmd` viraria opção do vim). A aba nasce
  na sessão de onde veio, logo depois da aba de origem, com o ícone da
  linguagem; arquivo já aberto na sessão só ganha o foco.
- **Lista salva** em `~/.local/state/exodus/editors.json` (sessão,
  posição, caminho, linha do cursor), gravada ao abrir/fechar e ao sair;
  arquivo ilegível vira `editors.json.bak` antes da próxima gravação.
  Sessão que some (destruída, fora da lista, host removido) não leva as
  abas de editor: vão para outra sessão do mesmo host (a vista, com o ●,
  segue a aba) ou esperam uma sessão do host, continuando na lista.
  Na abertura volta ao modelo **sem ler os arquivos**: a vista (e a
  leitura, numa tarefa de fundo) só nasce quando a aba é focada. Volta
  só quando a sessão já tem as abas do Rex (senão perderia a posição);
  sessão de host fora do ar espera. A vista não entra no limite de
  terminais vivos (soltá-la perderia o que não foi salvo).
- **Arquivo:** binário (byte zero ou UTF-8 inválido) não abre; acima de
  20 MB abre só para ler (com aviso); acima de 256 MB não abre; sem
  permissão de escrita, só leitura. Gravar: temporário na mesma pasta com
  nome aleatório e `create_new` (não segue link plantado), já com o modo
  do original, dono e grupo por `fchown` quando dá, + `rename` (link
  simbólico grava no destino). Atributos estendidos (xattr/ACL) não são
  copiados (precisaria de dependência).
  Antes de gravar confere o carimbo (data, tamanho, hash): mudou no disco
  → "Sobrescrever / Recarregar / Cancelar". Vigia (`notify`) a pasta
  (só evento do próprio arquivo conta):
  espera o disco sossegar (150 ms, no máximo 1 s com escrita sem parar),
  confere e relê numa tarefa de fundo; sem edição local troca o texto sem
  histórico (log não enche a memória); com edição, avisa. Fechar com ● pergunta
  (Salvar e fechar / Descartar / Cancelar; cancelar o conflito desarma o
  fechar). Fechar a janela ou o app (×, Alt+F4, gerenciador de janelas)
  com alguma aba ● pergunta Salvar tudo / Descartar / Cancelar
  (`app/quit.rs`, `on_window_should_close`); se uma não grava, a janela
  fica e mostra a aba com o aviso.
- **Editar:** números de linha, linha atual, marcas do git na margem;
  várias seleções (Ctrl+D, Alt+clique; digitar, apagar, colar uma linha
  por cursor; colar segue as quebras CRLF/LF do arquivo; trocas de
  cursores que se sobrepõem viram uma); comentar (Ctrl+/, pela
  linguagem: linha ou bloco); mover e duplicar linha (Alt+↑/↓,
  Shift+Alt+↑/↓; seleção de linhas inteiras segue o bloco); recuo automático (abre bloco
  depois de `{([`, `:` no Python); Tab/Shift+Tab em várias linhas;
  quebra opcional (Alt+Z, desligada no código); Ctrl+Home/End,
  Ctrl+←/→, Home inteligente, PgUp/PgDn; buscar/substituir (Ctrl+F/H, até
  100 mil ocorrências, maiúsculas opcionais; Substituir todas = um passo
  do desfazer; anda pelos pedaços da rope, sem copiar o texto; acima de
  1 MB busca no fundo após 120 ms sem tecla; a lista se refaz quando o
  texto muda e antes de substituir) e ir para linha (Ctrl+G,
  `linha[:col]`). Desfazer: até 1000 passos e 32 MB; o passo que sai pelo
  limite torna inalcançável o "salvo" de antes dele (não volta a parecer
  limpo).
- **Atalhos:** os do editor são ações `editor.*` do mapa do core
  (redefiníveis no `[keybindings]`, grupo "Editor" na tela Atalhos) e só
  valem com o foco no editor; os Ctrl+Shift da casca continuam vencendo.
  Navegação com Shift estende a seleção sem precisar de outra entrada.
- **Realce (tree-sitter):** Rust, Python, JS/JSX, TS/TSX, Go, PHP, Java,
  C/C++, Bash, JSON, YAML, TOML, Markdown, HTML, CSS, SQL
  (`tree-sitter-sequel`) e Dockerfile (`tree-sitter-containerfile`): os
  dois sem crate oficial. Cada gramática só é carregada quando abre o
  primeiro arquivo da linguagem, numa tarefa de fundo junto com o
  primeiro parse (até chegar, o texto aparece sem cor). Cada troca vira um `InputEdit` e o
  reparse é incremental (um por mudança, não por quadro); a consulta roda
  só nas linhas visíveis. Cores do tema do terminal em uso (paleta ANSI).
  Na sobreposição de capturas, o nó de dentro vence e, no mesmo nó, o
  padrão mais novo (as consultas oficiais põem o geral antes). Acima de
  4 MB, sem realce.
- **Ver mudanças:** o diff do arquivo (índice → disco; não rastreado =
  arquivo inteiro) na própria aba, com o `DiffDoc` e o `ops::run` do
  `git_panel` (unificado/lado a lado, clique/Ctrl+clique/arrasto escolhe
  linhas, Stage/Descartar). A mais que o painel: realce de sintaxe dos
  dois lados (antigo de `git show :arq`, novo do disco) e rolagem lateral
  (Shift+roda ou roda horizontal).
- **Host remoto:** "Edição remota: em breve". O Rex não tem método de
  ler/gravar arquivo: `terminal.download_begin` lê um arquivo (stream
  `rex.data.bytes.v1`, que o `exodus-proto` ainda não fala) e
  `fs.upload_begin` grava por tar num bloco `fs`; um bloco oculto com
  `cat`/escrita segura ainda não existe. O `$EDITOR` numa aba nova
  funciona no remoto.

## Git (M11)

- **Repositório = o da aba focada:** a casca manda a cada desenho (só
  compara) a pasta do terminal (`pwd_changed`, senão a do processo), o
  processo em primeiro plano e se o host é remoto; o painel sobe até o
  `.git` (só `stat`). Trocar de aba troca o repositório; resposta de um
  repositório anterior é descartada (geração). Sem repositório, sem aba
  ou host remoto: estado vazio ("Git de host remoto: em breve").
- **Sob demanda:** nenhum git antes da aba Git aparecer. Todo git roda
  na thread de fundo do GPUI (`tasks.rs`), um `Op` por vez com o nome no
  cabeçalho ("Enviando…"); a UI nunca espera. Usamos `background_spawn`
  em vez de `Repo::spawn` (que é por polling).
- **Atualização sem polling** (debounce de 150 ms): processo da aba
  mudou (voltou ao prompt), janela ganhou o foco, fim de cada operação do
  painel e `notify` no `index`, `HEAD`, `logs/HEAD` e marcadores de
  merge/rebase da pasta do git (worktree lê o `gitdir:`). Com o painel
  escondido só marca "velho" e relê ao aparecer. O status usa
  `GIT_OPTIONAL_LOCKS=0`: ler não escreve o `index` (sem eco).
- **Mudanças:** grupos Conflitos / Staged / Alterações / Não rastreados
  com contagem; no hover, `+`/`−` (stage/unstage) e `↶` (descartar, com
  confirmação; não rastreado = apagar); por grupo, "Stage/Unstage tudo".
  Clique abre o diff (conflito abre a tela de regiões).
- **Diff:** ocupa o painel (voltar com ←), unificado ↔ lado a lado,
  números, fundo verde/vermelho e palavra alterada realçada (prefixo e
  sufixo comuns em fronteira de palavra), ↑/↓ entre trechos. Clique
  escolhe a linha, Ctrl+clique soma, arrastar escolhe o intervalo; a
  barra aplica Stage/Unstage/Descartar nas escolhidas e cada cabeçalho
  tem os botões do trecho (aplicados de baixo para cima). Não rastreado:
  stage do arquivo inteiro. Linha longa é cortada (sem rolagem lateral).
- **Commit:** `text_edit` com o excesso de 72 colunas pintado de
  vermelho em cada linha (e a linha 2 se não estiver vazia), contador
  "34/72", Ctrl+Enter, aviso se nada staged; Amend preenche a última
  mensagem se a caixa estiver vazia.
- **Sync:** `⎇ branch` com ↑ahead ↓behind, Fetch, Pull (`--ff-only`),
  Push ou Publicar (sem upstream). Erro vira frase (login, recusado,
  conflito, divergência) com o texto do git embaixo; divergência oferece
  "Pull com rebase".
- **Branches:** busca rápida (letras na ordem; Enter troca), "+ Nova"
  (a partir do HEAD), Renomear e Apagar no hover; sem merge oferece
  "Apagar mesmo assim". Remota sem local cria a local rastreando.
- **Stash:** mensagem opcional, com/sem não rastreados; Aplicar, Pop,
  Apagar (confirmação); clique mostra os arquivos e o diff.
- **Histórico:** `log_page --all` de 200 em 200, pedindo a próxima
  quando a rolagem chega a 60 do fim; grafo pintado num `canvas` por
  linha (curvas, cor por coluna, até 12 colunas), refs, assunto, autor,
  data relativa e hash. Clique: arquivos do commit, "Copiar hash", diff.
- **Segurança:** caminhos sempre literais (`GIT_LITERAL_PATHSPECS`; o
  stash usa noglob) e passados pelo stdin (`--pathspec-from-file`, sem
  limite de quantidade); diffs que viram patch fixam `a/` `b/`, sem
  textconv, ferramenta externa nem cor, contra o gitconfig do usuário
  (testado com um gitconfig hostil); bytes que não são UTF-8 voltam
  intactos no stage por linha. Parte de arquivo novo, apagado, renomeado
  ou binário é recusada com mensagem. Stash age pelo hash (se a lista
  mudou, acha pelo hash ou recusa) e a confirmação fecha quando a lista
  muda. O status segue `status.showUntrackedFiles` (sem ele, um a um;
  com `no`, a lista avisa que estão ocultos). Desfazer é ignorado
  durante a composição do IME.
- **Conflitos:** regiões abertas com nosso/deles e "Nosso / Deles /
  Ambos" por região, "Tudo nosso/deles" e "Marcar como resolvido" (só
  sem marcadores; o core recusa antes).

## Agentes (M6)

- **Estado:** `program_status_changed`/`removed`, `bell` e
  `desktop_notification` do bloco vão ao `AgentTracker` do core
  (`workspace/agents.rs`), que manda no `agent`/`unseen` da aba. Só o
  registro raiz (id vazio) conta. Estado lido na abertura ou na
  releitura (`terminal.program_status`) não notifica nem grava `done`
  velho, mas retira a notificação de quem saiu de `blocked`.
- **Linha:** `working` = `•••` animado (o tempo só na dica); `blocked` = selo laranja
  com o motivo (pergunta/permissão/login), a `msg` no lugar do caminho e
  "há N min"; `done` = ✓ até ver (foco **com a janela ativa**); `error` =
  selo vermelho. Relógio só com aba visível trabalhando (400 ms, animação)
  ou esperando (15 s); senão nenhum timer. Hover: estado e as 5 últimas
  execuções da aba (lidas do histórico no hover).
- **Atenção:** contador nos cabeçalhos de host e sessão (sempre, mesmo
  recolhidos; laranja/vermelho/verde) e "N precisam de você" no topo
  (clique = a primeira). Ctrl+Shift+J (`agent.next_waiting`) percorre as
  abas em `blocked` em todos os hosts, na ordem da tela, em volta.
- **Notificações** (`notify/`): thread própria criada na primeira
  notificação. Uma por aba (a nova substitui). `blocked` é residente,
  urgência normal (respeita o "do not disturb"), sem expirar, e sai com
  `CloseNotification` quando o
  agente deixa `blocked` ou a aba fecha. "Abrir" (e o clique) foca a aba e
  chama `activate_window` (no Wayland sem token de ativação o GNOME pode só
  avisar "pronto"). Sem barramento = nada. Contador da dock:
  `com.canonical.Unity.LauncherEntry.Update` (`count` = abas em `blocked`).
  `blocked` e `error` notificam mesmo com a janela focada. Bell/OSC 9
  numa aba em `blocked` não substitui a residente, mas o "Abrir" dela
  também foca a aba. O que mandar sai de `notify::commands` (o `Root` e
  os testes usam o mesmo).
- **Histórico:** `HistoryWriter::open` na primeira transição
  (`$XDG_STATE_HOME/exodus/history.db`): o SQLite abre e roda o
  `close_stale` na thread do escritor, fora da UI. O primeiro estado
  lido de cada aba vai como `Resumed`: agente que já trabalhava quando o
  app abriu continua a execução que a sessão anterior deixou aberta (a
  linha é reaberta; outro agente na aba = execução nova). A linha leva a
  pasta (OSC 7 ou a do processo).
- **Testes:** `tests/agents.rs` escreve OSC 7501/OSC 9 num terminal do
  server isolado e confere lateral, histórico e o dublê do D-Bus; outro
  derruba o control com o agente em `blocked` e confere que a releitura
  corrige estado, notificação e contador.

## Pegadinhas do GPUI 0.3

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
- Método que recebe `&mut Context` e devolve `impl IntoElement` prende o
  empréstimo (edição 2024): use `-> impl IntoElement + use<>`.
- `cx.notify()` de entidade fora da árvore não redesenha a janela, mas
  avisa quem a observa: observe só a vista visível.
- `on_click` em `Stateful<Div>` precisa do trait
  `StatefulInteractiveElement`; `BoxShadow` tem o campo `inset`;
  `Keystroke::parse` quer `&'static str`.
- Botão dentro da área de arrastar: `on_mouse_down` com
  `cx.stop_propagation()`, senão o clique vira `start_window_move`.
- Ação vinda de tarefa (sem `Window`): guarde a aba em `want` e ative no
  próximo `render`.

## Configurações (M7)

- **Config ao vivo:** `LiveConfig` (entidade) lê o `config.toml` uma vez
  na abertura, regrava o `keybindings.reference.toml` (só se mudou) e
  segue o `ConfigWatcher`. Toda gravação (janela, painel, ordenação da
  lateral, lista de hosts) passa pelo `ConfigWatcher::save` só com as
  seções que mudaram, sobre o arquivo relido do disco: edição à mão em
  outra seção sobrevive (e ainda é avisada), só o que difere do padrão
  vai, comentários, campos desconhecidos e valores inválidos escritos à
  mão ficam (salvo se o app mudou aquele campo), sem eco. `config.toml`
  symlink: grava no alvo e o link fica. Cada evento chega à
  casca por seção (`app/settings_link.rs`): `[terminal]`/`[appearance]`
  → `TerminalView::set_look` em todos os terminais abertos (o novo lê o
  global `ActiveLook`); `[keybindings]` → global `ActiveKeymap` (casca,
  copiar/colar e buscar leem dele); vidro; energia. Aviso no arquivo
  (campo inválido, TOML quebrado, atalho em conflito) = ponto laranja no
  ⚙ e a lista no topo da janela.
- **Janela** (Ctrl+, ou ⚙; `EXODUS_SETTINGS=1` abre na partida): janela
  própria com decoração do app, categorias à esquerda (Hosts, Aparência,
  Terminal, Abas, Energia, Notificações, Atalhos, Sobre), cartões à
  direita. Atalhos: digite para buscar; "Copiar TOML" por linha; mudar é
  pelo `[keybindings]`. Hosts: ver "Várias máquinas".
- **Atalhos (M13):** "Importar do VS Code" acha os `keybindings.json` de
  VS Code, Code - OSS, VSCodium e Cursor no `XDG_CONFIG_HOME` e mostra a
  prévia do `exodus-core::keymap::import` (JSONC, `when` → contexto,
  `cmd` → super): vai entrar (marcado), conflita (começa em manter;
  substituir por item ou todos) e pulados com o motivo (acordes, `when`
  sem par, comando sem par, remoção sem par, args). "Aplicar" grava só o
  `[keybindings]` pela `Store`. Global em Ctrl+C/D/K/L/R/Z puro começa
  desmarcado, "todos" não marca e marcar pede "Confirmo". "Editar
  atalhos" (e "Abrir config.toml", no rodapé da lista) manda
  `ConfigEvent::OpenFile` e a casca abre o `config.toml` numa aba do
  editor (`Root::open_editor`) no `[keybindings]`, criado antes com o
  comentário do `keybindings.reference.toml` se faltava (TOML quebrado
  não é tocado). Ctrl+S grava e o `ConfigWatcher` aplica; os problemas do
  `[keybindings]` (e TOML quebrado) viram aviso na aba
  (`EditorTab::set_config_notice`) e na tela Atalhos. Sem aba ativa, abre
  na aba que a janela mostraria (`initial_tab`); sem nenhuma sessão, cria
  a padrão no host local e abre quando ela chegar. Testes:
  `tests/keys_import.rs`.
- **Temas:** "Exodus Dark" e "Exodus Light" embutidos; arquivos do
  Ghostty em `~/.config/exodus/themes/` (nome = arquivo; `background`,
  `foreground`, `cursor-color`, `palette = N=#rrggbb`; o resto é
  ignorado). O modo Automático segue o `color-scheme` do portal
  (`window.appearance()`). O tema do client vence o que vem no stream do
  Rex (reaplicado a cada `theme`/snapshot); não mandamos
  `terminal.set_theme` (não muda a tela dos outros clients).
- **Modo claro:** a casca inteira (lateral, painel, Configurações,
  diálogos, notas, campos) segue o modo: a UI é escrita com os tokens
  escuros e `theme::color`/`with_alpha`/`solid` passam cada cor por
  `theme::resolve`, que no claro troca pela tabela de `theme/light.rs`
  (janela `#ececee`, cartão branco, vidro claro, destaques escurecidos
  para 4,5:1; véu branco vira preto). `apply_look` liga o modo e
  redesenha as janelas: muda na hora com o portal (Automático) ou o
  config. O editor de arquivo usa o tema do terminal (o Exodus Light tem
  a paleta clara) e troca cores e realce com a aba aberta.
- **Fonte:** `font_family = "monospace"` = a primeira mono boa instalada
  (`TermFont::detect`: JetBrains Mono, Ubuntu Sans Mono, Cascadia, Fira,
  Source Code Pro, DejaVu Sans Mono, depois `fc-match monospace`); no
  Ubuntu 22.04 sem nenhuma, vale a DejaVu Sans Mono (padrão do sistema).
  A UI pede Inter; sem ela, o GPUI cai na Ubuntu. Glifos da UI só com
  cobertura nas fontes padrão (a lupa da lateral é SVG).
  Ctrl+Shift+= / - / 0 = zoom só nesta execução.
  Cursor do config vale quando o programa não pede outro (DECSCUSR).
- **Energia:** `power::Power` sobe a thread na primeira trava pedida;
  "Agente trabalhando" = alguma aba em `working` (rechecado a cada
  mudança dos agentes). Suspensão + ociosidade pelo portal
  `org.freedesktop.portal.Inhibit` (`Request.Close` solta); tampa pelo
  logind (`handle-lid-switch`, desligada por padrão, só junto da
  suspensão). Trocar o modo com a trava ativa pede de novo com o motivo
  novo. Fechar o app solta tudo (`on_app_quit`; o barramento
  também solta as travas de quem saiu). Testes com dublê.
- **Vidro Automático:** translúcido só com `ext_background_effect_manager_v1`
  ou `org_kde_kwin_blur_manager` nos globais do Wayland, ou com uma
  extensão do GNOME que desfoca janelas ativa (`liquid-glass@…`,
  `blur-my-shell@…`, achadas pelo começo do UUID em `ListExtensions` de
  `org.gnome.Shell`, acompanhando `ExtensionStateChanged`). A Blur my
  Shell só conta com o desfoque de apps ligado (`gsettings` com a pasta
  `schemas/` dela: `org.gnome.shell.extensions.blur-my-shell.applications
  blur`); sem conseguir ler, não conta. Ligado força;
  Desligado nunca. O nome `org.gnome.Shell.Extensions` é o app Extensões
  (ativável): não chame lá.
- **Notificações:** `[notifications]` decide (desligado = nada; "só sem
  foco" não segura o agente esperando; sem som = `suppress-sound`).

## Várias máquinas (M8)

- **Lista:** vem do Rex principal, que é o server em que o app conecta
  (`--endpoint`; padrão o socket local). `[hosts] primary` não existe:
  a chave vira aviso e fica no arquivo como está. Na conexão do local:
  `server.status` (o `host_id` desta máquina, cuja entrada na lista não
  vira remoto) e `hosts.list`; `hosts_changed` com hash diferente relê.
  A lista vai para o cache `[hosts]` pelo `LiveConfig` (`ConfigWatcher`)
  e serve na abertura com o Rex local fora.
- **Conexão:** uma por host. Local pelo socket; remoto pelos
  `endpoints` em ordem como `https://<endpoint>` (`unix://` e outros
  esquemas são ignorados), vale o primeiro que responder e ele vai
  primeiro na próxima vez. Só tailnet (PLAN §9). Os remotos do cache
  entram na lateral na abertura, mas só conectam depois do primeiro
  quadro (`on_next_frame`).
- **Estado no cabeçalho:** "conectando…"; conectado = nada; fora do ar =
  "offline" + "host fora do ar · nova tentativa em N s" (2, 4, 8, 16, 30,
  60 s); erro = vermelho, nova tentativa a cada 60 s: "sem permissão no
  tailnet" (401/403), "certificado inválido", "versão incompatível",
  "endereço não encontrado (Tailscale ligado?)" (DNS), ou "Tailscale não
  instalado nesta máquina" (`*.ts.net` sem Tailscale). Queda depois de
  conectado: reconecta com o `reconnect_token` como o local.
- **Igual ao local:** sessões, abas, ícones (`list_dir` no host da aba),
  agentes e atenção, Ctrl+Shift+J e a busca global percorrem todos os
  hosts (o modelo já era por host). Sessão padrão só é criada no local;
  ↺ reabre no host da aba ativa.
- **Recolhido:** o host segue conectado (eventos, atenção, contadores),
  mas as vistas de terminal dele são soltas (só a aba na tela fica).
- **Configurações › Hosts:** cada máquina com estado e endereço;
  adicionar (nome + endereços com vírgula), renomear e remover (com
  confirmação). Validação local igual à do server (`HostSync::resolve`);
  declarados no config do Rex = somente leitura; `diagnostics` aparecem.
  "Esta máquina" também tem Renomear: o Rex 1.0.1 não tem rótulo para o
  próprio server (`server.status` não traz, `home.label` vem vazio e não
  há método), então o nome vai em `[hosts] this_machine_label` do
  `config.toml` (só a seção); vazio = hostname. Lateral, busca e tela
  Hosts usam ele (`Root::rename_local`).
  Edição = `hosts.put`/`hosts.remove` no Rex local; no `conflict` relê a
  lista e resolve a mesma edição uma vez (nome em uso de verdade vira
  erro na tela).
- **Testes:** `tests/hosts.rs` com dois servers isolados (o remoto atrás
  do proxy TLS de `exodus-proto/tests/support`, CA de teste): sessões dos
  dois, `hosts.put` de outro client aparece, conflito relê, queda
  reconecta, 403 e certificado errado viram texto. Estado e endereços
  sem rede em `src/fleet/`.

## Idioma (i18n)

Interface em inglês por padrão, `pt-BR` quando `LANG`/`LC_MESSAGES` começa
com `pt` (`LC_ALL` vence os dois). Configurações › Aparência › Idioma grava
`[appearance] language` (`auto`, `en`, `pt-BR`) e troca **ao vivo**: o
idioma é um global (`i18n::set_locale`) e a `LiveConfig` pede
`cx.refresh_windows()`; texto que já foi embora (notificação mostrada,
nome de sessão criada) fica como saiu.

- **Catálogos:** `locales/en.toml` (referência) e `locales/pt-BR.toml`,
  chaves por área (`sidebar.*`, `git.*`, `settings.*`…). Plural é uma
  tabela `{ one, other }` (e `zero`, opcional); campos são `{nome}`.
- **Custo zero:** o `build.rs` compila os catálogos em arrays estáticos;
  `t!("chave")` resolve a chave em tempo de compilação (`const`) e vira
  um índice. Chave inexistente não compila (só no `cargo build`/`test`;
  o `cargo check` não avalia `const`). O build também reprova catálogo
  sem alguma chave, com plural diferente ou `{campo}` diferente do `en`.
- **Uso:** `t!("a.b")` → `&'static str`; `t!("a.b", n = 3)` → `String`;
  `tp!("a.b", n)` escolhe a forma de plural (regra CLDR por idioma em
  `Locale::is_one`). O core não tem idioma: devolve avisos e erros
  tipados e `i18n::core_text` traduz.
- **Fora do catálogo:** logs, mensagens de commit, nomes de ação do
  keymap (`tab.new`), nomes de tema e o que o Rex manda. Exceção no
  código: `// no-i18n: motivo` (`tests/i18n.rs` reprova texto literal).
- **Novo idioma:** copie `locales/en.toml` para `locales/<tag>.toml`
  (`es`, `fr`, `pt-PT`…), traduza tudo (inclusive `meta.language_name`, o
  nome no próprio idioma) e rode `make check`. Ele aparece sozinho na
  Aparência e no `LANG`; plural fora de "1 vs. resto" pede uma linha em
  `Locale::is_one`.

## Pendências conhecidas

- Git: host remoto ainda não (o `GitRunner` por bloco oculto do Rex);
  o diff do painel não tem realce nem rolagem lateral (o "ver mudanças"
  da aba de editor tem); blame não aparece; conflito de apagar/criar sem
  marcadores só tem "marcar como resolvido" (mantém o arquivo).

- Editor: sem edição remota (ver Editor de arquivos); digitar com vários
  cursores não agrupa no desfazer (cada tecla é um passo); busca sem
  regex e maiúsculas só ASCII; sem minimapa, dobras nem LSP; abrir
  arquivo só pelo terminal (sem diálogo de abrir); o realce do "ver
  mudanças" aberto só troca de tema quando o diff é relido.

- Notas: sem renomear/apagar pela lista (só na nota aberta); prévia sem
  tabelas nem imagens (viram texto). Arquivo renomeado fora do app com
  edição pendente é regravado com o nome antigo.
- Notas com conflito sem resolver: trocar de nota ou voltar à lista é
  recusado; ao fechar o app, a edição local vira a nota "<id> (conflito)".
- Lateral: renomear aba/sessão, menu `•••` no hover, animação da
  reordenação em Atividade; visão "Atividade" com todo o histórico. Busca
  sem IME. Configurações: sem versão do Rex por host no Sobre, busca dos
  atalhos sem IME.
- Formato de `block.event` `mouse`/`wheel` não está no `llms.txt`; achado
  testando (rex 1.0.1): `{action: press|release|motion, button: left|right|
  middle, x, y (células, 0 = canto), mods}` e `{delta_x, delta_y,
  delta_mode: pixel|line|page, x, y, mods}`. Campo desconhecido é ignorado
  em silêncio. O botão esquerdo só chega ao programa se o client for dono
  do bloco (direito e roda chegam sempre). Teste: `tests/connection.rs`.
- Agente em `blocked` num painel não focado (split) não destaca a aba
  nem conta na atenção: estado de agente e avisos seguem só o painel
  focado.
- O pisca segue só o `cursor_blink` do config (o pedido de pisca do
  programa por DECSCUSR é ignorado). Sem SVG (fora do Simple Icons e do
  Devicon): Grok, Amp, Aider, Crush, Goose, Droid, Kiro e ssh.
- Duplo clique não atravessa linha quebrada (o `Frame` não diz se a linha
  continua na próxima).
- Layout de teclado não-US: código físico aproximado (ver Entrada).
