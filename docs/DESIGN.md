# Design — referência e decisões

Referência: prints do Rex Client macOS (`design/ref/mac/`) e iOS (`design/ref/ios/`).
Seguir o **espírito** (layout, ritmo, sobriedade), desenhado por nós: nada de copiar
ícones, mascote, nomes de tema ou assets do Rex.

## Janela principal (ref: `mac/IMG_8016`, `IMG_8017`, `IMG_8018`)

- **Fundo único escuro**; barra lateral sem separador duro, mesma família de cor.
- **Área do terminal = cartões inset**: margem ~8 px da borda da janela,
  cantos bem arredondados (14 px, como no Rex para iOS; dono, 2026-12-14),
  borda de 1 px sutil. Cada painel é um cartão (ver "Multiplexador").
- **Sem breadcrumb** (dono, 2026-12-14): o antigo `sessão › nome — título`
  da barra repetia a lateral e gastava espaço. O nome de cada painel fica
  no cabeçalho dele (ver "Multiplexador"). O estado da conexão (conectando, reconectando,
  saiu, fechado) aparece só quando há problema, como uma linha laranja na
  linha da aba na lateral.
- **Sem barra de título, botões à esquerda no jeito do GNOME** (dono,
  2026-12-14; botões revistos em 2026-12-23). Decoração própria; com a
  lateral aberta não há barra: os cartões sobem até o topo e o topo da
  lateral, na altura do cabeçalho dos painéis, traz os botões da janela, o
  recolher lateral e, à direita, o `+` de host. Os botões são círculos
  neutros de 22 px com o símbolo **sempre à vista** (`×`, traço,
  quadrado; dois quadrados com a janela maximizada), como nos apps do
  GNOME: as bolinhas do Mac pediam hover para saber qual era qual. Ordem:
  fechar no canto, maximizar ao lado, minimizar por último (dono,
  2026-12-23). Só o fechar fica vermelho no hover; pressionado
  escurece; janela sem foco, mais apagados. **Quais** aparecem vem do
  `button-layout` do GNOME (só `close` = só o fechar, que aparece sempre);
  o **lado** é sempre o esquerdo: o canto direito é do cabeçalho do
  painel, com o próprio `×`, e dois fechar juntos fechariam a janela sem
  querer. Arrastam a janela: o topo da lateral, a faixa da margem de cima
  e o cabeçalho de um painel sozinho (com vários, o cabeçalho arrasta o
  painel). Sem tecla Command: atalhos em Ctrl+Shift (PLAN.md §9).
- **Botão dos apps** (dono, 2026-12-13; menu desde 2026-12-16): ícone
  "sidebar right" (SVG nosso, mesmo traço), dica "Git, Arquivos e Notas",
  aceso com algum app aberto na aba; no rodapé da lateral (recolhida, na
  barra). Abre um menu com os três apps (✓ nos abertos): clicar abre o app
  na borda direita da aba ou fecha. Ver § Apps como painéis.
- **Lateral recolhida = barra de abas** (dono, 2026-12-13; ref:
  `mac/IMG_8012`, `IMG_8014`). Com a lateral aberta não há barra (acima).
  Recolhida (Ctrl+Shift+B), volta uma barra com: as bolinhas da janela,
  abrir lateral, as abas da **sessão atual** como pílulas, `+` (Ctrl+T) e
  o painel.
  - Pílula de 32 px, texto de 15 px, ícone de 18 px + nome + caminho
    apagado (sem caminho quando o nome é o título); largura do conteúdo
    entre 132 e 240 px. A ativa tem fundo destacado e ícone colorido; as
    outras, ícone cinza e texto apagado.
  - Clique troca; × no hover e botão do meio fecham (as mesmas regras e
    confirmação da lateral); arrastar reordena (a ordem do server, igual à
    da lateral). Marcas de estado: `•••`, selo de espera, ✓, erro; ícone
    empilhado e ponto de aviso como na lateral.
  - Hover abre o balão: nome da aba, há quanto tempo o agente está no
    estado, e os painéis (ícone, título, caminho `~/…`, estado à direita:
    Trabalhando/Esperando/Pronto/Erro).
  - Não coube: a fila rola (roda do mouse) e a ativa sempre fica à vista;
    aba nova aparece e é focada na hora. Área vazia da barra arrasta a
    janela, duplo clique maximiza. Ctrl+Shift+PgUp/PgDn e Alt+N seguem.
- **Multiplexador** (dono, 2026-12-14; como o Rex para Mac e iOS, no lugar
  das abas de painel): a hierarquia é host › sessão › aba (item da
  lateral) › painéis, e os painéis da aba aparecem **juntos, lado a lado**,
  na árvore de divisões que o Rex manda (`session.view`: `split` com
  direção e proporção). A casca só desenha; toda mudança vai ao Rex e a
  view nova refaz a tela.
  - Cada painel é um cartão (raio 14) com cabeçalho de 38 px (dono,
    2026-12-14, como no print do Rex): à esquerda ícone (17 px), nome em
    14 px médio e caminho apagado; à direita pasta (abre o app Arquivos
    ao lado dele, na pasta dele; de novo, fecha; dono, 2026-12-16), dividir →, dividir ↓, maximizar/restaurar e fechar. No painel focado os botões ficam sempre
    à vista e o nome forte; nos outros, nome apagado e botões no hover.
    Com mais de um painel, o focado tem a borda no destaque a 45%.
  - Espaço de 6 px entre os cartões = alça: arrastar move a divisória (a
    tela segue na hora; o terminal pede o tamanho novo pelo debounce de
    60 ms e o Rex recebe `session.resize_pane` ao soltar); duplo clique
    volta a 50/50. Limite de 10% a 90%.
  - Clique num painel foca (`session.focus_block`); quando o foco do Rex
    muda, o teclado vai junto (se estava num painel da aba).
  - Atalhos: Ctrl+Shift+D divide à direita, Ctrl+Alt+Shift+D embaixo,
    Ctrl+Shift+Enter maximiza/restaura (`zoom_block`), Ctrl+Shift+W fecha
    o painel (o último fecha a aba com as regras da lateral; com agente
    ou programa rodando no lugar do shell, ele e o × do cabeçalho
    perguntam antes no mesmo diálogo da sessão),
    Ctrl+Alt+setas foca o vizinho (pela árvore, sem dar volta),
    Ctrl+Alt+Shift+setas move a divisória mais próxima 5% (como no tmux).
    Ctrl+T abre aba nova e Ctrl+Shift+T reabre a última fechada (dono,
    2026-12-18, como no navegador); quem precisar do Ctrl+T no shell
    desliga com `"ctrl+t" = "none"`.
  - **Arrastar o painel** pelo cabeçalho (com mais de um): solto na borda
    de outro painel, vai para aquele lado (`session.move_block`); no meio
    (40% central), os dois trocam de lugar (`session.swap_blocks`).
    Enquanto arrasta, o painel de baixo mostra em azul onde ele cai.
    Solto numa aba da lateral da mesma sessão, muda para ela e entra à
    direita do painel focado de lá, que vira a aba ativa (a aba acende na
    cor de destaque enquanto aceita; outra sessão ou editor, não).
  - **Área estreita** (menos de 560 px): só o painel focado (terminal ou
    app), e embaixo uma cápsula flutuante com o ícone de cada painel e de
    cada app para trocar (como o Rex no iPhone). Largo
    de novo, volta a árvore.
  - Desempenho: uma vista viva por painel na tela (limite de 12 vistas; as
    da aba na tela nunca saem). Todo painel na tela vira dono do tamanho
    com a janela ativa (os outros clients seguem o tamanho dele).
