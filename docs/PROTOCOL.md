# Rex server protocol — Phase 0 spec (rex 1.0.1, API revision 31)

Source of truth: the server **publishes its own client API guide** at `GET /llms.txt`
(Markdown, 6.2k lines), `GET /llms.html` and `GET /api/help` (JSON Schemas for every method).
Saved locally (not versioned — Superlogical text and machine-specific captures) in `raw/llms.txt`, `raw/http_api_help.out`, `raw/help.all.json`, `raw/describe/*.txt`.
Everything below was checked on the wire (strace + a throwaway stdlib Python client, kept in the git history).

## 1. Transport

- Local: HTTP/1.1 over the Unix socket `$XDG_RUNTIME_DIR/rex/server.sock` (`$XDG_RUNTIME_DIR/rex/`).
  Any Host header works. Remote: same HTTP API over HTTPS via built-in Tailscale (tsnet).
- Endpoints: `GET /api/control` (WebSocket, subprotocol `rex.control.v1`),
  `GET /api/data` (WebSocket, subprotocol `rex.data.terminal.v1` or `rex.data.bytes.v1`),
  `GET /api/help`, `GET /llms.txt`, `GET /llms.html`. Other paths answer 404.
- The CLI is Go (`Go-http-client/1.1`, cobra). It offers permessage-deflate (no context takeover)
  but sends uncompressed frames. The server works with or without it. Data connections are never
  compressed.

## 2. Auth

- Unix socket: **peer credentials (SO_PEERCRED)**. No token, no cookie. `server.whoami` →
  `{"principal":{"kind":"peer","transport":"unix","uid":<uid>,...},"account":"<user>"}`.
- Tailscale: server-side WhoIs on the tailnet identity (`kind:"tailscale"`, login_name, node).
  Optional "pairing" for devices (`kind:"paired_device"`). A caller that isn't allowed gets 403 + JSON
  `{"error":...}`. A third-party client on the tailnet needs no credentials beyond being the same
  Tailscale user.
- Secrets on disk (not read): `~/.local/state/rex/` (tsnet state, host-id, machine-owner,
  snapshots of sessions/terminals). No `~/.config/rex` exists. `/etc/rex/accounts.jsonc` sets
  the login-server policy.
- Data tickets work only for the same principal that requested them.

## 3. Control protocol (`rex.control.v1`)

One JSON object per WebSocket **text** message. A binary message gets close 1003.

```
C> {"type":"hello","api_revision":31,"client":{"kind":"cli|app|agent|other","platform":"linux",
     "name":"x","version":"0.1","label":"opt"}, "reconnect_token":"<opt>","api_min_revision":0}
S< {"type":"welcome","protocol":"rex.control.v1","limits":{"max_message_bytes":1048576},
     "client":{"id":"client:<uuid>","reconnect_token":"<secret>","resumed":false},
     "api_revision":31,"api_server_revision":31}
C> {"type":"request","id":"1","method":"session.view","payload":{"session_id":"session:<uuid>"}}
S< {"type":"response","id":"1","seq":0,"payload":{...}}       // or "error":{code,message,status}
S< {"type":"event","seq":N,"payload":{"type":"session_event","payload":{"session_id":..,
     "event":{"type":"block_created","payload":{...}}}}}
```

- Send hello within 5 s and keep it under 512 bytes, uncompressed. Version negotiation: the server
  picks the newest revision both sides speak (server 0..31) and translates older shapes.
  "Revision" = monotonic API change counter. The SDK keeps an `apihistory/rNNNN_*` package per
  change, which signals a commitment to compatibility.
- `seq`: events are numbered per connection with no gaps. A response carries the last queued
  `seq`. Apply the result, then events with a higher seq. `session_view_changed` carries only
  `revision`, so re-fetch `session.view` (idempotent, compare revisions).
- Requests run concurrently except an ordered set (`block.event`, `client.key`, focus/layout
  mutations…). Ids must be unique among requests still in flight.
- Keepalive: the server pings every 120 s. Three missed pongs → close 1001. Reconnect grace is 60 s
  with `reconnect_token` (events in the gap are lost and seq restarts at 1).
