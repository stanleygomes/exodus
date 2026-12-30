# Exodus — client do Rex para Linux — Plano

> Documento vivo. Atualizado durante o planejamento (entrevista em 2026-12-12).
> Status: **v1.0.0 lançada** (2026-12-17), validada pelo dono nas betas.

## 1. Objetivo

App desktop Linux, client do **Rex Personal Server**, para **substituir o Orca e o
terminal do dia a dia**. Um controlador de terminais: máquinas → sessões → abas na
esquerda, um terminal por aba no centro. Sincronizado com os clients oficiais (Mac,
iPhone): abrir/fechar/digitar aparece em todos.

## 2. Diretrizes (valem para todo o plano)

1. **Performance absoluta.** Se for mais lento que o terminal atual, não serve.
   Desempenho é critério de aceite, medido por benchmark automático (seção 6).
2. **Design estilo Apple**, seguindo o Rex Client do Mac. Interface desenhada pelo
   próprio app (não GTK): igual em qualquer distro, sem depender do tema nativo.
3. **Minimalismo.** Sessões → abas → 1 terminal por aba. Sem multiplexing (splits)
   por enquanto, sem config gigante, sem bloat.
4. **Compatível com o Rex Server.** O servidor é dono dos terminais; o client é uma
   vista. Logo, **depende do rex server** (decidido: sincronia exige isso).
   Sem server rodando na máquina, o Exodus sobe um sozinho (`rex server
   start`, modo invisível; dono, 2026-12-14). As formas de conectar estão
   no README (§ Ways to connect).

## 3. Decisões tomadas

| Tema | Decisão | Por quê |
| --- | --- | --- |
| Linguagem | **Rust** | ecossistema de GPU/UI/terminal maduro |
| UI | **GPUI** (framework do Zed), commit fixado | render na GPU, Wayland nativo, visual próprio |
| Motor de terminal | **libghostty-vt** via FFI (C ABI, Zig) | o server já usa Ghostty e manda snapshot no formato dele (`GHOSTSNP`) |
| Render do terminal | nosso, no GPUI (grade → glifos na GPU) | API de embedding completo do Ghostty é só macOS |
| Plano B (motor) | `alacritty_terminal` + `com.superlogical.terminal.format` (vt) | se o snapshot não casar com a libghostty-vt |
| Dependência do rex | obrigatória, sem modo local | sincronia entre clients |
| Shell / config | nada a portar: o shell roda no servidor, o `.zshrc` continua valendo | — |
| Dono do tamanho | **ao focar a janela/aba** o client chama `session.own_block` e redimensiona | resposta do dono (redimensiona os outros clients, aceito) |
| Máquinas | **várias** na barra lateral (local por unix socket + remotas via Tailscale) | dono tem outras máquinas |
| Ordem das sessões | guardada localmente (API não reordena sessões); abas via `session.move_window` | — |
| Notificações | `bell`, `desktop_notification` (OSC 9/777) e mudança de estado do agente (`blocked`/`done`/`error`) → notificação nativa (D-Bus); clicar foca a aba | eventos nativos do bloco terminal (verificado em `block_creator.list`) |
| Nome | **Exodus** | a saída: deixar o Orca e a dependência do Mac; é no livro de Êxodo que o tabernáculo (a morada portátil) é construído |
| Licença | MIT | deps compatíveis (GPUI Apache-2.0, Ghostty MIT) |
| Repo | `~/projects/exodus` | separado dos outros projetos; "Rex" fora do nome (marca da Superlogical) |

## 4. O que já sabemos do protocolo (Fase 0 — concluída)

Detalhe em [PROTOCOL.md](PROTOCOL.md); guia oficial: o server publica em `GET /llms.txt`
("para você escrever seu próprio client"); `make rex-docs` baixa do server local
(não versionado: o texto é da Superlogical).

- HTTP/1.1 no socket; WebSockets `/api/control` (`rex.control.v1`, JSON) e
  `/api/data` (`rex.data.terminal.v1`, binário).
- Auth: local = credenciais do socket; remoto = identidade Tailscale.
- Modelo: session → window (= aba) → layers/layout → block (= terminal).
- Stream: handshake com ticket (`data.connect`) → snapshot Ghostty → VT cru +
  mensagens de tamanho/tema/saída. Reconexão retoma do byte exato.
