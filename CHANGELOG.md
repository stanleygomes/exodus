# Changelog

## v1.0.0 — não lançada

Primeira versão: client nativo para Linux das sessões do Rex Server.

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
- Várias máquinas: lista sincronizada com o Rex, remoto pelo tailnet,
  estado e reconexão por host.
- Configurações: aparência (claro/escuro, temas do Ghostty, vidro), fonte,
  cursor, abas, energia (impedir suspensão), notificações, hosts e
  atalhos redefiníveis no `config.toml`, com importação do VS Code.
- Painel direito com Notas (Markdown, prévia, autosave) e Git (stage por
  linha, commit, sync, branches, stash, histórico com grafo, conflitos).
- Editor em abas: tree-sitter em 18 linguagens, marcas do git, várias
  seleções, buscar/substituir, Ctrl+clique em caminho no terminal, ver
  mudanças com stage.
- Pacotes `.deb`, `.tar.gz` e AppImage (Ubuntu 22.04+, Wayland e X11).

### Ainda não

- Git e edição de arquivo em host remoto; pareamento por QR.
