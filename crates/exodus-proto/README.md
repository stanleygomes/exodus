# exodus-proto

Protocolo do Rex (control + data stream) para o Exodus. Sem UI, sem GPU, sem
runtime async. Referência do protocolo: `docs/phase0/SPEC.md`.

## API

- `Endpoint::Unix(path)` / `Endpoint::default_local()`; `Endpoint::Https(url)`
  (`https://host[:porta]`, ex. `https://rex.example.ts.net`) com TLS (rustls)
  e as raízes da Mozilla (`webpki-roots`; o certificado do Tailscale é Let's
  Encrypt); `Endpoint::HttpsWithCa { url, ca_der }` confia só numa CA (privada
  ou de teste). Mesmo cliente WebSocket, mesmos `/api/control` e `/api/data`,
  mesma reconexão. Erros tipados: `InvalidUrl`, `Dns`, `Refused`,
  `TimedOut`, `Tls`, `Unauthorized { status: 401|403, message }` (fora do
  tailnet/ACL) e `Incompatible` (close 1008 `no common API revision`).
- `Control::connect` / `connect_async` / `connect_with_token`: hello com
  `api_revision` 31, welcome, `reconnect_token`, `resumed`.
- `Control::request(method, payload)` genérico + helpers tipados (`bootstrap`,
  `attach`, `attach_all`, `view`, `create_session`, `new_window`,
  `close_window`, `move_window`, `focus_window`, `own_block`, `key`, `paste`,
  `block_event`, `data_connect`, `write`, `resize`, `set_theme`, `process`,
  `pwd`, `title`, `program_status`, `list_dir`, `block_method`).
  Erro do server vira `Error::Server(ServerError)` com `kind()` tipado.
- `Control::events()`: `ControlEvent::{Event, Gap, Overflow, Closed}` (canal
  limitado a 4096; nunca bloqueia a leitura). Soltar o último clone de
  `Control` fecha a conexão. `Event` e
  `SessionEvent` tipados; `BlockEvent` cobre bell, desktop_notification,
  program_status_changed/removed, process/pwd/title_changed, progress_report,
  size_changed, child_exited. Desconhecido vira `Unknown { name, raw }`.
- `DataStream::open(endpoint, ticket)`: `events()` entrega `DataEvent::{
  Snapshot, Output, Size, Theme, Exit, Resync }`. As mensagens `ESC _ rex1;<nonce>;`
  são tiradas do `Output` e viram eventos tipados. Queda de conexão = retoma sozinho do
  byte exato (sem snapshot novo). `interrupt()` simula a queda.

## O que o app precisa tratar (re-sincronizar)

- `ControlEvent::Gap` e `ControlEvent::Overflow { dropped }`: eventos se
  perderam (salto de `seq` / consumidor lento). Reler o estado
  (`session.view`) antes de confiar nele.
- `DataEvent::Resync { message_type }`: mensagem conhecida do Rex
  (`resize`, `theme`, `child_exited`) veio malformada e foi descartada;
  tamanho/tema podem estar errados. Reler o tamanho/tema do bloco ou
  reabrir o stream.
- `StreamEnd::Failed` com `resume failed: ... Unavailable`: o rex 1.0.1
  recusa (e encerra o stream) um RESUME que chega **antes** de ele perceber
  a queda da conexão antiga. No socket local ele percebe na hora; no remoto,
  uma queda silenciosa (troca de Wi-Fi) pode cair nisso. Pegar ticket novo
  (`data.connect`) e reabrir: vem snapshot novo, nada se perde na tela.
- Canal de eventos terminado sem `Closed` (canal cheio no fim): trate como
  conexão encerrada.
- `DataStream::close()`/`Drop` nunca bloqueiam (o close frame vai numa
  thread); escrita em socket tem timeout de 5 s.

## Threads (e por que não tokio)

Cada conexão roda em threads comuns: o control tem uma de leitura e uma de
escrita; cada stream de dados tem uma. O resultado volta por `async-channel`
e por futures que não dependem de reactor nenhum, então o GPUI (ou qualquer
executor) só faz `.await`. Motivos:

- **Latência da tecla:** a escrita do control tem thread própria e a saída em
  massa vem em outro socket (data), então um `client.key` nunca espera leitura.
- **Menos dependências:** o Rex usa um subconjunto pequeno do WebSocket (sem
  compressão, sem extensões). O client WebSocket próprio tem ~300 linhas com
  testes; tokio + tokio-tungstenite + futures trariam dezenas de crates.
- Poucas conexões (1 control por máquina + 1 data por terminal visível):
  thread por conexão custa pouco.

TLS: a sessão rustls fica num mutex que só é segurado para cifrar/decifrar
em memória; a leitura espera o socket **sem** o lock, então a escrita (tecla)
nunca espera atrás dela. Timeouts: 10 s para conectar, para o handshake TLS e
para o upgrade HTTP; depois, 300 s de silêncio total (o server manda ping a
cada 120 s) derrubam a conexão e cai na reconexão normal. Escrita: 5 s.

## Dependências

