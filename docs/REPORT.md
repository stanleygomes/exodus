# Relatório da v1 (2026-12-13)

## 1. Resumo

- Client nativo do Rex para Linux: máquinas → sessões → abas na lateral, um
  terminal por aba (libghostty-vt desenhado na GPU pelo GPUI), as mesmas
  sessões do Mac e do iPhone.
- Agentes com estado na aba, notificação nativa, contador na dock e
  Ctrl+Shift+J; várias máquinas pelo tailnet.
- Configurações, atalhos redefiníveis (importa do VS Code), painel de Notas
  e de Git, editor de arquivos em abas.
- `.deb`, `.tar.gz` e AppImage gerando. Falta a sua validação na mão
  (seção 7) e o OK para a release (seção 9).

## 2. Como rodar

| O quê | Comando |
| --- | --- |
| No seu Rex | `make run` |
| Num Rex isolado e descartável | `make run-isolated` (`EXODUS_SHELL=/bin/zsh` troca o shell; config, estado e cache também descartáveis) |
| Instalar do código | `make install` (em `~/.local`; `make uninstall` desfaz) |
| Instalar o `.deb` | baixar do artefato do workflow `package` (ou da release) e `sudo apt install ./exodus-v1.0.0-linux-amd64.deb` |

Os pacotes foram gerados aqui (`SKIP_BUILD=1 GLIBC_MAX=2.43 make package
TAG=v1.0.0`) e instalados num prefixo temporário com `.desktop` válido e o
ícone no lugar. Esta máquina é 26.04 (glibc 2.43); a checagem de glibc ≤ 2.35
passou no runner 22.04 (seção 5).
O build local usou o linker mold (`~/.cargo/config.toml`); CI e release
usam o padrão.

## 3. Marcos

| # | Marco | Status | Observação |
| --- | --- | --- | --- |
| M0 | Esqueleto, lints, CI | ✅ | |
| M1 | Motor libghostty-vt | ✅ | snapshot do Rex bate com `rex capture`; plano B não foi preciso |
| M2 | Protocolo | ✅ | control, data, reconexão sem perder byte |
| M3 | Terminal na tela | ✅ | o "teste mede o frame" ficou com o M4 |
| M4 | Benchmarks | ✅ | metas revistas (seção 4) |
| M4b | Buscar no terminal | ✅ | |
| M5 | Casca: lateral, abas, ícones, vidro | ✅ | |
| M6 | Agentes e notificações | ✅ | agente esperando num split não focado não destaca a aba |
| M7 | Configurações, energia, atalhos, vidro | ✅ | |
| M8 | Várias máquinas | ⚠️ | testado com dois servers isolados e TLS de teste; tailnet real fica com você |
| M9 | Pacotes, `.desktop`, ícone | ⚠️ | gera e instala (glibc 2.35 conferida no 22.04); ícone ainda é o provisório |
| M10 | Notas | ✅ | |
| M11 | Git | ⚠️ | host remoto não (falta o bloco oculto do Rex) |
| M12 | Editor em abas | ⚠️ | arquivo remoto não (o Rex não tem método de ler/gravar arquivo) |
| M13 | Importar do VS Code, "Editar atalhos" | ✅ | |
| QA | Visual (`EXODUS_TOUR=shots`) | ✅ | ajustes feitos pelos prints; vidro real e GNOME ficam com você |

## 4. Desempenho (release, `make bench`)

| Métrica | Meta | Medido | |
| --- | --- | --- | --- |
| Abertura até o primeiro quadro | ≤ 300 ms | mediana 221 ms | ✅ |
| Idem, com aba de editor salva | ≤ 300 ms | mediana 226 ms | ✅ |
| Quadro normal (p99) | ≤ 4 ms | 0,34 ms | ✅ |
| Quadro com `seq` (p99) | ≤ 4 ms | 1,20 ms | ✅ |
| Tecla → eco aplicado (p99) | ≤ 3 ms | 1,85 ms | ✅ |
| Tecla → pintado (p99) | ≤ 20 ms (era 8) | 18,4 ms | ✅ |
| Pior caso de cores: moldar / quadro (p99) | ≤ 4 / ≤ 25 ms (era 4) | 3,44 / 18,7 ms | ✅ |
| RAM com 20 abas (8 vivas) | ≤ 300 MB (era 200) | 271 MB | ✅ |
| CPU parado (10 s) | ~0 | 0 ticks, 0 quadros | ✅ |
| Binário sem símbolos | — | 64,6 MB | |
| `.deb` / `.tar.gz` / AppImage | — | 13,9 / 20,0 / 19,0 MB | |