- Input: teclas estruturadas (`client.key`), paste (`block.event`).
- Tamanho: um por terminal, manda o dono (`session.own_block`).
- Revisão de API negociada (0–31), campos desconhecidos devem ser ignorados.

### Descobertas a partir dos prints do iPhone (2026-12-12)

- Hosts atuais do dono: `desktop` = esta máquina (`rex.<tailnet>.ts.net`) e
  `vps` (`rex-1.<tailnet>.ts.net`), ambos Rex 1.0.1.
- **Tema é do client:** o client empurra as cores com
  `com.superlogical.terminal.set_theme` (vale quando é dono do bloco). Ou seja,
  temas são responsabilidade nossa, não vêm do servidor.
- **Pareamento:** o server tem `server.pairing.*` (QR/código, identidade
  `paired_device`). Pode dispensar a máquina Linux de estar na tailnet —
  investigar o transporte do pareamento (marco da Fase 6).

## 5. Máquina alvo

Ubuntu 26.04 · GNOME · **Wayland** · Intel Iris Xe (integrada, Vulkan via Mesa) ·
notebook 1920×1080 + monitor ultrawide 3440 de largura · escala 1 (fracionária
habilitada no mutter) · 8 núcleos · 29 GB RAM. Terminal atual: Ptyxis / Orca.

## 6. Metas de desempenho (revistas no fechamento da v1)

Medidas por `make bench` (release, server isolado, grade de 283×81 a 329×81
células simulando o ultrawide) na máquina alvo. Números e método:
[bench/RESULTS.md](../bench/RESULTS.md), [bench/README.md](../bench/README.md).

| Métrica | Meta | Medido (2026-12-13) |
| --- | --- | --- |
| Tecla → eco aplicado (pipeline nosso) | ≤ 3 ms p99 | 1,85 ms |
| Tecla → quadro pintado | ≤ 20 ms p99 (1 vblank de 60 Hz + 3 ms) | 18,4 ms |
| Quadro normal (digitando) | ≤ 4 ms p99 | 0,34 ms |
| Quadro com `seq 1 200000` | ≤ 4 ms p99 | 1,20 ms |
| Pior caso (cor por célula): moldar, parte nossa | ≤ 4 ms p99 | 3,44 ms |
| Pior caso (cor por célula): quadro inteiro | ≤ 25 ms p99 | 18,7 ms |
| Vazão do feed | não pior que Ghostty | 204 MB/s (sem Ghostty aqui para comparar) |
| CPU parado | ~0% (sem redesenho) | 0 ticks e 0 quadros em 10 s |
| RAM com 20 abas (8 terminais vivos, como o app) | ≤ 300 MB | 271 MB (181 MB base) |
| Abertura até o primeiro terminal | ≤ 300 ms | mediana 221 ms; 226 ms com aba de editor salva |
| Trocar de aba | ≤ 1 quadro | logado (`troca de aba us=`), sem meta automática |
| Binário release / pacotes | sem meta | 64,6 MB sem símbolos; `.deb` 13,9 MB, `.tar.gz` 20,0 MB, AppImage 19,0 MB |

Metas que mudaram (eram rascunho):

- **Tecla → quadro ≤ 8 ms p99 → ≤ 20 ms.** A tela é de 60 Hz: o quadro
  com o eco espera o próximo vblank, até 16,7 ms, então o p99 fica em
  ~17–19 ms por construção, em qualquer terminal. O que é nosso (tecla até
  o eco aplicado no `Term`) ganhou meta própria de 3 ms.
- **Pior caso de cores ≤ 4 ms → 4 ms só para a parte nossa, 25 ms no
  total.** Com cor de texto e de fundo aleatórias em cada célula, o GPUI
  recebe uma primitiva por trecho (~23 mil) e o custo é dele. Moldar as
  linhas (nosso) cabe em 4 ms; o total serve só para pegar regressão.
- **RAM ≤ 200 MB → ≤ 300 MB, contando como o app.** Só a base (janela,
  GPU, fontes) já ocupa ~170–180 MB, e cada terminal com histórico cheio
  ~11,5 MB. O app mantém vivas as 8 abas mais recentes (as outras voltam
  com snapshot); com as 20 vivas seriam ~410 MB.
