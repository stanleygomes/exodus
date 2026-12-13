# Execução noturna — marcos e critérios

Regras gerais em [QUALITY.md](QUALITY.md). Resumo:

- `make check` verde antes de todo commit; push no `master` a cada marco (CI roda).
- Testes de integração só contra um rex server **isolado** (socket e estado
  próprios). O Rex do dono não é tocado, nem para listar sessões.
- Cada marco tem um tempo máximo. Estourou ou travou: registra no relatório,
  deixa o código num estado que compila e segue para o próximo marco que não
  depende dele.
- Fim de cada marco: revisão por agente independente → corrige → commit.

## Ordem

```
M0 → (M1 ∥ M2) → M3 → M4 → M4b → M5 → (M6 ∥ M7) → M8 → M9 → (M10 ∥ M11)
```

M1 e M2 rodaram em paralelo (worktrees separadas). Daqui pra frente tudo é
sequencial, um agente por vez.

## Marcos

| # | Marco | Pronto quando (verificável) | Tempo máx. |
| --- | --- | --- | --- |
| M0 | **Esqueleto**: workspace com 3 crates, `rust-toolchain.toml`, lints, `Makefile`, CI no GitHub Actions, `AGENTS.md` | `make check` verde local e no CI | 45 min |
| M1 | **Motor (spike de risco)**: `exodus-term` compila a libghostty-vt (Zig, Ghostty em commit fixo) e expõe API segura | teste restaura um snapshot real (`GHOSTSNP`, gravado de um server isolado) e o texto da tela bate com `rex capture`. **Falhou → plano B** (`alacritty_terminal`), anotado no relatório | 2 h |
| M2 | **Protocolo**: `exodus-proto` com control (hello, request/response, eventos com `seq`) e data stream (ticket, snapshot, bytes, mensagens de tamanho), reconexão | testes contra server isolado: criar sessão, digitar `echo oi`, ler `oi`; dois clients veem os mesmos bytes; queda e retomada sem perder byte | 2 h |
| M3 | **Terminal na tela**: janela GPUI desenhando a grade, input por `client.key`, paste, resize + `own_block` no foco, seleção e cópia | `make run-isolated` abre um terminal funcional num server isolado; teste mede o frame | 2 h |
| M4 | **Benchmarks** (§6 do PLAN): vazão, frame p99, tecla→frame, CPU parado, RAM com 20 abas, abertura | `make bench` gera tabela com números vs metas; meta estourada vira item do relatório (não bloqueia o resto) | 1 h |
| M4b | **Buscar no terminal** (Ctrl+Shift+F): barra de busca no terminal atual com scrollback, próximo/anterior, destaque, contagem (módulo `search` do ghostty-vt) | teste com texto conhecido no scrollback: acha todas as ocorrências e rola até elas | 1 h |
| M5 | **Casca**: lateral host → sessões → abas, nova/fechar/reabrir aba, arrastar para reordenar, ordenação Manual/Nome/Atividade separada para sessões e abas, Ctrl+Shift+K (busca global: abas/sessões; notas entram no M10), ícones por agente → linguagem rodando → tecnologia da pasta (regras do Starship) → `>_` + caminho (DESIGN.md) + lateral translúcida e vidro desenhado nos flutuantes (DESIGN.md § Vidro) | testes de estado da lateral contra server isolado (criar/fechar/mover aparece na hora; mudança feita por outro client também); tabela de detecção testada com pastas de exemplo; ordenações testadas (natural, estável, arrastar em Nome/Atividade vira Manual) | 2 h |
| M6 | **Agentes e notificações**: estado por `program_status_changed/removed` (working/blocked/done/error), tempo decorrido, histórico em SQLite, "precisa de atenção" na sessão/host; notificação nativa para `bell`, `desktop_notification` e blocked/done/error; clique foca a aba; **destaque de `blocked`** (DESIGN.md § Agente esperando resposta: motivo + msg na aba, contador no topo, Ctrl+Shift+J, contador na dock, notificação residente com "Abrir", tempo esperando) | testes: OSC 7501 e OSC 9 escritos num terminal do server isolado geram o estado, a linha no histórico e a chamada D-Bus (mock) | 1 h 30 |
| M7 | **Configurações** (§7.1) + **impedir suspensão** (§7.2) + **atalhos redefiníveis** (§7.5) + **Vidro** Automático/Ligado/Desligado (detecção por protocolo Wayland e D-Bus do GNOME Shell): janela própria, salva em `~/.config/exodus/config.toml` (§7.3: TOML, só o que difere do padrão, recarrega ao editar na mão) | teste de ida e volta do arquivo; mudar fonte/tema reflete no terminal aberto; trava de suspensão pedida/solta conforme a opção (D-Bus mockado); `[keybindings]` sobrescreve padrão, `none` desliga, conflito detectado; detecção do vidro com D-Bus mockado (extensão ativa/inativa/ausente → translúcido/sólido); `keybindings.reference.toml` gerado e igual ao mapa padrão | 1 h 30 |
| M8 | **Várias máquinas**: lista de hosts sincronizada com o Rex casa (`hosts.list/put/remove` + `hosts_changed`, §7.4), local por socket + remoto por HTTPS; status e reconexão | teste com dois servers isolados: host adicionado por outro client aparece sozinho; um server derrubado e religado reconecta; campos desconhecidos preservados no `hosts.put` | 1 h 30 |
| M9 | **Downloads `.deb` + `.tar.gz` + `AppImage`** na release (PLAN §7.6); **Acabamento**: `.desktop`, ícone (se o logo estiver pronto), `make install` em `~/.local` | `make install` + app aparece no GNOME | 30 min |
| M10 | **Notas**: painel direito recolhível + notas globais em `~/.config/exodus/notes/` (lista, criar/renomear/apagar, busca, entram na busca global Ctrl+Shift+K, editor com prévia, autosave, recarga externa) | testes de arquivo (criar/renomear/apagar/autosave) em pasta temporária; abrir/fechar painel sem afetar o frame do terminal | 2 h |
| M11 | **Git** (DESIGN.md § Git): mudanças, diff com stage por trecho/linha, commit/amend, sync, branches, stash, histórico com grafo, conflitos | testes contra repositórios git temporários (incl. conflito e stage parcial); remoto via Rex validado ou registrado como pendência | 5 h+ |
| M12 | **Editor em abas** (PLAN §7.7): abas de editor locais na lateral, tree-sitter das linguagens principais, números de linha, marcas do git, atalhos estilo VS Code no foco do editor, buscar/substituir, ir para linha, seleção múltipla; Ctrl+clique em caminho no terminal (editor / `$EDITOR` / pasta); diff do git numa aba de editor; arquivos remotos via Rex; **carregamento sob demanda** | testes de edição (desfazer, seleção múltipla, salvar com mudança externa), realce correto por linguagem (amostras), parser de caminho `arq:linha:col` com saídas reais (rustc, pytest, node, Claude), diff aberto bate com o motor git; `make bench`: abertura ≤ 300 ms sem os módulos e sem regressão | 6 h+ |
| M13 | **Importar atalhos do VS Code** (PLAN §7.5.1) em Configurações › Atalhos, incluindo os do editor do M12; botão **"Editar atalhos"** abre o `config.toml` numa aba do editor do Exodus na seção `[keybindings]` e salvar aplica na hora (PLAN §7.5.2) | testes com `keybindings.json` reais (JSONC, `when`, acordes, remoções): mapeados certos, pulados listados, conflito detectado, `config.toml` preservado; salvar pelo editor recarrega o keymap | 1 h 30 |

