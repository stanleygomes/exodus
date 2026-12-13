# Design — referência e decisões

Referência: prints do Rex Client macOS (`design/ref/mac/`) e iOS (`design/ref/ios/`).
Seguir o **espírito** (layout, ritmo, sobriedade), desenhado por nós: nada de copiar
ícones, mascote, nomes de tema ou assets do Rex.

## Janela principal (ref: `mac/IMG_8016`, `IMG_8017`, `IMG_8018`)

- **Fundo único escuro**; barra lateral sem separador duro, mesma família de cor.
- **Área do terminal = cartão inset**: margem ~8 px da borda da janela, cantos
  arredondados (~10 px), borda de 1 px sutil. É o que dá a cara "Apple".
- **Cabeçalho do cartão**: ícone do processo + título do terminal; à direita só
  "fechar" (sem botões de split — fora do escopo).
- **Barra de título própria** (client-side decorations): botões de janela na
  posição do `button-layout` do GNOME (hoje à direita), desenhados no estilo do
  app; ícones: recolher lateral, `+` nova aba. Sem tecla Command: atalhos em
  Ctrl+Shift (PLAN.md §9).
- Terminal com respiro interno generoso (~12 px), fonte mono, sem barra de rolagem
  visível até rolar.
- **Sem transparência/blur na v1**: GNOME Wayland não faz blur atrás da janela;
  translucidez sem blur fica feia e custa GPU. Fundo sólido.

## Barra lateral (ref: `mac/IMG_8016`, `IMG_8018`)

- Agrupada por **host** (ícone de notebook/servidor + nome: "desktop",
  "vps").
- Embaixo, **sessões** como rótulo pequeno, cor apagada, minúsculo.
- Embaixo de cada sessão, **abas** como linhas: ícone do processo + título.
- Selecionada = pílula arredondada com fundo levemente mais claro; `•••` aparece
  no hover (menu: renomear, fechar).
- **Ponto azul no ícone** = aba com atividade/notificação não vista (bell). Some ao
  focar. É a ponte com as notificações nativas.
- Arrastar para reordenar abas (dentro da sessão) e sessões (dentro do host).
- Rodapé discreto: configurações e adicionar host.

## Ícone da aba (ref: `mac/IMG_8018`, `IMG_8016`, `IMG_8014`)

Pedido do dono: **agente rodando = ícone do agente na barra lateral; terminal
normal = ícone de terminal.**

- **Agentes (v1):** Claude Code, Antigravity (agy), Codex, Grok, Gemini CLI,
  OpenCode. Ícone = logo da ferramenta (uso pessoal, para identificar), em
  quadradinho arredondado como no Mac.
- **Resto:** ícone genérico de terminal (`>_`). Sem zoológico de ícones para
  nvim/node/python na v1 (minimalismo); dá pra crescer o mapa depois.
- **Detecção:** `com.superlogical.terminal.process` → processo `foreground`.
  Rótulo = primeiro de `script`, `argv0`, `name` (regra da própria API); agentes
  em node são achados pelo `script` (ex.: `.../claude-code/cli.js`). Casamento
  por tabela de padrões, fácil de estender.
- **Quando checar (sem polling caro):** ao abrir a aba, no evento
  `title_changed` (agentes trocam o título ao iniciar/trabalhar), no bell e ao
  focar. Fallback: 1 checagem a cada 2 s só nas abas visíveis na lateral, e só se
  o título não mudou (medir custo).
- **Título da aba:** título do terminal (`com.superlogical.terminal.title`); se
  vazio, `processo cwd` (ex.: `zsh ~`), como no Mac.

## Configurações (ref: `mac/IMG_8019`, `ios/*`)

Layout macOS: **janela própria com lista de categorias à esquerda e conteúdo à
direita**, conteúdo em cartões agrupados (estilo iOS). Categorias v1: Hosts,
Aparência, Terminal, Notificações, Atalhos, Sobre. Detalhe em PLAN.md §7.1.

## Fora da v1 (visto nos prints, cortado)

- Onboarding / tela de boas-vindas.
- Layout alternativo com abas no topo (`mac/IMG_8014`, `IMG_8013`): só barra
  lateral.
- Splits e painéis múltiplos.
- Popover de abas agrupadas (`mac/IMG_8015`).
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
| fonte UI | Inter 13 px | — |