- **CPU parado** é medido com o pisca do cursor desligado: o pisca é o
  único timer permitido (um quadro a cada 600 ms, só com a janela ativa e
  o terminal focado).

## 7. Fases

0. **Descoberta do protocolo** — ✅ concluída.
1. **Spikes de risco** (decidem o resto):
   a. libghostty-vt compilando e chamada do Rust; carregar um snapshot real do Rex.
   b. Janela GPUI desenhando uma grade de terminal; medir frame no ultrawide/Iris Xe.
   c. Harness de benchmark (seção 6) rodando contra Ghostty/Ptyxis de referência.
2. **`rex-proto`**: crate do protocolo (control + data, unix socket e HTTPS remoto,
   hello/welcome, requests, eventos com `seq`, reconexão). Testes contra sessões
   descartáveis.
3. **Vista de terminal**: render, input, paste, mouse, seleção/clipboard, scrollback,
   resize + `own_block` no foco, tema vindo do server.
4. **Casca da UI**: barra lateral máquinas → sessões → abas; arrastar p/ reordenar,
   nova, fechar, reabrir (`client.undo_close`); navegação por teclado; visual Apple.
5. **Notificações e agentes**: estado do agente por `program_status_*`, histórico local (SQLite), notificações por `bell`/`desktop_notification`/estado → D-Bus.
6. **Várias máquinas**: lista de servidores, status de conexão, reconexão.
7. **Tela de configurações**: base nos prints do Rex iOS, cortada ao mínimo
   (seção 7.1 — aprovada).
8. **Acabamento**: .desktop, ícone, empacotamento, atalhos.
9. **Painel direito recolhível — entra na v1** (decidido 2026-12-13; desde
   2026-12-16 os apps viram painéis da aba): **Notas** e
   **Git**. Arquivos (árvore, criar/apagar/renomear) fica fora até o dono
   detalhar. Painéis fixos no binário, sem sistema de plugins. Detalhe em
   [DESIGN.md](DESIGN.md) § Apps como painéis.

### 7.1 Configurações — proposta (base: Rex iOS, sem bloat)

Layout do Rex macOS (ver [DESIGN.md](DESIGN.md)): janela própria, categorias à
esquerda, conteúdo em cartões à direita. Sem busca (poucas opções). Categoria
extra vinda do Mac: **Notificações** (ligar/desligar, som, só quando a janela não
está focada).

| Seção | Fica | Corta (e por quê) |
| --- | --- | --- |
| **Hosts** | lista sincronizada com o Rex (§7.4) com status (Conectado/erro), adicionar por endereço ou pareamento, remover, renomear | SSH Key / hosts SSH (fora do escopo v1) |
| **Aparência** | Auto/Claro/Escuro; tema claro e tema escuro (galeria com prévia `Aa ~/ ▮` + paleta); sem vidro: janela sempre opaca (DESIGN.md § Vidro) | "Tint with Theme" e "Match Program Backgrounds" viram comportamento fixo (sempre ligados), sem toggle |
| **Terminal** | fonte, tamanho (−/+ com prévia ao vivo), estilo do cursor, piscar sim/não | "Improve Text Contrast" fixo ligado; "Force Theme Palette" e "Force Style" cortados |
| **Abas** | fechar a última aba: fecha a sessão / mantém a sessão vazia | — |
| **Energia** | não deixar o computador dormir: **Nunca** / **Enquanto um agente estiver trabalhando** / **Sempre com o app aberto**; opção separada para ignorar fechar a tampa | — |
| **Atalhos** | lista de todos os atalhos (agrupados, marca os personalizados, avisa conflito); clicar na tecla e apertar a nova, ou editar o `config.toml` (§7.5) | |
| **Sobre** | versão, commit, versão do Rex de cada host | What's New, Developer, Tailscale (página própria), App Icon |

Temas: poucos embutidos, criados por nós (não copiar nomes/paletas do Rex), e
**importar tema no formato do Ghostty** (arquivo de texto) para não inventar
editor de tema.

### 7.2 Impedir suspensão (pedido do dono, 2026-12-13)

- Via **portal do desktop** (`org.freedesktop.portal.Inhibit`, flags
  suspensão + ociosidade): é o jeito padrão no GNOME e mostra o motivo
  ("Exodus: agente trabalhando") nas configurações de energia.
- Fechar a tampa é outra trava (`handle-lid-switch` do logind via D-Bus); fica
  como opção separada, desligada por padrão.