Provável que M11 (Git completo) passe da noite: segue no dia seguinte.
Fora da v1: painel de arquivos, pareamento por QR,
temas extras além de 1 claro + 1 escuro.

## Quem executa (revisto 2026-12-13: a cota de IA sobra)

- **Opus em tudo** a partir de agora: execução dos marcos, revisões e
  coordenação. Os agentes Sonnet já lançados (M4 e lógica da `exodus-core`)
  terminam; tudo que for lançado depois é Opus.
- Paralelo liberado (o dono não está usando a máquina): lógica sem UI em
  `exodus-core` roda junto; tela em sequência até a lateral (M5) existir, depois
  até 2 agentes em áreas separadas do app. Cada agente no seu worktree,
  `nice -n 15` e `CARGO_BUILD_JOBS` de 2 a 3.

## Riscos conhecidos

- **M1 é o ponto crítico.** Se a libghostty-vt não ler o snapshot do Rex, o plano
  B funciona, mas pode perder ou duplicar um pedaço de saída na hora de conectar.
- **API do GPUI instável**: versão travada; problema de compatibilidade vira
  item do relatório, não upgrade no meio da noite.
- **Visual**: o app abre janelas na sessão gráfica do dono durante a noite
  (servers isolados, nada de sessões reais). A validação visual final é do dono,
  de manhã.

## Relatório da manhã (`docs/REPORT.md`)

1. Resumo em 5 linhas: o que dá pra usar agora.
2. Como rodar (`make run` no Rex real, `make run-isolated` num descartável).
3. Tabela de marcos: ✅ / ⚠️ parcial / ❌, com o motivo.
4. Desempenho: tabela de números vs metas.
5. `make check` e CI: resultado.
6. Decisões tomadas sozinho durante a noite (com o porquê) — para o dono
   aprovar ou reverter.
7. Próximos passos sugeridos.