- Terminal com respiro interno generoso (~12 px), fonte mono, sem barra de rolagem
  visível até rolar.
- **Vidro**: ver seção "Vidro" abaixo; a janela é sempre opaca.

## Cursor (dono, 2026-12-13)

Tudo que age com um clique mostra a **mãozinha** (pointer): linhas e
cabeçalhos da lateral, botões da barra e do rodapé, abas e ações do painel,
itens das Configurações, links da prévia. Campo de texto e terminal usam o
**I** (IBeam); a borda de arrastar do painel e as bordas da janela, o de
redimensionar. Regra única no código: clique de ação é `on_press`
(`press.rs`, põe o pointer); `.on_click(` solto reprova em
`tests/pointer.rs`, salvo com `// no-pointer:` e o motivo (fundo de modal
que só fecha, área vazia da barra que arrasta a janela).

## Vidro

**Janela sempre opaca** (dono, 2026-12-23): o vidro de verdade (lateral
translúcida com o desfoque do compositor ou de uma extensão do GNOME) saiu,
porque no Linux não funcionou bem; já vinha desligado por padrão desde
2026-12-14. Sobrou só o **vidro desenhado** dos elementos flutuantes (busca
global, menus, popovers, avisos): camada tingida quase opaca, brilho fino na
borda de cima, borda interna clara, sombra suave. Não há desfoque real (o
GPUI não desfoca o conteúdo do próprio app), então funciona igual em
qualquer sistema. Lateral e cartão do terminal são sólidos.

**Regras (sutil, como na Apple — vale para todo agente que mexer no visual):**

Referência: os prints em `design/ref/mac/` (a lateral do Rex é quase opaca: o
vidro se percebe, não se vê) e os "materials" do Apple HIG (vibrancy discreta).
O vidro é **acabamento**, não efeito. Na dúvida, mais opaco.

| Regra | Valor |
| --- | --- |
| Lateral | **100 % opaca** |
| Flutuantes (busca, menus, popovers, avisos) | **97 %** (96–98 %), tinta do tema por cima. Era 90–92 %: o GPUI não desfoca o conteúdo do app, e o print mostrou o texto do terminal legível atrás da busca (pior no claro) |
| Cartão do terminal, campos de texto, editor de notas, diff | **100 % opaco, sempre** |
| Texto sobre vidro | contraste ≥ 4,5:1 contra o **pior caso** (fundo branco e fundo preto atrás); se não passa, sobe a opacidade, não muda a cor do texto |
| Bordas | 1 px, branco 6–10 % (escuro) / preto 6–8 % (claro); brilho de topo só nos flutuantes, 1 px, ≤ 12 % |
| Sombras | suaves e curtas (blur 16–24 px, opacidade ≤ 25 %); nada de sombra dura |
| Saturação/tinta | leve, puxada da cor de fundo do tema; nada de arco-íris |
| Animações | 120–200 ms, ease-out; nada de "liquid" exagerado, ondas ou distorção |

- Proibido: janela inteira translúcida, terminal translúcido, gradientes
  chamativos, desfoque em texto corrido, efeito de refração/distorção.

## Barra lateral (ref: `mac/IMG_8016`, `IMG_8018`)

- Agrupada por **host** (ícone pelo tipo, como no Rex; dono, 2026-12-14:
  notebook ou monitor para o local, pelo `chassis_type` do SMBIOS; servidor
  para remoto + nome: "desktop", "vps"). 24 px entre um host e o seguinte.
- Embaixo, **sessões** como rótulo pequeno (12,5 px seminegrito), cor apagada,
  minúsculo.
- Embaixo de cada sessão, **abas** como linhas: ícone do processo + título.
  **Lista plana**, como no Rex (`mac/IMG_8017`): sem cartão em volta da sessão;
  só a aba ativa tem o fundo arredondado. Linha de 38 px (mais respiro, como
  no Rex; dono, 2026-12-14), ícone de 22 px, nome em 14 px.
- Selecionada = pílula bem arredondada (raio 11): no escuro, branco 11%; no
  claro, **azul sólida com texto branco**, como nos Ajustes do Mac (dono,
  2026-12-14; `ROW_SELECTED`, `theme::on_selected`). O menu das
  configurações usa a mesma pílula. Ela não muda no hover. `•••` aparece no hover (menu:
  renomear, fechar).
- **Ponto azul no ícone** = aba com atividade/notificação não vista (bell). Some ao
  focar. É a ponte com as notificações nativas. Fica **no canto de cima à
  direita** do ícone, com anel na cor da lateral (separa do ícone e da pilha).
- **Ordenação**: sempre a manual (dono, 2026-12-23: saiu o menu `≡` com
  Nome e Atividade). Arrastar reordena. Abas: a ordem vai pro servidor
  (`session.move_window`) e aparece igual no Mac/iPhone. Sessões: o Rex
  1.0.1 tem `session.move`, então a ordem também fica no servidor e
  sincroniza.
  - Nome e Atividade são só **vista**: não alteram a ordem manual guardada.
    Arrastar enquanto um deles está ativo troca para Manual a partir da ordem
    que está na tela.
- Hosts: sempre na ordem manual (arrastar).
- **Nome desta máquina** (dono, 2026-12-13): o hostname, a menos que o dono
  renomeie em Configurações › Hosts (`[hosts] this_machine_label`; o Rex não
  tem rótulo para o próprio server, e o apelido do iPhone fica no aparelho).
- Clicar no cabeçalho do host ou da sessão recolhe/abre.
- **Host fora do ar** (dono, 2026-12-13): etiqueta "offline"/"erro" no
  cabeçalho; embaixo, o porquê em **até 2 linhas** (o texto inteiro na dica)
  e **"Tentar de novo"**, que disca na hora em vez de esperar a próxima
  tentativa.
- Dicas (hover) com ~500 ms de atraso, **logo abaixo do ponteiro** (não em
  cima do texto da linha); somem ao sair da linha. Sem conteúdo, sem dica.
- Rodapé discreto: configurações, painel, agentes e café.

## Linha da aba: ícone + rótulo (ref: `ios/IMG_8022`, `mac/IMG_8018`)