- "Agente trabalhando" = alguma aba com `program_status` = `working` (OSC 7501,
  nativo do Claude Code). A trava é solta quando nenhuma aba está `working`.

### 7.3 Onde ficam as configurações (decidido 2026-12-13)

| O quê | Onde | Backup |
| --- | --- | --- |
| Configurações (fonte, tema, atalhos, energia; a ordem das sessões fica no Rex via `session.move`) | `~/.config/exodus/config.toml` | sim |
| Temas importados (formato Ghostty) | `~/.config/exodus/themes/` | sim |
| Histórico dos agentes | `~/.local/state/exodus/history.db` (SQLite) | opcional |
| Notas (globais, Markdown) | `~/.config/exodus/notes/*.md` | sim |
| Cache (detecção de pastas, ícones) | `~/.cache/exodus/` | não |

- **TOML**: padrão do Rust, aceita comentários, sem as pegadinhas do YAML.
- Só o que difere do padrão vai pro arquivo; padrões moram no código.
- Editou na mão → o app recarrega sozinho. O app só regrava quando algo muda
  na tela de configurações, preservando comentários (`toml_edit`).
- Backup = copiar `~/.config/exodus/` (versionável no genesis).

### 7.4 Hosts sincronizados com o Rex (decidido 2026-12-13)

- A lista de máquinas vem do **servidor "casa"** (o Rex local): `hosts.list`,
  `hosts.put`, `hosts.remove` e o evento `hosts_changed`. É a mesma lista que o
  iPhone/Mac usam — adicionar no iPhone aparece no Linux e vice-versa.
- Hosts declarados no `init.lua` do Rex (`source` preenchido) aparecem como
  somente leitura; `diagnostics` do servidor aparecem na tela de Hosts.
- Ao regravar um host, mandar de volta **todos** os campos recebidos, mesmo os
  desconhecidos (regra da API).
- A casa é o server em que o app conecta (socket local, ou `--endpoint`); o
  `config.toml` guarda só uma cópia da última lista conhecida, usada se a casa
  estiver fora do ar. (`[hosts] primary` saiu em 2026-12-13: duplicava o
  `--endpoint` e mexia em 14 pontos.)
- Ícone do host: campo `icon` da API (notebook/servidor), compatível com o que
  os outros clients gravam.
- **Host por SSH** (dono, 2026-12-15): endereço `usuario@maquina` ou
  `ssh://usuario@maquina[:porta]` na mesma lista. O Exodus acha o socket do
  Rex do outro lado e abre um túnel dele (`ssh -N -L`, com a chave do
  usuário, sem senha) para `$XDG_RUNTIME_DIR/exodus-ssh/`; o Rex vê uma
  conexão local. HTTPS do tailnet vem antes, se o host tiver os dois. O
  iPhone/Mac não falam SSH: para eles esse endereço não serve.

### 7.5 Atalhos redefiníveis (decidido 2026-12-13)

Seção `[keybindings]` no `config.toml`. Na tela Atalhos, clicar na tecla e
apertar a nova grava a linha (Esc cancela, Backspace desliga, "Padrão"
desfaz; dono, 2026-12-23: editar o arquivo à mão era sofrível).

```toml
[keybindings]
"ctrl+shift+t" = "tab.new"
"ctrl+shift+k" = "session.switch"
"alt+1" = "none"   # libera a tecla para o terminal
```

- Só o que difere do padrão; ação `none` desliga um atalho padrão.
- Ações com nome estável (`tab.new`, `tab.close`, `tab.reopen`, `tab.next`,
  `tab.prev`, `tab.goto.N`, `session.new`, `session.switch` (busca global),
  `agent.next_waiting` (Ctrl+Shift+J),
  `terminal.find`, `sidebar.toggle`,
  `panel.toggle`, `copy`, `paste`, `font.bigger/smaller/reset`, `settings`).
- Tela Atalhos mostra o mapa efetivo, marca personalizados e avisa conflitos
  (duas ações na mesma tecla) e teclas/ações inválidas.