`async-channel` (canais sem runtime), `serde`/`serde_json` (JSON),
`base64` (ticket e chave WebSocket), `sha1_smol` (`Sec-WebSocket-Accept`),
`getrandom` (máscara e chave), `bytes` (`Output`), `thiserror`, `tracing`,
`rustls` (TLS; provider aws-lc-rs, o padrão dele, porque o de ring está
obsoleto desde 0.23.48 e o aws-lc já compila no build da ghostty-vt) e
`webpki-roots` (raízes). Teste: `pollster` (`block_on`), `rcgen` (CA de teste).

## Testes

- Offline: `tests/fixtures.rs` com tráfego gravado de um server isolado
  (`tests/fixtures/proto/`, sem dado pessoal) + testes unitários por módulo.
- Integração: `tests/integration.rs`. Cada teste sobe o próprio
  `rex server run --listen unix://<tmp>/rex.sock --state-dir <tmp>/state
  --config <tmp>/init.lua --restore=false --exit-empty` e encerra no fim. Sem
  `rex` = falha (nunca usa o server do dono). `REX_BIN` troca o binário. No CI
  o rex vem de `scripts/proto-install-rex.sh`.
- Remoto: `tests/remote.rs` põe na frente do server isolado um proxy TLS
  do próprio teste (CA descartável do `rcgen`, `https://localhost:<porta>`)
  e roda control, data, queda com retomada no byte exato, token de
  reconexão e os erros tipados. O corte fecha primeiro o lado do server
  (como o `interrupt` no socket local) por causa do limite acima. O Rex não tem listener TLS próprio.
- Obs.: `--listen unix:<path>` (sem `//`) é recusado pelo rex 1.0.1; use
  `unix://<path absoluto>`.

## OSC 7501 (status do app no terminal), verificado no rex 1.0.1

`ESC ] 7501 ; chave=valor:chave=valor BEL` (ou `ESC \`). Chaves: `state`
(`idle|working|done|blocked|error`; `clear` apaga, visto no Claude Code e
não testado), `id`, `kind`, `progress`, `app`, e `msg`/`title` **em base64**. Ex.:
`printf '\033]7501;state=working:app=cargo:msg=aGk=\007'`. OSC 9
(`\033]9;texto\007`) e 777 (`\033]777;notify;T;B\007`) viram
`desktop_notification`.

## Remoto: Tailscale e pareamento (verificado no rex 1.0.1)

**Como o server aceita remoto** (`rex server run --help` + `/llms.txt`):

- Não existe listener TLS no Rex. TCP puro (`--extra-listen 127.0.0.1:P`)
  só sobe com `--allow-anonymous` (todo mundo com acesso total): não usar.
- `--tailscale`: nó tsnet embutido, HTTPS na 443 com certificado Let's
  Encrypt em `https://<hostname>.<tailnet>.ts.net` (padrão `rex`). Liga em
  runtime com `server.tailscale.enable`; estado e URL em `server.status` e no
  evento `tailscale_status_changed` (`https.state` = `available`, `https.url`).
- `--extra-listen tailnet://:PORTA` ou `tailnet-serve`: usa o tailscaled da
  máquina.
- Autenticação remota: identidade Tailscale (WhoIs), sem token nem senha.
  Padrão: só o dono do nó; `--tailscale-allow-tailnet-members` /
  `--tailnet-allow-identified` abrem para o tailnet (ACL). Quem não passa
  recebe **403** com `{"error": "..."}` em toda requisição
  (`Error::Unauthorized`). `client.identity` diz `kind: tailscale`,
  `transport: tailscale`.

**Pareamento (`server.pairing.*`)**, testado num server isolado:

- `open {name}` devolve um link `rex://pair?a=…&n=<nome>&t=<token único>`
  (vira QR), válido 5 min e para um só aparelho. O aparelho pede, os dois
  mostram um código de 6 dígitos e o dono confirma com `confirm {device_id}`
  (ou `reject`). `remove` despareia; `close` fecha a janela. Não há evento:
  é preciso consultar `server.status` (`pairing.request`, `pairing.devices`).
- Todos os `server.pairing.*` (e o campo `pairing` do `server.status`) só
  funcionam pelo **socket Unix local**; por TCP/Tailscale dão 403.
- O transporte **não é HTTPS**: ao abrir, o server sobe um túnel WireGuard
  próprio (wgengine/magicsock do Tailscale embutidos no binário) que passa
  por relays da Superlogical (`relays.superlogical.com`, lista em JSON),
  com chave própria e chave pré-compartilhada. O aparelho é identificado
  por `nodekey:<64 hex>`; `kind: paired_device`, `transport: pairing`. O
  `a=` do link é um blob binário com o endereço do túnel.
- Dispensa estar no tailnet, mas o client precisa falar esse túnel
  (WireGuard + DERP + disco + o pedido de pareamento), e esse protocolo
  **não está documentado** no `/llms.txt`.
- `rex server tailscale pair` é outra coisa: um QR só com o endereço do
  tailnet, sem segredo nenhum; o outro aparelho precisa estar no tailnet.

**Recomendação: tailnet na v1.** Já funciona com o que existe (os hosts do
dono já estão no Tailscale), é HTTPS documentado e está implementado aqui.
Pareamento fica para depois da v1 e só se a Superlogical documentar o
protocolo do túnel; implementar exigiria engenharia reversa e uma pilha
WireGuard/DERP inteira.