Formato da linha: **ícone · nome · caminho apagado** (`Antigravity ~/…/solomon`,
`zsh ~/…/gmb`). **Nome como no Rex** (dono, 2026-12-13): quando o
programa (agente ou runtime) pôs um título no terminal (OSC 0/2), o título
é o nome e o ícone diz quem é ("Contexto rex-linux-client" com o ícone do
Claude), sem caminho; título de shell parado não conta. Nome dado à janela
vence os dois. **Antigravity** (dono, 2026-12-14; como o Orca faz): o `agy`
não põe título no terminal, mas dá um título à conversa num SQLite dele
(`~/.gemini/antigravity-cli/conversation_summaries.db`). Cada `agy` em
execução segura `presence/<id da conversa>.lock`; pelo pid do painel o
Exodus acha o lock em `/proc/<pid>/fd` e lê o título (só leitura). Esse
título vence o do terminal. Relê quando muda o conjunto de painéis com
`agy` e quando a pasta dele muda (`notify`, sem polling). Só no host
local; `agy` recém-aberto, sem mensagem, ainda não tem título. Caminho sempre com `~` no lugar do home e cortado **no meio**,
guardando o fim (`~/…/exodus-demo`): a mesma regra vale no editor, no Git e na
busca (`path_text.rs`). Num agente com título, o título no lugar do caminho.
O rótulo automático do Rex (`Window 698ce153`) nunca aparece: vale o nome do
agente, do processo ou do shell. Cabeçalho da sessão: nome apagado + `+` (nova
aba) + `⌄` (recolher), os dois **só no hover** (recolhida, o `›` fica). Cabeçalho
do host: ícone (notebook/monitor/servidor) + nome em destaque + `+` (nova sessão
naquele host, só no hover e só com conexão; dono, 2026-12-14). Ícones da casca são SVG
nossos (traço de 1,5 px, grade de 16), nunca glifo de fonte.

### Qual ícone (prioridade, o primeiro que casar vence)

1. **Agente de IA rodando** → logo do agente (Claude Code, Antigravity, Codex,
   Grok, Gemini CLI, OpenCode). Nome = nome do agente.
2. **Linguagem/runtime rodando** no primeiro plano → ícone dela (node, bun,
   deno, python, php, java, go, ruby, rust/cargo, dotnet, elixir…, e
   ferramentas fortes: docker, psql, mysql, redis-cli, nvim/vim, ssh).
   Nome = processo.
3. **Tecnologia da pasta** (shell parado numa pasta de projeto) → ícone da
   tecnologia detectada, como o Starship faz. Nome = shell.
4. **Nada especial** → ícone genérico de terminal `>_` e o caminho, como no print
   (`zsh ~`).

### Detecção

- **Processo:** `com.superlogical.terminal.process` → `foreground`; rótulo pelo
  primeiro de `script`, `argv0`, `name`. Agentes em node achados pelo `script`.
- **Pasta:** `com.superlogical.terminal.list_dir` (com arquivos) no `cwd` do
  shell — funciona igual em host remoto, sem acesso direto ao disco. Regras
  portadas do **Starship** (`detect_files` / `detect_extensions` /
  `detect_folders` de cada módulo, ISC): `package.json` → Node (refinado por
  `next.config.*`, `vite.config.*`, `nest-cli.json`, `angular.json`…),
  `Cargo.toml` → Rust, `go.mod` → Go, `pyproject.toml`/`requirements.txt` →
  Python, `composer.json` → PHP (`artisan` → Laravel), `pom.xml`/`build.gradle*`
  → Java/Kotlin, `Gemfile` → Ruby, `*.csproj` → .NET, `mix.exs` → Elixir,
  `pubspec.yaml` → Flutter/Dart, `Dockerfile`/`compose.yaml` → Docker,
  `*.tf` → Terraform. Framework vence linguagem.
- **Quando checar:** só por eventos do server (`process_changed`,
  `pwd_changed`, `title_changed`) + ao abrir a aba. Sem polling. Resultado da
  pasta em cache por `(host, cwd)`.

### Os ícones

- Glifos do **Simple Icons** (simpleicons.org, SVG CC0) em **branco**, sobre
  **fundo na cor da marca** (o próprio Simple Icons fornece o hex), num
  **retângulo arredondado** um pouco mais largo que alto (dono, 2026-12-14:
  largura = 1,3 × altura, tamanho travado), cantos de ~22% da altura, glifo
  centralizado sem esticar. Agentes: logo em cores sobre
  branco, como o Antigravity no print, quando a marca é colorida.
- Embutidos no binário (SVG → atlas na GPU), mapa `tecnologia → (svg, cor)` num
  arquivo de dados único, fácil de estender.
- Terminal genérico: `>_` verde sobre cinza escuro (como no print).

### Estados da linha

- `•••` animado = **agente trabalhando** (só os pontos, como no Rex; o
  tempo fica na dica) (`program_status` = `working`; ver seção Agentes).
- Ícone empilhado (cartões atrás) = a aba tem mais de um painel (ver
  "Multiplexador"). Até dois cartões atrás, mais escuros, cada um 14%
  menor, centrados e subindo 3 px reto (dono, 2026-12-18, como a pilha
  do app do Claude): menores, a beira de cima mostra os cantos inteiros.
- Ponto azul no ícone = bell/aviso não visto.

### Topo e rodapé da lateral

**Topo** (dono, 2026-12-13): abaixo da barra (recolher lateral) e acima
dos hosts, o **campo de busca** no estilo da busca global (dono,
2026-12-28: todos os campos de busca iguais): pílula de cantos inteiros
no fundo do selecionado, 28 px de altura, 6 px abaixo dos botões do topo, lupa,
"Buscar" e o atalho (Ctrl+K; Ctrl+Shift+K também vale) discreto à
direita. O modal abre sobre o véu escuro das Configurações, no tom da
lateral do tema (dono, 2026-12-16). Clicar abre a busca global (o modal); o campo não guarda
texto, então é um botão: cursor de mãozinha, não o I (dono, 2026-12-14).
Depois dele, o "N precisam de você".

**Busca global** (dono, 2026-12-26: no formato da paleta do Rex no
celular, substituindo a lista de abas e notas): campo em pílula com a lupa
e um `×` redondo ao lado, linhas de 40 px arredondadas, a escolhida no tom
do destaque do tema (coral no Noemi, rosa no Monokai), o atalho e o `›` à
direita.

- **Campo vazio:** os comandos principais, nesta ordem: Ir para sessão… ›,
  Trocar host ›, Nova sessão, Nova aba, Adicionar host remoto…, Abrir
  porta…, Reabrir aba fechada, Configurações….
- **Digitando:** grupos "Abas e sessões", "Comandos", "Configurações" e
  "Notas", o grupo com o melhor resultado primeiro. Acha pelo nome em
  português ou inglês, por sinônimos e sem acento ("sessao").