- Errors: `bad_request, not_found, method_not_found, session_not_found, conflict (not attached),
  not_supported, refused, client_unavailable, too_large, revision_too_low, timeout, internal`.
- Block methods: `method = "<creator>.<name>"`, payload `{session_id, block_id, args:{...}}`.

### Data model

server → **session** (id `session:<uuidv7>`, label) → **window** (= tab, `window:`) → layers
(`kind:"tiled"` layout tree + floating layers, `layer:`) → **block** (`block:`, creator
`com.superlogical.terminal`, flavor `.shell`). The layout tree uses normalized rects
`[x,y,w,h]` in 0..1 with `split{direction,before,after}` and leaf `{block_id}`. A view also has
`active_window_id`, `focused_block_id` per window, owners, and `revision`. Clients have ids
`client:<uuid>`. Detached blocks exist (`session.list_blocks`). Sample: `raw/probe-view.json`.

### Methods a GUI client needs

| Need | Method |
| --- | --- |
| Connect + list + attach | `session.bootstrap {event_scope:"session"\|"all", attach_session_ids:[..], data_tickets:[{creator_name:"com.superlogical.terminal",data_ref_id:"terminal",subprotocol:"rex.data.terminal.v1"}]}` (tickets for every visible terminal in one call) |
| List sessions | `session.list`, or events after `attach_all` |
| Attach/detach one session | `session.attach` / `session.detach` (attach alone does **not** resize anything) |
| Layout snapshot | `session.view` |
| Terminal stream ticket | `data.connect {session_id,block_id,data_ref_id:"terminal",subprotocol}` |
| Keys | `client.key {session_id, block_id?, key:{key:"key_a"(W3C code snake_case), mods:"shift+ctrl+alt+super", consumed_mods, text, unshifted_codepoint, composing, action:"press\|repeat\|release"}, prefix?:["ctrl+b"]}`. The server encodes keys per terminal mode (kitty, modifyOtherKeys) and runs Lua bindings first. |
| Raw input / paste | `block.event {event:{type:"paste",payload:{text}}}` (also `key`,`mouse`,`wheel`,`focus{action:in\|out}`); `com.superlogical.terminal.write {args:{data}}` for raw bytes |
| Size | `com.superlogical.terminal.resize {args:{columns,rows,cell_width_px?,cell_height_px?}}`; `.size` |
| Ownership | `session.own_block {block_ids,mode:"take"\|"request"}`, `session.disown_block` |
| Tabs/panes | `session.new_window {window_label?, layout:{block:{flavor:"com.superlogical.terminal.shell"}}}`, `session.close_window {window_id}`, `session.new_split`, `block.close`, `session.focus_*`, `session.resize_pane`, `session.zoom_block` |
| Sessions | `session.create {label, initial_windows:[{layout:{block:{flavor}}}]}`, `session.destroy` |
| Text/scrollback | `com.superlogical.terminal.format {args:{format:"text\|html\|vt", extra_*:bool, max_bytes}}` |
| Misc | `.title`, `.pwd`, `.modes`, `.process`, `client.keymap`, `client.action` |

Events seen (`raw/events-probe.jsonl`, `raw/multi/multi-report.json`): `client_connected/
disconnected`, `block_created/closed`, `block_owner_changed{owner,previous,reason}`,
`window_created/closed`, `active_window_changed`, `session_view_changed{revision}`,
`block_event{creator_name,name:"process_changed"|"size_changed"|...}`, `session_created/destroyed`.
A `block_event` arrives only with `session.attach` or `event_scope:"all"`.

## 4. Data connection (`/api/data`, `rex.data.terminal.v1`)

Handshake (binary, little-endian):

| Msg | Layout |
| --- | --- |
| HELLO (C) | `0x01` + 16-byte ticket (base64url-decoded from `data.connect`) |
| RESUME (C) | `0x02` + 16-byte reconnect token + u64 stream bytes consumed |
| WELCOME (S) | `0x81` + 16-byte reconnect token + 3 zero bytes + u32 resume grace ms (60000 observed) + u64 channel nonce |
| REJECT (S) | `0x82` + reason (01 bad ticket, 02 already connected (observed), 03 unavailable, 05 malformed, 07 subprotocol mismatch) |

