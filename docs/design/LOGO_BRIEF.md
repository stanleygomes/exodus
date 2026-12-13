# Brief — logo do Exodus

## O produto

**Exodus** é um app desktop Linux (GNOME/Wayland) que controla terminais: barra
lateral com máquinas → sessões → abas, um terminal por aba. Os terminais vivem
num servidor (Rex) e aparecem iguais no Linux, no Mac e no iPhone. Uso principal:
acompanhar agentes de IA (Claude Code, Codex etc.) trabalhando em vários
terminais. Valores: **rápido, bonito, minimalista**. Código aberto (MIT).

## O nome

Êxodo: a saída. Deixar o app antigo e a dependência do Mac; atravessar para o
outro lado. Imagem central da história: **o mar aberto em duas paredes com um
caminho seco no meio**. O dono nomeia os projetos com referências bíblicas
(Genesis, Solomon, Noah, Arkflix) — o ícone deve ter a mesma elegância, sem ser
religioso ou literal (nada de figuras, cajado, tábuas, cruz).

## Direções de conceito (explorar 3, escolher 1)

1. **Mar aberto = prompt.** Duas massas de água (ondas estilizadas, geométricas)
   abrindo um caminho; o caminho é um cursor de terminal (bloco vertical `▮`) ou
   um chevron `›`. Lê como "passagem" e como "terminal" ao mesmo tempo.
2. **Caminho em perspectiva.** Um caminho reto saindo do primeiro plano até o
   horizonte entre duas paredes, desenhado com 2–3 formas; o caminho termina num
   `_` (cursor).
3. **Chevron que atravessa.** Um `>` de terminal cortando uma faixa horizontal
   (o mar) em duas, abrindo espaço.

## Estilo (iOS / Apple HIG)

- Ícone de app no formato **squircle** do iOS (superelipse, não um quadrado com
  borda arredondada simples), 1024×1024, conteúdo centrado com respiro.
- Minimalista: no máximo **2–3 formas** e **2 cores + gradiente sutil**. Sem
  texto, sem letras, sem contorno grosso, sem sombra pesada.
- Gradiente suave estilo iOS moderno (luz vindo de cima), um leve brilho interno
  aceitável; nada de efeito 3D exagerado ou glassmorphism carregado.
- Paleta sugerida, coerente com o app: fundo escuro `#16171b` → `#1f2230`,
  destaque azul `#3b82f6` → ciano/teal para a água. Alternativa: fundo claro
  `#f5f5f7` com as mesmas cores de destaque.
- Precisa **ler a 16 px** (lateral do GNOME, alt-tab): testar a silhueta
  pequena antes de detalhar.

## Evitar (importante)

- Qualquer coisa parecida com o **Rex** (o app de terminais da Superlogical): o
  mascote dinossauro/cabeça colorida, gradiente rosa→laranja→amarelo.
- Qualquer coisa parecida com a **carteira de cripto Exodus**: um "X" estilizado
  com gradiente roxo/azul/teal. Não usar formato de X nem cruzamento central.
- Clichês de terminal sozinhos (`>_` puro numa caixa preta) — tem que ter a
  ideia da travessia.
- Logos de terceiros (Claude, Ghostty, GNOME, Apple).

## Entregáveis

Salvar em `docs/design/logo/`:

- `exodus.svg` — mestre vetorial, squircle incluído.
- `exodus-mark.svg` — só o símbolo, sem fundo (para README e tela "Sobre").
- `exodus-symbolic.svg` — versão monocromática 16×16 para o GNOME (padrão de
  ícones simbólicos: uma cor, `#bebebe`, formas cheias).
- PNG exportados: 16, 24, 32, 48, 64, 128, 256, 512, 1024.
- `concepts.png` — as 3 direções lado a lado (grande e a 16 px) para o dono
  escolher.
- Variantes clara e escura se o conceito mudar com o fundo.

## Critério de pronto

- Reconhecível a 16 px e bonito a 512 px.
- Não lembra o Rex nem a carteira Exodus.
- SVG limpo (sem imagens embutidas, sem texto convertido), abre no Inkscape.