- Recarrega ao salvar o arquivo. Tecla que não é atalho vai crua pro terminal.
- **Descobrir os atalhos** (decidido 2026-12-13): o `config.toml` guarda só o
  que mudou (escrever todos congelaria os padrões e o usuário não receberia
  mudanças de versões novas). Para ver tudo:
  - tela Atalhos com lista completa, busca, marca de personalizado e "copiar
    como TOML" por linha;
  - `~/.config/exodus/keybindings.reference.toml`, regravado pelo app a cada
    versão, com todos os padrões e todas as ações comentados e o aviso "não
    edite; copie a linha pro config.toml".
- O keymap do servidor Rex (`client.keymap`, ações dele como split) não é
  mexido pelo Exodus.

### 7.5.1 Importar atalhos do VS Code (decidido 2026-12-13, v1)

Configurações › Atalhos ganha **"Importar do VS Code"**:
- Lê `~/.config/Code/User/keybindings.json` (e as variantes `Code - OSS`,
  `VSCodium`, `Cursor`), em JSONC (comentários e vírgula sobrando).
- Só o **compatível**: tabela de comandos do VS Code → ações do Exodus
  (editor do M12: comentar, mover/duplicar linha, ir para linha, buscar/
  substituir, seleção múltipla, salvar…; globais: abrir arquivo rápido →
  busca global, alternar painel/lateral, próxima/anterior aba, nova aba de
  terminal…). O `when` vira o contexto (foco no editor vs. global); `when`
  sem equivalente, acordes (`ctrl+k ctrl+c`), comandos sem par e remoções
  (`-comando`) sem par são **pulados e listados** no relatório da importação.
- Prévia antes de gravar: o que entra, o que conflita com atalho existente
  (escolha manter/substituir) e o que foi pulado. Grava só em `[keybindings]`
  pelo caminho normal do config (preserva o resto do arquivo).
- Nenhum atalho global pode tomar tecla do terminal sem aviso (ex.: Ctrl+C,
  Ctrl+D, Ctrl+K puros no foco do terminal).

### 7.5.2 Editar atalhos no próprio Exodus (decidido 2026-12-13, v1)

- Botão **"Editar atalhos"** em Configurações › Atalhos abre o
  `config.toml` numa **aba do editor do Exodus** (M12), com o cursor na seção
  `[keybindings]` (criada vazia, com um comentário apontando para o
  `keybindings.reference.toml`, se não existir).
- Salvar (Ctrl+S) grava o arquivo e o `ConfigWatcher` aplica na hora: o mapa
  de atalhos muda sem reiniciar. Erros (tecla inválida, ação desconhecida,
  conflito) aparecem na tela Atalhos e como aviso na aba do editor.
- Mesmo padrão para um botão geral "Abrir config.toml" no rodapé das
  Configurações.

### 7.6 Compatibilidade (decidido 2026-12-13)

- Alvo mínimo: **Ubuntu 22.04** (GNOME 42, glibc 2.35), Wayland e X11.
- O binário da release é compilado no runner **ubuntu-22.04** para a glibc
  mais antiga suportada (binário feito no 24.04 não roda no 22.04).
- **Downloads da release** (decidido 2026-12-13): `.deb` (principal, via
  `cargo-deb`), `.tar.gz` com `install.sh` (outras distros, sem root) e
  `AppImage` (arquivo único; runtime estático, usa o `fusermount` do `fuse3`, que já vem no 22.04), cada um com
  `.sha256`. Flatpak fora: a sandbox isola o shell e o socket do Rex. Depois da
  1ª release: role `exodus` no genesis instala o `.deb` da última release.
- Recurso opcional (vidro, notificações, trava de suspensão) detectado por API
  oficial; ausente = comportamento simples, nunca erro.

### 7.7 Arquivos e editor (revisto 2026-12-13: editor entra na v1)

O dono decidiu: **editor de arquivos nativo, em abas, na v1** (substitui a
decisão anterior de só prévia + `$EDITOR`). Continua sem virar IDE: sem LSP,
autocomplete, extensões, minimapa.

**Na v1:**