After the WELCOME, every binary message is a chunk of one byte stream. Chunk boundaries mean nothing.
Data is server→client only. Input goes over control. The server ignores client messages after the
WELCOME. One stream per (client, block, data_ref).

Stream contents (observed, `raw/data1/data-stream.bin`):
1. **Ghostty snapshot** (binary, magic `GHOSTSNP`, version 1. It is an ordered record stream
   with CRCs per upstream libghostty docs). 1167 bytes for an idle 80x24 shell. It includes
   scrollback and modes.
2. `ESC _ rex1;<nonce>;{"type":"resize","cols":80,"rows":24,"cell_width_px":8,
   "cell_height_px":16,"owner":null} ESC \`, always right after the snapshot.
   Optionally a `theme` APC follows.
3. **Raw PTY output bytes (VT)**, verbatim (e.g. `echo PHASE0_HELLO\r\n\x1b[?2004l…`), with
   in-band APCs `resize`, `theme`, `child_exited{exit_code}` inserted where it is safe to apply
   them. Ignore an APC whose nonce doesn't match (program-printed spoof).

A client can find the snapshot end by scanning for `ESC _ rex1;<nonce>;` (the 64-bit random nonce
makes a false match practically impossible).

Resume (verified): drop the socket without a close frame, open a new `/api/data`, send RESUME with the
exact consumed byte count. The WELCOME keeps the same nonce and the stream continues with no snapshot.
A close with 1000 ends the stream. 4xxx/`block closed` = don't reconnect. 1013 = new ticket needed.

## 5. Size semantics (verified with 2 clients)

- One PTY size per block, shared by all clients (no per-client view size and no smallest-wins).
- The size **follows the block owner**. No owner → any client's `resize` applies at once.
  With an owner, a non-owner's resize is only recorded in `size.desired[]` and applied when that
  client becomes owner. On `disown`, ownership passes to the most recent `request`er (a `take`
  goes ahead of a `request`) and its desired size is applied immediately.
- Creating a block (`session.new_window` etc.) makes the creating client its owner
  (`block_owner_changed`). A disconnecting owner releases it (it gets the block back within the
  60 s reconnect grace).
- Every size change reaches **all** streams as a `resize` APC, plus a `size_changed` block_event
  on control. A client whose viewport differs must letterbox or clip (as the iOS app presumably does).
- Implication for a GUI client: `own_block take` on focus/visible blocks, then resize to the viewport.
  This will **resize the PTY under every other attached client** (e.g. the iPhone app). Choose an
  ownership policy deliberately (claim on focus/input, `request` otherwise).

## 6. Multi-client sync (verified)

Two clients A and B were attached. B's `write` showed up in both streams byte-identically
(`identical: true`). Both received the same resize APCs and events. `session.list_clients` also
showed the user's iOS app (Tailscale) auto-attached to the new probe session, so the official app
attaches to every session.

## 7. Remote endpoint

`https://rex.<tailnet>.ts.net` doesn't resolve from this host (the server embeds tsnet. The
host isn't on the tailnet via system tailscaled), so no live headers. Per the docs it is the same
HTTP + WebSocket API, authenticated by Tailscale identity (WhoIs). 403 with a JSON error for
disallowed users. The welcome may advertise extra `carriers` (e.g. QUIC with ALPN). A Linux client
would need to be on the tailnet (system tailscaled or embedded tsnet).

## 8. Stability / terms

- The API is explicitly documented "so that you can write your own client, script, or tool".
  It has revision negotiation, back-translation to rev 0, "ignore unknown fields/types" rules,
  and per-revision SDK history packages. That points to a deliberately public, stable contract.
- The snapshot is "meant for terminal emulators built on Ghostty". That is the one non-JSON,
  emulator-specific format.
- No license or terms text found in the package (`dpkg -L rex`, no /usr/share/doc) or in the
  strings. The package is proprietary ("Superlogical", hello@superlogical.com). No API ToS found.

## 9. Open questions / unknowns

- **Ghostty snapshot decoding in Rust.** Upstream libghostty-vt has a snapshot API
  (`ghostty_snapshot_encode/decoder_*`). Not yet confirmed: whether the Rex wire version 1
  matches the upstream ABI, and whether there are Rust bindings. alacritty_terminal can't read it.
  Options: (a) use libghostty-vt (FFI) as the emulator instead of alacritty_terminal. This is the
  cleanest because the server's own emulator is Ghostty. (b) Skip the snapshot (scan to the first
  nonce APC), seed alacritty with `terminal.format{format:"vt",extra_*:true}`, then apply live
  bytes. There is a race: output between the snapshot and the `format` call can duplicate or drop,
  and fidelity is lower (kitty graphics, exotic modes).