- **`›` abre um subnível** no mesmo modal, com o nome dele no campo:
  sessões, hosts (e as sessões do host), portas, tema, modo, idioma, fonte,
  tamanho, cursor, fechar a última aba, impedir suspensão. A opção em uso
  tem ✓ e já vem escolhida. Esc ou Backspace com o campo vazio volta à
  raiz como estava.
- **Liga/desliga** (notificações, som, cursor piscante,
  tampa): a chave na linha, Enter troca sem fechar a busca.
- **Tema:** subir e descer já mostra o tema (prévia sem gravar); Enter
  grava, sair desfaz.
- O que precisa de formulário (hosts, atalhos, agentes) abre as
  Configurações na página.

**Rodapé** (dono, 2026-12-14): tudo à esquerda, botões de 32 px com ícone
de 18 px, cada um com tooltip: configurações, apps (grade), o pulso
(agentes) e o café (manter o computador ligado). O `≡` de ordenação saiu
(dono, 2026-12-23): a ordem é sempre a manual. O ↺ de reabrir aba fechada saiu (dono, 2026-12-18: ícone de refresh
não diz "reabrir"); reabrir é `Ctrl+Shift+T` e o aviso de desfazer.

**Modo agentes** (dono, 2026-12-18, como a lista do app do Rex no
celular; nada de painel novo): o pulso do rodapé troca a árvore da
lateral pela lista de todos os agentes de todos os hosts, em "Precisa de
você" (`blocked` ou erro), "Trabalhando" e "Concluído" (terminou ou
parado), o mais recente primeiro. A linha: ícone (ponto azul se terminou
e não foi visto), nome da aba ou a pergunta de quem espera, a marca de
estado, a sessão (e o host, com mais de um) e "há 4 min". Clicar leva à
aba; o pulso de novo volta às sessões. O "N precisam de você" some
nesse modo (o grupo já diz). Só agentes de abas abertas: o Rex não
guarda o estado de terminal fechado.

**Aviso de desfazer** (dono, 2026-12-18): fechar aba, painel ou sessão
mostra embaixo, no centro da coluna principal, "Aba fechada", o atalho
de reabrir e a contagem dos ~60 s que o Rex guarda o que fechou (depois
ele mata os processos), com "Reabrir" e `×`. Reabrir tira o aviso. A lupa saiu
daqui (o campo do topo faz o papel). O "olho" do Rex fica fora da v1.

**Aviso de painel fechado sozinho** (dono, 2026-12-23): quando o programa
de um painel sai com erro (código ≠ 0 ou sinal), o Rex tira o bloco e o
painel sumia sem explicação. Agora aparece no mesmo lugar "Painel
fechado: <título>" e o código, por 20 s, com `×`. `exit` com 0 não
avisa: foi a pessoa que pediu.

### Janela

(dono, 2026-12-17) Reabre com o tamanho, a posição e o maximizado/tela
cheia de quando fechou (`~/.local/state/exodus/window.json`). Grava ao
fechar e meio segundo depois de cada mudança (o app morto sem fechar
também guarda). No Wayland a posição é do compositor (o GNOME põe onde
quiser); o tamanho e o maximizado valem. Se a posição gravada não cai em
nenhuma tela (monitor desligado), centraliza com o tamanho gravado.

### Versão nova

(dono, 2026-12-14) Ao abrir e a cada 24 h o app pergunta ao GitHub pela
última release (`[notifications] updates`, ligado por padrão; build de
desenvolvimento não pergunta). Mais nova que a que roda:

- **Cartão discreto no pé da lateral**, acima do rodapé, no estilo do
  macOS: "Nova versão disponível", "Exodus X.Y.Z", botão azul **Atualizar**,
  link **Novidades** (a página da release) e `×` no canto. O `×` dispensa
  só aquela versão; a próxima volta a aparecer.
- **Notificação do sistema** uma vez por versão (se as notificações
  estão ligadas). O que já foi avisado/dispensado mora em
  `~/.local/state/exodus/update.json`.
- **Atualizar** (instalado pelo instalador de uma linha, em `~/.local`):
  aba nova "Atualização do Exodus" na sessão em foco (se o foco é de um
  host remoto, na primeira sessão local; sessão nova só sem nenhuma;
  dono, 2026-12-23) rodando o one-liner como programa da aba; a aba fica aberta no fim com "Reinicie o Exodus".
  Não reinicia sozinho. Instalado por `.deb`/AppImage: abre a release.
- **Depois de atualizar** (dono, 2026-12-17): na primeira abertura da
  versão nova, o mesmo cartão mostra "Atualizado", "Exodus X.Y.Z" e o link
  **Ver o que mudou** (a página da release dessa versão no GitHub). O `×`
  ou o link fecham. A última versão aberta mora no `update.json`;
  instalação nova não mostra (o boas-vindas cuida dela). Quem já tinha
  sido avisado da versão que agora roda também conta como atualizado.

## Agentes: estado, atenção e histórico (ref: `ios/IMG_8023`)

O Rex já sabe o estado dos agentes: programas reportam status por **OSC 7501**
e o Claude Code faz isso nativamente (verificado ao vivo: `state: working`,
`msg`, subtarefas com id). O terminal do Rex emite eventos — sem polling:

| Evento do bloco | Uso no Exodus |
| --- | --- |
| `program_status_changed` / `_removed` | estado do agente na aba |
| `desktop_notification` (OSC 9/777) | notificação nativa (além do bell) |
| `bell` | ponto azul + notificação |
| `process_changed` | troca de ícone (agente/linguagem/terminal) |
| `pwd_changed` | caminho da linha + detecção da tecnologia da pasta |
| `title_changed` | título da aba (o Claude põe o assunto: "Contexto rex-linux-client") |
| `progress_report` | barra de progresso fina sob a linha (OSC 9;4) |

### Estados na linha da aba

| Estado (`state`) | Visual | Notifica? |
| --- | --- | --- |
| `working` | `•••` animado (tempo decorrido só na dica) | não |
| `blocked` (`permission`/`question`/`auth`) | selo laranja "precisa de você" | **sim** |
| `done` | ✓ verde até você focar a aba | **sim** (se a janela não está focada) |
| `error` | selo vermelho | **sim** |
| `idle` / sem registro | nada | não |

`msg` do status aparece no tooltip/hover da linha (texto puro, cortado).

### Histórico

O server guarda só o estado atual; o **Exodus grava as transições** num
SQLite local (`~/.local/state/exodus/history.db`): agente, host, sessão, aba,
pasta, início, fim, duração, estado final, `msg` final. Limite: só registra
enquanto o Exodus está aberto (o servidor não guarda passado).

- v1: hover/menu `•••` da aba mostra "trabalhando há 12 min" ou "terminou há
  3 min · durou 8 min" e as últimas execuções daquela aba.
- Depois (painel direito): visão "Atividade" com todas as execuções, filtro por
  host/agente.