| Recurso | Como |
| --- | --- |
| **Editor em abas** | Aba de editor na lateral, dentro da sessão, junto das de terminal; ícone da linguagem. Abas de editor são **locais** (o Rex só conhece terminais): ficam marcadas como locais, a lista é salva em `~/.local/state/exodus/` e restaurada ao abrir |
| **Realce de sintaxe** | tree-sitter com as linguagens principais compiladas (Rust, Python, JS/TS/JSX, Go, PHP, Java, C/C++, Bash, JSON, YAML, TOML, Markdown, HTML, CSS, SQL, Dockerfile); realce incremental, só das linhas visíveis |
| **Editor** | números de linha à esquerda, marcas do git na margem (adicionado/alterado/removido), salvar, desfazer/refazer, buscar/substituir no arquivo, ir para linha, seleção múltipla, comentar linha, mover/duplicar linha, recuo automático, quebra de linha opcional; arquivo grande abre sem travar (limite com aviso) |
| **Atalhos de navegação estilo VS Code** | valem quando o foco está no editor (sem conflito com o terminal): Ctrl+S, Ctrl+Z/Y, Ctrl+F/H, Ctrl+G, Ctrl+D, Ctrl+/, Alt+↑/↓, Shift+Alt+↑/↓, Ctrl+Home/End, Ctrl+←/→, Home/End, PgUp/PgDn. Os globais continuam em Ctrl+Shift, menos Ctrl+T e Ctrl+K (busca global, dono 2026-12-16), que tiram o atalho do terminal. Todos redefiníveis em `[keybindings]` |
| **Clique em caminho no terminal** | Ctrl+clique em `arq`, `arq:linha`, `arq:linha:col` (compilador, stack trace, agente) abre no editor do Exodus na linha, no cartão ao lado dos terminais da mesma aba (dono, 2026-12-18; host remoto ainda vai em aba); menu de contexto: abrir no editor do Exodus, abrir no `$EDITOR` (vim/nano/…) numa aba de terminal, abrir a pasta que contém (gerenciador de arquivos), copiar o caminho completo. **Links** `http(s)://` (dono, 2026-12-14, como no Orca): Ctrl+clique abre no navegador; clique direito: abrir no navegador ou copiar |
| **Diff no editor** | clicar num arquivo do painel Git abre o diff numa aba de editor (lado a lado ou unificado, com stage por trecho/linha do motor git); no editor, botão "ver mudanças" do arquivo aberto |
| **Remoto** | arquivo de host remoto lido/gravado via Rex (chamada direta se existir; senão bloco oculto, como o Git); gravação com checagem de mudança externa |

**Depois da v1** (aprovados antes, continuam fora desta release): árvore de
arquivos com status do git; arquivos na busca global; buscar texto nos
arquivos (ripgrep); arrastar arquivo para o terminal. "O que o agente mexeu":
fora (o painel Git já mostra).

**Carregar sob demanda (abrir rápido como terminal):**
- Na abertura só sobe o essencial do terminal: janela, lateral, conexão com o
  Rex e a aba focada. Meta continua **≤ 300 ms até o primeiro quadro**
  (medida no `make bench`).
- Git, editor, notas, gramáticas do tree-sitter, histórico SQLite e painel
  direito são criados **no primeiro uso**. Gramática só inicializa quando abre
  um arquivo daquela linguagem.
- Depois do primeiro quadro, com o app ocioso, aquecimento em segundo plano de
  baixa prioridade do que é provável (motor git da aba focada), cancelado se
  o usuário digitar.
- O bench mede abertura com e sem os módulos usados, para pegar regressão.

### 7.8 Ideias do Orca (decidido 2026-12-13)

Comparado com o Orca (o que já cobrimos: lateral com estado dos agentes,
notificações, commit no app, celular via Rex, remoto via Rex).

- **Entra (pós-v1): worktree em um clique.** No painel Git ou no menu da
  sessão, "Nova tarefa em worktree": `git worktree add` numa branch nova + aba
  aberta nessa pasta. Isola agentes sem stash nem troca de branch; usa o motor
  git do `exodus-core`.
- **Fora:** comentar no diff e mandar ao agente; responder permissão pela
  interface (exige hooks por agente); navegador embutido; GitHub/Linear.

### 7.9 Moses, o agente da máquina (dono, 2026-12-28)

Um agente só (nada da lista de bots do Orca), para ações globais da
máquina que não dependem de um projeto.

- **Pasta:** `~/.config/exodus/moses/`, cwd fixo do agente, então todo o
  histórico de conversa do agente fica num lugar só (o do próprio agente,
  por pasta; a retomada de sempre vale). Dentro: `SOUL.md` (quem ele é),
  `MEMORY.md` (memória, uma linha por fato), `AGENTS.md` (escrito pelo
  Exodus a cada abertura, com as regras e os comandos), `CLAUDE.md` e
  `GEMINI.md` (só `@AGENTS.md`), `routines/` e `runs/`.