- Exact payload shapes for `block.event` `mouse`/`wheel` (in `raw/llms.txt` method/event
  reference, not tested).
- **fs blocks are exercised** (2026-12-30): `session.new_block {flavor:"com.superlogical.fs.fs"}`
  makes a detached block that only moves files, as tars on `rex.data.bytes.v1`.
  `com.superlogical.fs.upload_begin {ref:"upload:<uuid>", path, roots, entries, size}`: to an
  existing directory each top-level entry goes inside it, merging into folders already there and
  replacing files of the same name. `com.superlogical.fs.download_begin {ref:"download:<uuid>",
  paths, recursive}`: the server sends the tar, then an empty binary message, then closes with
  1000; a path that matches nothing fails the call. `~` is the server user's home. See
  `exodus-proto/src/data/fs.rs`. **Dial tunnels are exercised** (2026-12-26, captured from `rex forward new -L`):
  `session.new_block {flavor:"com.superlogical.tunnel.dial", options:{host, port,
  client_address}, label}` creates a detached block owned by the caller. The client listens on
  its own machine and, per accepted connection, calls `data.connect` with a fresh
  `data_ref_id` `conn:<26 base32 letters>` and `subprotocol:"rex.data.bytes.v1"`. Bytes go both
  ways as binary messages; an empty binary message ends one direction (half close); once both
  ended, the client closes with 1000. `block.close` on the tunnel ends the forward;
  `com.superlogical.tunnel.info` reports target, client_address and live connections. See
  `exodus-proto/src/data/tunnel.rs`.
- Ports (`com.superlogical.terminal.ports`, event `ports_changed` with the whole list): the
  event came about 1 s after `python3 -m http.server` started listening. Only processes still
  in the terminal count (no daemons, no `docker compose up -d`). **Uploads are exercised** (2026-12-26, captured from
  `rex cp`, since llms.txt names the stream but not its framing): after the WELCOME the client
  sends the bytes as binary messages of up to 64 KiB, then one empty binary message to end its
  input. The server may send its own empty binary message (end of its output). It closes with 1000
  once the file is in place. Any other close is a failure, such as 4006 for a size mismatch.
  `terminal.upload_begin` stores the file under the server's `state/uploads/` and, once the whole
  batch arrives, types the paths shell-escaped with a trailing space. See
  `exodus-proto/src/data/upload.rs`.
- Kitty graphics placement in the stream (`kittyapc` rewrite packages exist).
- How Rex.app handles size mismatch between clients (letterbox?). The client decides.
- Behaviour of `client.set_script`/Lua keymaps for a third-party client (keymap via `client.keymap`).

## 10. Verdict

**Feasible, low protocol risk.** Plain WebSocket + JSON control, documented by the server itself,
with a versioned compatibility scheme. Terminal output is raw VT plus small JSON APCs, and input is
structured keys or paste.
Biggest risks:
1. Initial-state snapshot is in Ghostty's binary format. Prefer libghostty-vt over
   alacritty_terminal, or accept the format(vt) seeding race.
2. Owner-based shared sizing. A GUI that claims and resizes will reflow the PTY for other clients
   (iPhone).
3. Proprietary server. No explicit API license, and the snapshot format may change with Ghostty
   (guarded by `GHOSTSNP` version + API revision).
4. Remote use requires tailnet membership on the Linux host.