### Agente esperando resposta (`blocked`) — destaque forte (dono, 2026-12-13)

Acontece com frequência; tem de ser impossível não ver e rápido de resolver.

1. **Linha da aba**: a `msg` do agente vira o **nome da linha**, sem
   caminho ("Allow pnpm db:migrate?", como no Rex para Mac e iOS; dono,
   2026-12-14), com o selo laranja do motivo ("pergunta" / "permissão" /
   "login") à direita. Sem `msg`, o nome de sempre. Antes era uma segunda
   linha laranja embaixo do nome.
2. **Topo da lateral**: "N precisam de você"; clique vai para a primeira.
3. **Ctrl+Shift+J** (`agent.next_waiting`): vai para a próxima aba em
   `blocked`, em qualquer sessão/host; repetir percorre as demais.
4. **Contador no ícone da dock** (`com.canonical.Unity.LauncherEntry` no D-Bus,
   suportado pela dock do Ubuntu e Dash to Dock; sem suporte = nada).
5. **Notificação com ação "Abrir"** que foca a aba; residente até responder e
   retirada sozinha quando o agente sai de `blocked`.
6. **Tempo esperando** ("esperando há 4 min") na dica da linha.

Tudo por evento, sem polling.

### "Precisa de atenção"

Abas em `blocked`, `done` não visto ou `error` acendem uma bolinha na cor de
destaque do tema, colada no nome da sessão e do host (mesmo recolhidos), para
achar rápido o que precisa de você. Sem número (dono, 2026-12-16): quantas e
qual estado ficam no "N precisam de você" do topo e no status de cada aba.

### Retomar depois de reiniciar (dono, 2026-12-17)

Reiniciou o PC com agentes abertos: ao abrir o Exodus, cada um volta no
mesmo painel com a conversa de antes, sem perguntar (como no Orca). O Rex
devolve o bloco com o shell na mesma pasta; o Exodus digita o comando de
retomar do agente, com as flags de quando foi aberto (modo, modelo,
permissões), sem o prompt solto.

- Claude Code: `claude … --resume <id>` (id em `~/.claude/sessions/<pid>.json`).
- Antigravity: `agy … --conversation <id>` (o `presence/<id>.lock` aberto).
- Codex: `codex resume … --last` (a conversa roda num serviço à parte, sem
  id no processo do painel: retoma a mais recente da pasta).

**Atrás de um wrapper** (dono, 2026-12-28: o Claude rodava por um wrapper,
como `op run -- claude …`, e não voltava): se o primeiro plano não é
agente, procura o agente entre os filhos; se o agente tem um pai até o shell
com o nome dele nos argumentos, a retomada passa por esse pai
(`op run -- claude --model opus --resume <id>`, flags as que o wrapper
recebeu). A pasta das conversas do Claude segue o `CLAUDE_CONFIG_DIR` do
processo.

Sem instalar ganchos nos agentes (o Orca instala): só lê os arquivos que
eles já mantêm. Saiu do agente com o Exodus aberto, esquece; só retoma o
que estava aberto quando a máquina desligou (`boot_id` diferente). Só host
local. Anotações em `~/.local/state/exodus/resume.json`.

## Boas-vindas

Primeiro acesso (dono, 2026-12-16): sem tela nova, quatro etapas no
cartão do terminal, no jeito do "O que há de novo" da Apple. Logo do app
em destaque na primeira; em cada uma, título, subtítulo e três recursos
(ícone no destaque do tema, título forte, descrição apagada). Embaixo,
fixos: pontos das etapas, **Continuar** (pílula no destaque) e **Pular**
(texto discreto; some na última, que diz "Começar"). Enter/→ avançam, ←
volta, Esc pula; o foco fica nela (nada vaza para o shell). Ao fim ou ao
pular, o terminal volta e `~/.local/state/exodus/welcome` impede que ela
apareça de novo. Medição (`--bench`) não mostra.

## Apps como painéis (Git, Arquivos, Notas)

Desde 2026-12-16 (dono) não há mais painel direito com abas: **Git ·
Arquivos · Notas** são painéis como os terminais, cada um no seu cartão
(raio 14, cabeçalho de 38 px com ícone, nome, maximizar e fechar).

- **Por aba:** cada aba da lateral tem os apps dela, e trocar de aba troca o
  layout inteiro. Uma vista de cada app para a janela: o Git segue o
  terminal focado (repositório do `cwd`, na máquina dele), Arquivos a pasta
  do último terminal focado; as Notas são globais.
- **Ancorados:** a árvore dos terminais é do Rex, que só guarda terminais.
  Cada app fica ao lado de um terminal, de outro app ou da área inteira, e
  a tela é a árvore do Rex com os apps encaixados por cima
  (`workspace/dock.rs`). Por isso os outros clients do Rex não veem os apps
  (limite aceito pelo dono). Terminal que fecha: o app ancorado nele passa
  para a borda da área.
- **Arrastar** pelo cabeçalho: solto na borda de um terminal ou de outro
  app, fica daquele lado dele; no meio de outro app, os dois trocam de
  lugar; a menos de 28 px da borda da área, fica ao lado de tudo (a faixa
  acende); no meio de um terminal vale a borda mais perto (o Rex não troca
  terminal por app). Terminal arrastado não cai em app.
- **Tamanho:** a mesma alça de 6 px; arrastar muda a fatia do app, duplo
  clique iguala. Abrir cresce do zero com a mola das divisões.
- **Abrir:** o menu dos apps (borda direita da aba), a pasta e o chip do Git
  no cabeçalho de um terminal (à direita dele; de novo, fecha) e o
  Ctrl+Shift+E (`panel.toggle`): com apps na aba, esconde todos; de novo,
  devolve no mesmo lugar; sem nenhum, abre o último app usado (`[panel]
  tab`). Aba de editor também aceita apps (o editor vira um cartão).
- **Foco:** clicar no cartão foca o app (borda no destaque a 45%; o
  terminal apaga); clicar num terminal ou trocar de aba devolve o foco a ele.
- Onde cada aba deixou os apps fica em `~/.local/state/exodus/docks.json`
  (abas fechadas saem na próxima gravação).

### Arquivos

No jeito do explorador do VS Code (dono, 2026-12-16): a árvore da pasta do
**último terminal focado** (focar um editor não muda), pastas antes, sem
`.git`; a busca fica sempre no topo (pelo nome antes do caminho; num
repositório, só o que o `.gitignore` não esconde). O arquivo abre no
**cartão ao lado dos terminais**, o mesmo do diff do Git: um só cartão, o
último aberto aparece. É o editor de sempre (Ctrl+S, aviso de mudança no
disco). Host remoto ainda não.

Visual no jeito da lista do Finder (dono, 2026-12-28):