- **Conversa = terminal do Rex**, não chat nativo: o agente de verdade, com
  ferramentas, permissões, estado na lateral e retomada. Sessão própria no
  host local (`Moses`), escondida da árvore da lateral.
- **Injeção ao abrir:** o `AGENTS.md` da pasta (os agentes leem sozinhos) e
  uma primeira mensagem pedindo para ler `SOUL.md` e `MEMORY.md` e dar
  boas-vindas. Só na conversa nova; voltar à aba não repete.
- **Agnóstico (dono, 2026-12-30):** Moses é só o padrão. `[moses] name`
  troca o nome (vazio = Moses) e `[moses] avatar` a foto (vazio = o rosto
  do Sinai). A foto escolhida é copiada para a pasta
  (`avatar-<tempo>.<ext>`). O nome vai no `AGENTS.md` a cada abertura, na
  primeira mensagem e no `SOUL.md` que nasce.
- **Em qualquer host (dono, 2026-12-30):** `[moses] host` (o `host:<uuid>`
  da lista; vazio = este computador) diz onde ele roda; troca a qualquer
  hora, nas Configurações ou no chip do perfil. Cada host tem a pasta, a
  memória e as rotinas dele (`~/.config/exodus/moses` lá). Trocar não fecha
  nada: a sessão `Moses` do host anterior continua viva lá (escondida da
  lateral em todo host; dá para ver pelo celular) e volta ao voltar para
  ele. Num host remoto, nada além do agente é digitado no terminal: a pasta
  sobe num tar pelo bloco fs do Rex (`SOUL.md` e `MEMORY.md` que existem
  ficam), as regras acham a CLI do Exodus em `~/.local/bin`, `/usr/local/bin`
  ou `/usr/bin` (sem ela, dizem que não há rotinas) e o `agent.toml` dá o
  comando às rotinas de lá. O perfil lê uma cópia da pasta (ao abrir e de
  minuto em minuto); os arquivos abrem no editor pelo host. Host fora do ar:
  o cartão diz isso, oferece "Usar este computador" e abre sozinho quando
  ele volta. Antes da lista de sessões do host chegar, o clique espera (não
  cria uma segunda sessão).
- **Configurações › Agente** junta tudo do agente: identidade (nome e foto,
  pelo seletor de arquivos do sistema), o que ele roda e a skill do Exodus
  (a antiga página Agentes). No padrão do Sinai (§ 5.15 de lá): o comando
  (`[moses] command`, ex.: `claude --model opus --effort high`), os
  agentes achados no computador (um clique configura), modelo e effort
  escritos no próprio comando, e "pular permissões"
  (`[moses] skip_permissions`; só aqui, o Sinai continua sem). Vazio = não
  configurado.
- **Rotinas:** quem agenda é o agente, pela CLI (`exodus moses routine
  add|list|show|edit|rm|run|runs`), como no Orca (`orca automations`). O
  `CronCreate` do Claude não serve: vive só na sessão e não grava nada.
  Cada rotina é um arquivo em `routines/<id>.toml` (cron de 5 campos ou uma
  vez numa data); o disparo é um timer do `systemd --user`
  (`exodus-moses-<id>.timer`), então roda com o Exodus fechado e depois
  de reiniciar. A execução roda o agente sem tela (`claude -p`, `codex
  exec`, `gemini -p`) na pasta e grava em `runs/<id>/`. O painel só mostra;
  mudar é pedir ao Moses.
- **Rosto** (dono, 2026-12-28): o mesmo do Sinai (`assets/moses.svg`), as
  tábuas da lei com um rosto, em branco sobre a cor de destaque do tema.

## 8. Release e depois da v1

**Release (só com o OK do dono, depois de validar na mão):**

1. Actions › `package` › Run workflow: ensaio no Ubuntu 22.04 (glibc 2.35,
   `.deb`, `.tar.gz`, AppImage); os pacotes saem como artefato.
2. Actions › `release` › Run workflow com a versão (`v1.0.0`). A entrada do
   `CHANGELOG.md` vira as notas.
3. Conferir os três downloads e os `.sha256` na release.
4. Role `exodus` no genesis instalando o `.deb` da última release.