Por que as metas mudaram (detalhe no PLAN §6): a 60 Hz o quadro espera o
vblank (até 16,7 ms), então 8 ms era impossível; no pior caso de cores o
custo é do GPUI (uma primitiva por trecho, ~23 mil); a base do app (janela,
GPU, fontes) já ocupa ~180 MB.

## 5. `make check` e CI

- `make check` local: verde (fmt, clippy `-D warnings`, testes, deny,
  machete, typos). `cargo deny`: licenças, avisos e fontes ok; ícones SVG
  com `LICENSE.md` (Simple Icons CC0/CC-BY/MIT, Devicon MIT).
- `cargo test --workspace` 4 vezes seguidas: 1 falha intermitente
  (`exodus-term` `dez_mil_linhas_sem_travar`, um passo de 93 ms com a
  máquina ocupada), corrigida; as outras rodadas, verdes. O teste de
  colagem que falhava no CI já tinha sido corrigido antes.
- CI do `master`: verde.
- Workflow `package` no Ubuntu 22.04: verde, binário exige no máximo
  `GLIBC_2.35`, `.deb`/`.tar.gz`/AppImage gerados e instalados num
  prefixo temporário.

## 6. Decisões tomadas sozinho

**Desempenho e recursos**
- Até 8 terminais vivos; a aba escondida que passa de 150 ms/s de UI é
  solta e volta com snapshot. A checagem agora para com as abas quietas
  (antes acordava a UI 1×/s para sempre).
- Metas do PLAN §6 revistas (acima).

**Comportamento**
- Notificação de agente esperando com urgência normal: respeita o não
  perturbe (antes furava). "Só sem foco" ligado por padrão; esperando e
  erro avisam sempre.
- `tab.reopen` sem tecla padrão (botão ↺ no rodapé).
- Tema só local: não mandamos `set_theme`, para não mudar a tela dos outros
  clients.
- Remoto só pelo tailnet; pareamento por QR depois e só se a Superlogical
  documentar. Git e edição de arquivo em host remoto mostram "em breve".
- `[hosts] primary` saiu: o Rex principal é o do `--endpoint`.

**Visual**
- Ícones: Simple Icons (CC0 e afins) e, onde ele é share-alike ou não tem
  a marca, Devicon (MIT); licenças vão nos três pacotes.
- Modo claro na casca inteira, não só no terminal.
- Ícone do app ainda é o provisório: o logo de `docs/design/logo/` não é
  commitado (regra do repo). Troque antes da release se quiser.

**Fechamento**
- Mensagens de erro do core (config, atalhos, notas) e de conexão passadas
  para português.
- `make bench` e `make run-isolated` não leem mais o seu `config.toml`: a
  lista de hosts dele fazia o app conectar nos remotos e gravar por cima a
  lista do server isolado. Uma rodada do bench chegou a criar
  `~/.config/exodus/` (você não tinha); foi apagada.
- Workflow `package` (manual) faz o ensaio dos pacotes no 22.04 sem tag.
- `CHANGELOG.md` com a v1.0.0 escrita à mão; o `release.sh` usa essa
  entrada como notas e só põe a data.

## 7. Para você validar na mão

- `make run` com as suas sessões: lateral, abas, splits feitos no Mac
  (ícone empilhado, menu dos painéis), agentes de verdade.
- Tailnet e hosts: Configurações › Hosts com o `vps`; derrubar e voltar.
- Vidro real no GNOME (Liquid Glass ou Blur my Shell) e modo claro.
- Notificações e dock: agente esperando, "Abrir" foca a aba, contador na
  dock, não perturbe respeitado.
- IME real (dead keys, ibus) no terminal e no editor; layout não-US.
- Instalar o `.deb` e abrir pelo menu do GNOME (nome e ícone).

## 8. Depois da v1

- PLAN §7.7: árvore de arquivos com status do git, arquivos na busca
  global, buscar texto nos arquivos, arrastar arquivo para o terminal.
- PLAN §7.8: worktree em um clique.
- Git e edição de arquivo em host remoto; pareamento por QR.
- Agente esperando em painel não focado destacar a aba.
- Lateral: renomear aba/sessão, menu `•••`; busca com IME.
- Licenças das crates Rust num arquivo de terceiros dentro dos pacotes.
- Ícone final do app.

## 9. Release (só com o seu OK)

1. Actions › `package` › Run workflow: ensaio no Ubuntu 22.04 (glibc 2.35,
   `.deb`, AppImage); os pacotes saem como artefato.
2. Actions › `release` › Run workflow com versão `v1.0.0` (vazio também
   dá v1.0.0: há um commit com `!`). O changelog preparado vira as notas.
3. Conferir os três downloads e os `.sha256` na release.
4. Depois: role `exodus` no genesis instalando o `.deb`.