- **Ícones** do mesmo pack da lateral e das abas do editor (Simple Icons
  e Devicon, logo na cor da marca, sem fundo). O que não é marca (pasta,
  imagem, compactado, texto) é desenho nosso em `assets/ui/`. A **pasta é
  da cor de destaque do tema**, não um azul fixo.
- Oculto (`.algo`) e ignorado pelo git a 50 %; linhas zebradas bem de
  leve; seleção em pílula na cor de destaque com texto branco. Com a
  lista focada a pílula é do cursor do teclado, e o arquivo aberto no
  cartão fica cinza (a seleção inativa).
- **Estado do git** no fim da linha: a letra do painel Git no arquivo, um
  ponto na pasta com mudança dentro (cor da mais forte).
- Busca em pílula com lupa, igual à busca global e à da lateral.
- Rodapé com o caminho (pasta da árvore › … › linha), cada parte
  clicável. Com o painel largo (≥ 560 px: maximizado ou esticado), as
  colunas Modificado, Tamanho e Tipo.

Uso:

- Teclado: ↑/↓ andam, → abre a pasta, ← fecha ou sobe, Enter abre, Esc
  volta para a busca (↓ na busca entra na lista). **Espaço pré-visualiza**
  como o Quick Look: imagem por cima da lista, texto no cartão, o resto
  com tipo e tamanho.
- Clique direito: abrir, abrir com o app do sistema, mostrar no
  gerenciador, terminal aqui, copiar caminho (completo e relativo), novo
  arquivo, nova pasta, renomear (campo de nome embaixo da busca) e lixeira
  (`gio trash`, a do Nautilus).
- Arrastar a linha para o terminal cola o caminho, igual a um arquivo
  vindo do gerenciador.
- Atualiza sozinha (vigia a raiz, as pastas abertas e o `.git`); abrir
  um arquivo no cartão por outro caminho revela ele na árvore.

O cartão (diff ou arquivo) muda de lado arrastando pelo cabeçalho: soltar
perto da borda esquerda, direita, de cima ou de baixo da área da aba põe ele
ali, salvo em `[panel] card`. Ele fica em volta da árvore inteira (terminais
e apps).

### Editor

O mesmo editor no cartão, nas notas e em aba própria. Visual no jeito do
Xcode e do Quick Look (dono, 2026-12-28):

- **Título** do cartão: ícone do tipo (o pack da aba Arquivos), nome e ●
  de não salvo. Embaixo, o **caminho** como a barra do Finder: `~` na casa,
  as pastas de cima viram "…" antes da mais perto do arquivo, e cada pasta
  clicável mostra ela na aba Arquivos (aberta e dentro dela) ou no
  gerenciador do sistema.
- **Botões de ícone** com dica, à direita do caminho: prévia (só em
  Markdown), quebra de linha (acesa na cor de destaque), ver mudanças,
  comparar com a área de transferência, formatar (quando há) e salvar.
- **Barra de status** embaixo: linha e coluna, cursores, só leitura; à
  direita o recuo adivinhado do arquivo, LF ou CRLF e a linguagem.
- **Guias de recuo** finas em cada nível (a linha vazia segue o vizinho) e
  **moldura no par** do parêntese, colchete ou chave junto do cursor.
- **Realce** de 23 linguagens, com INI (`.desktop`, `.service`,
  `.editorconfig`), Lua, Ruby, Makefile e `.env` (pela gramática do Bash).
- **Imagem** abre no cartão (reduzida para caber, nunca esticada), com
  tamanho e tipo no rodapé; clicar num caminho de imagem no terminal
  também. Outro binário abre a pasta.
- **Prévia de Markdown** (botão do olho ou Ctrl+Shift+M): coluna de
  leitura centrada, títulos com linha, código em mono num fundo leve,
  citação com barra, tabelas e links clicáveis.
- **Abrir arquivo** (Ctrl+Shift+O, o "Open Quickly" do Xcode): subnível
  da busca global com os arquivos do projeto do terminal focado (raiz do
  git, ou a pasta), com a busca da aba Arquivos; Enter abre no cartão. O
  Ctrl+P fica com o histórico do shell.
- **Ao salvar** (Configurações › Arquivos, `[editor]` no `config.toml`,
  desligados por padrão): tirar espaços do fim das linhas e terminar com
  uma quebra. As trocas seguem o cursor e entram no desfazer; Markdown
  mantém o espaço do fim (dois espaços são quebra de linha lá).

### Notas

No jeito do Apple Notes (dono, 2026-12-14): o app mostra só a lista,
sem pastas e sem fixar. A nota abre no **cartão ao lado dos terminais**, o
mesmo da aba Arquivos, no editor de sempre (dono, 2026-12-16: um editor só,
menos telas e menos código).

- Globais (sem nota por projeto por enquanto), arquivos `.md` em
  `~/.config/exodus/notes/` — entram no backup junto com a config.
- **Lista:** busca e "Nova" no topo; seções por data (Hoje, Ontem, Últimos
  7 dias, Últimos 30 dias, o mês, o ano). Cada linha: título em negrito, a
  data curta (hora, "Ontem", o dia da semana ou a data) e a prévia da
  segunda linha. A nota aberta no cartão fica marcada. Clique direito
  pergunta se apaga (vai para `.trash/`; o cartão dela fecha).
- **Título = primeira linha** da nota (`#` some), na lista e na busca.
- **No cartão:** o editor de sempre, com realce de Markdown, Ctrl+S e ●
  de não salvo; arquivo editado fora recarrega e, com edição local, o
  aviso do editor pergunta qual fica.

### Git (nível "Source Control" do VS Code)

Escopo (dono, 2026-12-13): **só git local**, completinho e visualmente fácil —
ver arquivos modificados e o diff, stage/unstage, commit, push/pull, stash e
histórico com grafo. **Sem PR/MR e sem integração com GitHub/GitLab** (nada
de login, API ou review): o que o `git` CLI faz no repositório e no remoto.
Prioridade visual: diff legível e stage de um clique; o resto não pode
atrapalhar isso.

**De qual painel é** (dono, 2026-12-14: com dois painéis, um em repositório e
outro não, não dava para saber de quem era o Git):

- Cada painel num repositório local mostra o chip `⎇ branch` no cabeçalho
  (lido do `HEAD` no disco, sem rodar git); fora de repositório, nada.
  Clicar foca o painel e abre o Git dele.
- O chip do painel que o Git está mostrando fica **azul**.
- O topo do Git diz o repositório e o painel de onde veio.
- Focar um painel fora de repositório não troca o Git: ele fica no último e
  avisa ("o painel focado não é repositório: fica neste").