**Validar na mão antes da release:** `make run` com as sessões reais
(lateral, splits, agentes), hosts pelo tailnet (derrubar e voltar), vidro
real no GNOME e modo claro, notificações e dock (agente esperando, "Abrir",
não perturbe), IME real (dead keys, ibus) no terminal e no editor, `.deb`
instalado abrindo pelo menu do GNOME.

**Depois da v1:** árvore de arquivos com status do git, arquivos na busca
global, buscar texto nos arquivos (§7.7); worktree em um clique (§7.8); git
e edição de arquivo em host remoto (dependem do Rex); pareamento por QR;
agente esperando em painel não focado destacar a aba; renomear aba/sessão e
menu `•••` na lateral; busca global com IME; licenças das crates Rust num
arquivo de terceiros dentro dos pacotes.

## 9. Perguntas em aberto

- [x] Splits: o Linux mostra **todos os painéis da aba lado a lado**, como o
      Rex (multiplexador; dono, 2026-12-14). Antes mostrava só o focado.
- [x] Atalhos: Linux não tem Command. Super é do GNOME (abre o overview, Super+H
      etc.) → **atalhos do app em Ctrl+Shift** (padrão de terminal Linux; Ctrl
      sozinho é do programa no terminal). Proposta v1:
      Ctrl+T nova aba · Ctrl+Shift+T reabre a fechada · Ctrl+Shift+W fecha o painel (o último
      fecha a aba) · Ctrl+Shift+D / Ctrl+Alt+Shift+D divide à direita/embaixo
      · Ctrl+Shift+Enter maximiza · Ctrl+Alt+setas foca · Ctrl+Alt+Shift+
      setas redimensiona (dono, 2026-12-14) · Ctrl+Shift+N nova sessão ·
      Ctrl+Shift+K troca rápida de sessão · Ctrl+PgUp/PgDn aba anterior/próxima ·
      Alt+1..9 ir para aba · Ctrl+Shift+C/V copiar/colar · Ctrl+Shift+B recolhe
      lateral · Ctrl+, configurações · Ctrl+Shift+=/−/0 zoom da fonte.
      Tudo que não for atalho do app vai cru para o terminal (`client.key`).
- [x] Botões da janela: seguir o GNOME (`button-layout` do sistema; hoje
      `:minimize,maximize,close` = à direita), desenhados no estilo do app.
- [x] Prints do Rex Client Mac → [DESIGN.md](DESIGN.md), imagens em `design/ref/`
- [x] Troca rápida de sessão (Ctrl+Shift+K) na v1; **sem paleta de comandos** por enquanto.
- [x] Busca (decidido 2026-12-13): **Ctrl+Shift+K = busca global** (abas e
      sessões de todos os hosts por nome/título/pasta/agente + notas por
      título/conteúdo; Enter abre) e **Ctrl+Shift+F = buscar no terminal
      atual** incluindo scrollback (módulo `search` do ghostty-vt), ambos na
      v1. Ctrl+K puro fica com o shell (apaga até o fim da linha); quem quiser
      remapeia em `[keybindings]`. Busca no texto de todos os terminais: depois.
- [x] Configurações do Rex iPhone/Mac recebidas → §7.1
- [x] Fonte da UI: **Inter** (o genesis já instala e usa no GNOME)
- [x] Fonte/tema do terminal: do client (tema enviado via `set_theme`).
- [x] Remoto (decidido 2026-12-13, M8): **tailnet na v1** (HTTPS do Rex via
      `--tailscale`, auth pela identidade Tailscale; implementado no proto).
      Pareamento só depois da v1 e só se a Superlogical documentar: o
      transporte é um túnel WireGuard próprio por relays deles, sem spec
      pública. Detalhes em `crates/exodus-proto/README.md`.
- [x] Cortes da tela de configurações (seção 7.1): aprovados

## 10. Nome — colisões conhecidas (verificado 2026-12-13)

- apt/binário `exodus`: livre no Ubuntu.
- crates.io `exodus`: ocupado (crate pequena) → crates internas com prefixo
  (`exodus-proto`, `exodus-app`), sem publicar.
- GitHub: `intoli/exodus` (CLI Linux de relocar binários) e a carteira de cripto
  **Exodus** (tem app desktop Linux). Só colide se instalados na mesma máquina.
