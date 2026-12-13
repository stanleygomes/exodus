# exodus-proto

Protocolo do Rex (control + data stream) para o Exodus. Sem UI, sem GPU, sem
runtime async. Referência do protocolo: `docs/phase0/SPEC.md`.

## API

- `Endpoint::Unix(path)` / `Endpoint::default_local()`; `Endpoint::Https(url)`
  existe mas devolve `Error::Unsupported` até o M8 (entra como outro
  `Connector`, sem mexer no resto).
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

Para TLS (M8) o `Connector` precisa entregar leitura e escrita separadas
(ex.: rustls com lock curto ou socket não bloqueante).

## Dependências

`async-channel` (canais sem runtime), `serde`/`serde_json` (JSON),
`base64` (ticket e chave WebSocket), `sha1_smol` (`Sec-WebSocket-Accept`),
`getrandom` (máscara e chave), `bytes` (`Output`), `thiserror`, `tracing`.
Teste: `pollster` (`block_on`).

## Testes

- Offline: `tests/fixtures.rs` com tráfego gravado de um server isolado
  (`tests/fixtures/proto/`, sem dado pessoal) + testes unitários por módulo.
- Integração: `tests/integration.rs`. Cada teste sobe o próprio
  `rex server run --listen unix://<tmp>/rex.sock --state-dir <tmp>/state
  --config <tmp>/init.lua --restore=false --exit-empty` e encerra no fim. Sem
  `rex` = falha (nunca usa o server do dono). `REX_BIN` troca o binário. No CI
  o rex vem de `scripts/proto-install-rex.sh`.
- Obs.: `--listen unix:<path>` (sem `//`) é recusado pelo rex 1.0.1; use
  `unix://<path absoluto>`.

## OSC 7501 (status do app no terminal), verificado no rex 1.0.1

`ESC ] 7501 ; chave=valor:chave=valor BEL` (ou `ESC \`). Chaves: `state`
(`idle|working|done|blocked|error`; `clear` apaga, visto no Claude Code e
não testado), `id`, `kind`, `progress`, `app`, e `msg`/`title` **em base64**. Ex.:
`printf '\033]7501;state=working:app=cargo:msg=aGk=\007'`. OSC 9
(`\033]9;texto\007`) e 777 (`\033]777;notify;T;B\007`) viram
`desktop_notification`.