**Visual** (dono, 2026-12-14: "mais cara de Apple"; a lateral é a régua;
2026-12-28: "as melhorias do Files no Git"): topo com o nome do repositório
em destaque e, à direita, Fetch · Pull · Push em ícones com dica; embaixo a
branch numa pílula com ícone, ↑↓ em selos e a origem. Mudanças · Histórico ·
Stash num controle segmentado, com a contagem num selo pequeno (na cor de
destaque na aba ativa). A caixa do commit num cartão arredondado com o botão
na cor de destaque na largura toda. As linhas de arquivo são as da aba
Arquivos: 28 px, ícone do mesmo pack, nome que encolhe com "…" e a pasta
apagada depois, letra do estado no fim na cor dela, zebra leve; o arquivo
aberto no diff fica na pílula da cor de destaque (com a lista focada, a
pílula é do cursor e o aberto fica cinza). Stage/unstage/descartar em ícones
de 14 px (com dica) no hover; faixas de aviso em cartões arredondados.

- **Mudanças**: grupos Conflitos / Staged / Alterações / Não rastreados, com
  contagem; ações por arquivo (abrir diff, stage, unstage, descartar com
  confirmação) e por grupo (stage all, unstage all). Busca em pílula acima
  dos grupos (filtra pelo caminho; contagem e stage all valem para o que
  está na tela) e, ao lado, lista ↔ árvore (pastas com a seta e a pasta na
  cor de destaque, fecham com um clique).
  - **Teclado** (dono, 2026-12-28: "espaço faz stage"): ↑/↓ andam (com um
    diff aberto, ele segue), Home/End, Enter abre o diff, **Espaço faz stage
    ou unstage** e passa ao próximo, Backspace/Delete descartam perguntando;
    ↑ no primeiro volta à busca, ↓ na busca entra na lista.
  - **Clique direito**: abrir o arquivo no editor, stage/unstage, descartar,
    mostrar na aba Arquivos, terminal na pasta, copiar caminho (completo e
    relativo) e, no não rastreado, adicionar ao `.gitignore`.
  - **Arrastar** a linha para o terminal cola o caminho, como no Files.
  - **Atualiza sozinho**: além do `index`/`HEAD`, vigia cada pasta que o git
    não ignora (sem subpastas, então `target/` e `node_modules/` não gastam
    vigia); arquivo salvo por outro programa aparece sem clicar.
- **Diff**: lado a lado ou unificado, realce de sintaxe, navegar entre trechos;
  **stage/unstage por trecho e por linha selecionada**. Abre num **painel
  próprio à direita dos terminais** (dono, 2026-12-14: no painel do Git
  ficava apertado), com maximizar e fechar; clicar em outro arquivo troca o
  diff no mesmo painel.
- **Commit**: caixa de mensagem (contador de 72 só a partir de 50 no
  assunto, ou com aviso), commit, amend; aviso se nada staged.
- **Sincronizar** (dono, 2026-12-14; em 2026-12-28 voltaram Fetch, Pull só
  com avanço rápido e Push em ícones no topo, para quando se quer um só). O
  botão azul é **Commit** enquanto há o que commitar e vira **Push** quando
  não há:
  puxa com rebase (`--autostash`) e envia; branch nova é publicada. Conflito
  para o rebase no meio e uma faixa oferece **Continuar** (sem conflito
  aberto) ou **Abortar** (volta como estava).
- **Branches**: trocar, criar, apagar, renomear; busca rápida.
- **Stash**: criar (com mensagem), aplicar, pop, apagar, ver diff.
- **Histórico**: log com grafo de branches, avatar com as iniciais do autor
  (cor de uma coluna do grafo, estável por nome) e data relativa; ver commit
  (arquivos como na lista de mudanças: ícone, +/− e letra; diff), copiar
  hash.
- **Conflitos**: marcar trechos, aceitar nosso/deles/ambos por trecho, marcar
  resolvido.
- **Blame** do arquivo no diff (opcional, se couber).

**Implementação:** comando `git` de verdade (porcelain v2 / `-z`), atrás de um
`GitRunner` com duas versões: local (processo direto) e remota (comando rodado
num bloco escondido do Rex na máquina do terminal — **a validar**; se não der, a
v1 sai com Git só em host local e o remoto vira item seguinte). Nada de libgit2:
o comportamento fica idêntico ao `git` que o dono já usa (hooks, config,
credenciais, gitleaks).


### Portas

No jeito do VS Code Remote (dono, 2026-12-26): os projetos rodam num host
remoto e o dev server precisa abrir no notebook. Vale só para host remoto.
Sem aviso e sem app no painel (dono, 2026-12-26: avisar cada porta e o
app Portas eram informação demais).

- **Chip** `⇄ 8010` no cabeçalho do painel, à direita do chip do git, um
  por porta que um programa do terminal ouve, até dois e depois `+N`.
  Apagado sem túnel, no destaque com túnel nesta máquina. Clicar abre no
  navegador; o `+N` abre a lista de portas na busca.
- **Mesma porta** dos dois lados, porque os apps gravam
  `localhost:<porta>` em `APP_URL`, cookies e redirects OAuth. Ocupada
  aqui (em `127.0.0.1` ou `::1`), a próxima livre, sem aviso. Só avisa se
  não deu para abrir.
- **Na busca:** "Abrir porta… ›" lista as portas dos terminais remotos
  (sessão, programa, `localhost:` com túnel); Enter abre no navegador. Um
  número digitado vira "Abrir a porta N" na sessão do terminal focado:
  o caminho do que nenhum terminal ouve (`docker compose up -d`).
- **Túneis de outros clients** (o `rex forward` de um script) desta
  máquina são reusados em vez de abrir outro.
- **Ao fechar o app**, os túneis dele fecham no host. O túnel é nativo
  (`rex.data.bytes.v1`, PROTOCOL.md §9) e serve a qualquer host.
## Moses (dono, 2026-12-28)

Regras em PLAN § 7.9.

- **Lateral:** linha fixa logo abaixo da busca, acima do "N precisam de
  você": avatar pequeno, o nome (padrão "Moses") e as marcas de estado do agente (`•••`,
  espera). Aberto, a linha fica no fundo do selecionado do tema, como uma
  aba. A sessão dele não aparece na árvore dos hosts.
- **Aberto:** é uma aba como qualquer outra (dividir, abrir Git, Arquivos,
  Notas, editor). À esquerda o terminal com o agente; à direita o app
  **Moses**: o perfil (avatar grande, nome, comando), os arquivos
  (`SOUL.md`, `MEMORY.md`; clicar abre no editor) e as rotinas (nome,
  quando, última execução), só para ver, com a dica de pedir ao Moses
  para mudar.
- **Sem configurar:** o cartão mostra o estado vazio: avatar grande,
  título, subtítulo e o botão "Configurar o Moses →", que abre
  Configurações › Agente.
- **Onde roda:** no perfil, embaixo do comando, um chip "Neste computador"
  / "Em vps ▾" abre a lista dos hosts (✓ no escolhido, "desconectado"
  apagado); um clique troca, e a tela abre a conversa do host novo. A linha
  da lateral diz o host quando não é este computador. Host fora do ar: o
  cartão mostra o rosto, "vps está desconectado" e os botões "Usar este
  computador" e "Configurações".
