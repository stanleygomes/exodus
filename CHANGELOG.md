# Changelog

## v1.0.0-beta.4 — não lançada

### Novidades

- Aba Arquivos no painel direito: a árvore da pasta do último terminal
  focado, com busca sempre no topo. O arquivo abre no cartão ao lado dos
  terminais, o mesmo do diff, com o editor de sempre.
- O cartão do diff e do arquivo muda de lado arrastando pelo cabeçalho
  (esquerda, direita, cima ou baixo dos terminais), lembrado no
  `config.toml`.
- Sessão nova nasce com nome aleatório (`brave-tiger`).
- Renomear sessão com duplo clique no nome na lateral.

## v1.0.0-beta.3 — 2026-12-16

### Novidades

- Aba e painel novos abrem na pasta do terminal focado (no mesmo host).
- Git: carregando no botão enquanto envia, puxa ou commita.

### Correções

- Git: botões de stage e descartar no hover de cada arquivo (só o stage
  de todos aparecia).
- Sair do maximizado não deixa mais uma faixa com sombra em volta da
  janela.
- O clique na busca e no menu de ordenação não chega mais ao terminal de
  trás.

## v1.0.0-beta.2 — 2026-12-16

### Correções

- Ícone do app na dock e na gaveta de apps: o instalador refaz o cache
  de ícones de `~/.local`, que, quando existia, escondia o ícone.

## v1.0.0-beta.1 — 2026-12-16

Beta: a alpha validada, agora com movimento.

### Novidades

- Animações com uma base única de movimento: lateral, menus e diálogos
  com mola e fade; dividir, redimensionar e fechar painéis; folha das
  Configurações, troca de página e chaves.

## v1.0.0-alpha.1 — 2026-12-15

Primeira versão, em alpha: client nativo para Linux das sessões do Rex
Server. Tudo da v1 está aqui; falta a validação no uso de todo dia.

### Novidades

- Terminal na GPU (libghostty-vt + GPUI): snapshot do Rex, entrada por
  tecla estruturada, colagem grande em pedaços, seleção e cópia, mouse
  para o programa, IME, cursor piscante, reconexão sem perder byte.
- Buscar no terminal (Ctrl+Shift+F), com histórico e destaque.
- Lateral máquina → sessões → abas: nova, fechar com desfazer, reabrir,
  arrastar, ordenação Manual/Nome/Atividade, ícones por agente, linguagem
  ou pasta, abas com splits (ícone empilhado e menu dos painéis).
- Busca global (Ctrl+Shift+K) em abas, sessões e notas.
- Agentes: estado na aba (trabalhando, esperando, pronto, erro), tempo,
  histórico em SQLite, notificações nativas, contador na dock e
  Ctrl+Shift+J para o próximo que espera.
- Várias máquinas: lista sincronizada com o Rex, remoto pelo tailnet ou
  por SSH (`usuario@maquina`, com a chave do usuário), estado e reconexão
  por host.
- Configurações: aparência (claro/escuro, temas do Ghostty, vidro), fonte,
  cursor, abas, energia (impedir suspensão), notificações, hosts e
  atalhos redefiníveis no `config.toml`, com importação do VS Code.
- Painel direito com Notas (Markdown, prévia, autosave) e Git (stage por
  linha, commit, sync, branches, stash, histórico com grafo, conflitos).
- Editor em abas: tree-sitter em 18 linguagens, marcas do git, várias
  seleções, buscar/substituir, Ctrl+clique em caminho no terminal, ver
  mudanças com stage.
- Arrastar arquivo para o terminal cola o caminho, já escapado.
- Temas embutidos Exodus (claro e escuro), Slate e Noemi (claro e
  escuro); contraste mínimo do texto: o que vem em RGB fixo (agentes
  pensados para fundo escuro) continua legível no tema claro.
- Pacotes `.deb`, `.tar.gz` e AppImage (Ubuntu 22.04+, Wayland e X11).

### Ainda não

- Git e edição de arquivo em host remoto; pareamento por QR.