- **Nome e foto** são do dono (Configurações › Agente › Identidade): o
  rosto no cartão abre o seletor de arquivos; a foto sai recortada em
  círculo; "Usar o padrão" volta ao rosto do Sinai.

## Configurações (ref: `mac/IMG_8019`, `ios/*`)

Layout macOS: **painel por cima da janela principal** (dono, 2026-12-14: a
janela própria tinha o mesmo fundo do app e sumia atrás; agora véu escuro
atrás, borda clara e sombra larga; Esc, Ctrl+W, × ou clique no véu fecham),
**lista de categorias à esquerda e conteúdo à direita**, conteúdo em cartões agrupados (estilo iOS). Categorias v1: Hosts,
Aparência, Terminal, Notificações, Atalhos, Sobre. Detalhe em PLAN.md §7.1.

**Cara de iOS/Mac** (dono, 2026-12-14, com prints dos Ajustes do iPhone como
referência): escolha única é **lista com ✓** no destaque (idioma,
fonte, "ao fechar a última aba", suspensão), sem controle segmentado.
Modo: duas miniaturas da janela (Claro/Escuro, nas cores do tema de cada
lado) com nome e bolinha de seleção embaixo, e a linha **Automático** com
chave. Temas claro e escuro (dono, 2026-12-17, com o Rex do celular de
referência): galeria de **3 por linha**, cartão com `Aa`, `~/` num chip,
o cursor e a paleta 0–7 em bolinhas sobrepostas; a escolhida ganha um
anel de destaque em volta e o nome aceso, sem bolinha de seleção. Tamanho da fonte: **slider de passos** (`A`
pequeno, trilho com um ponto por passo, bolinha branca, `A` grande; clicar
ou arrastar). Chave ligada verde (`#34c759`). Dicas longas viram nota
cinza embaixo do cartão. O véu atrás bloqueia o mouse (`occlude`): o
clique não chega aos terminais. O `+` no topo da lateral abre direto em
Hosts com o formulário de adicionar.

## Idioma (2026-12-13)

Interface em **inglês por padrão**, curto e no tom do macOS ("Close
Session", "No Results", "1 min ago"); `pt-BR` é o texto original. Segue
o `LANG` (pt* → pt-BR, resto → en) e Configurações › Idioma
(Automático / English / Português (Brasil)) troca ao vivo. Plural e
tempo relativo vêm do catálogo, nunca de concatenação. Para acrescentar
um idioma: um `locales/<tag>.toml` em `crates/exodus-app` (passo a passo
no [README da crate](../crates/exodus-app/README.md#idioma-i18n)).

## Movimento (dono, 2026-12-15: "tudo apple like")

Tudo mexe do mesmo jeito, com os valores de `crates/exodus-app/src/motion.rs`:
entra rápido e assenta devagar, sem enfeite. O GPUI respeita o "reduzir
movimento" (`App::reduce_motion`): nesse caso desenha direto o estado final.

| Onde | Como | Valor |
| --- | --- | --- |
| Divisória entre painéis (atalho, duplo clique, layout novo do Rex) | mola de layout, sem quicar | `LAYOUT` (~250 ms) |
| Arrastar a divisória | segue o mouse, sem mola | — |
| Dividir painel | o painel novo abre do zero com a mola de layout | `LAYOUT` |
| Fechar painel | o lado dele recolhe e o cartão some; só então o pedido vai ao Rex | `COLLAPSE` 220 ms |
| `⌄` da lateral | um ícone só, que gira para `›` com um quique leve | `SNAPPY` |
| Sessões e abas abrindo na lateral | fade descendo 4 px | `REVEAL` 200 ms |
| Menu `≡` e busca | fade descendo 6 px | `POP` 170 ms |
| Diálogo e folha de Configurações | véu em fade; o painel em fade subindo 18 px | `SHEET` 260 ms |
| Página das Configurações | fade descendo 4 px a cada troca | `REVEAL` |
| Chave liga/desliga | a bolinha corre com mola e o fundo passa ao verde junto | `SNAPPY` |

Fora por enquanto: hover com transição de cor (o GPUI troca na hora) e
animação de altura (o GPUI não anima `height: auto`).

## Fora da v1 (visto nos prints, cortado)

- Onboarding / tela de boas-vindas.
- Layout alternativo com abas no topo (`mac/IMG_8014`, `IMG_8013`): só barra
  lateral.
- Popover de abas agrupadas (`mac/IMG_8015`).
- Painel de arquivos (árvore, criar/apagar/renomear): fora até o dono detalhar.
- Ícone do app alternativo, canal de update, "Remote Control", Integrations,
  Developer.

## Tokens (rascunho — calibrar com os prints)

| Token | Escuro | Claro |
| --- | --- | --- |
| fundo janela | `#16171b` | `#ececee` |
| cartão terminal | tema do terminal | tema do terminal |
| seleção lateral | branco 8% | preto 6% |
| texto secundário | branco 45% | preto 45% |
| destaque | `#3b82f6` | `#2563eb` |
| raio cartão / pílula | 10 px / 8 px | — |
| fonte UI | Inter 13 px (lateral 14 px), embutida no binário (OFL) | — |
| largura da lateral | 264 px | — |

### Tema da casca por parâmetros (dono, 2026-12-14)

Um tema é um arquivo só (formato do Ghostty, em `~/.config/exodus/themes/`):
as chaves de sempre pintam o terminal e as `exodus-*` pintam a casca.
Tema novo = copiar um arquivo e trocar cores, sem código.

| Chave | Pinta | Sem a chave |
| --- | --- | --- |
| `exodus-sidebar` | janela e lateral | token "fundo janela" |
| `exodus-card` | cartão dos painéis | fundo do terminal (importado) / token |
| `exodus-selected` | aba selecionada | véu (branco 11%) |
| `exodus-text` | texto principal | token |
| `exodus-text-dim` | texto secundário | véu (branco 60%) |
| `exodus-accent` | foco, botões, links | token |

Hover, bordas e divisórias continuam véus (branco no escuro, preto no
claro), então acompanham qualquer fundo. Embutido **Slate** (escuro): lateral
`#272a32`, aba selecionada `#373a41`, cartão `#0d1018`, texto `#f4f7ff`,
secundário `#a0a4a9`. As cores vieram do print do Rex no iPad; o cinza
secundário do print (`#8c9095`) foi clareado para passar 4,5:1 sobre a aba
selecionada (teste em `settings/themes.rs`).

Embutidos **Noemi** e **Noemi Light** (tons quentes, laranja nos
detalhes; `settings/themes/noemi.rs`). Escuro: lateral grafite `#2b2a27`,
terminal carvão `#141413`, aba selecionada `#4a2c22`, destaque coral
`#d97757` (borda do painel focado, cursor). Claro: lateral cinza `#e4e3de`,
terminal marfim `#faf9f5`, aba em pílula `#b8532f` com texto branco.
