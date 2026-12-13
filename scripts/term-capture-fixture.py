"""Grava as fixtures do exodus-term a partir de um rex server ISOLADO.

Sobe um `rex server run` proprio (socket e estado num diretorio temporario,
`--restore=false --exit-empty`), cria uma sessao com um bash sem rc (prompt
`$ `, sem dado pessoal), roda comandos com cor, unicode e linha longa, abre o
data stream (`rex.data.terminal.v1`) e grava, por cenario:

- `<nome>.snapshot.bin`: bytes do snapshot Ghostty (`GHOSTSNP`), exatamente
  como chegam depois do WELCOME, ate o primeiro APC `ESC _ rex1;<nonce>;`.
- `<nome>.output.bin`: o resto do stream (APCs do Rex + VT cru).
- `<nome>.capture.txt`: `rex capture` (texto) do mesmo bloco no fim.
- `<nome>.meta.json`: nonce, tamanho e comandos.

Nunca toca no Rex do dono: o CLI sempre recebe `-S unix:<socket isolado>` e
`REX_BLOCK` e removido do ambiente.

Uso: python3 -I scripts/term-capture-fixture.py OUTDIR [TMPDIR]
"""

import base64
import json
import os
import socket
import struct
import subprocess
import sys
import tempfile
import time

SUB = "rex.data.terminal.v1"
ENV = {k: v for k, v in os.environ.items() if not k.startswith("REX_")}


class WS:
  """Cliente WebSocket minimo sobre unix socket (so stdlib)."""

  def __init__(self, sock_path: str, path: str, subprotocol: str):
    self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    self.s.connect(sock_path)
    key = base64.b64encode(os.urandom(16)).decode()
    self.s.sendall((
      f"GET {path} HTTP/1.1\r\nHost: rex\r\nConnection: Upgrade\r\n"
      f"Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n"
      f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: {subprotocol}\r\n\r\n"
    ).encode())
    buf = b""
    while b"\r\n\r\n" not in buf:
      chunk = self.s.recv(4096)
      if not chunk:
        raise ConnectionError(buf)
      buf += chunk
    head, self.buf = buf.split(b"\r\n\r\n", 1)
    if b" 101 " not in head.split(b"\r\n")[0]:
      raise ConnectionError(head)

  def _read(self, n: int) -> bytes:
    while len(self.buf) < n:
      chunk = self.s.recv(65536)
      if not chunk:
        raise ConnectionError("closed")
      self.buf += chunk
    out, self.buf = self.buf[:n], self.buf[n:]
    return out

  def send(self, data: bytes, opcode: int):
    n = len(data)
    hdr = bytes([0x80 | opcode])
    if n < 126:
      hdr += bytes([0x80 | n])
    elif n < 65536:
      hdr += bytes([0x80 | 126]) + struct.pack(">H", n)
    else:
      hdr += bytes([0x80 | 127]) + struct.pack(">Q", n)
    mask = os.urandom(4)
    self.s.sendall(hdr + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

  def recv(self):
    msg, first = b"", None
    while True:
      b0, b1 = self._read(2)
      op, n = b0 & 0x0F, b1 & 0x7F
      if n == 126:
        n = struct.unpack(">H", self._read(2))[0]
      elif n == 127:
        n = struct.unpack(">Q", self._read(8))[0]
      payload = self._read(n)
      if op == 9:
        self.send(payload, 10)
        continue
      if op in (8, 10):
        return op, payload
      first = op if first is None else first
      msg += payload
      if b0 & 0x80:
        return first, msg


def control_open(sock: str) -> WS:
  ws = WS(sock, "/api/control", "rex.control.v1")
  hello = {"type": "hello", "api_revision": 31,
           "client": {"kind": "cli", "platform": "linux", "name": "exodus-fixture",
                      "version": "0.0.1"}}
  ws.send(json.dumps(hello).encode(), 1)
  ws.recv()
  return ws


def control_call(ws: WS, method: str, payload: dict) -> dict:
  ws.send(json.dumps({"type": "request", "id": "f-1", "method": method,
                      "payload": payload}).encode(), 1)
  while True:
    _, data = ws.recv()
    msg = json.loads(data)
    if msg.get("id") == "f-1":
      if "payload" not in msg:
        raise RuntimeError(msg)
      return msg


def rex(sock: str, *args: str) -> str:
  out = subprocess.run(["rex", "-S", f"unix://{sock}", "--autostart=false", *args],
                       env=ENV, check=True, capture_output=True, text=True)
  return out.stdout


def run_cmd(sock: str, block: str, cmd: str, wait: float = 0.6):
  rex(sock, "send", "-b", block, cmd)
  rex(sock, "send-key", "-b", block, "enter")
  time.sleep(wait)


def open_stream(sock: str, session: str, block: str):
  ctl = control_open(sock)
  control_call(ctl, "session.attach", {"session_id": session})
  t = control_call(ctl, "data.connect", {"session_id": session, "block_id": block,
                                          "data_ref_id": "terminal", "subprotocol": SUB})
  ticket = base64.urlsafe_b64decode(t["payload"]["ticket"] + "==")
  d = WS(sock, "/api/data", SUB)
  d.send(b"\x01" + ticket, 2)
  _, welcome = d.recv()
  if welcome[:1] != b"\x81":
    raise ConnectionError(f"reject: {welcome!r}")
  d.s.settimeout(1.0)
  d.ctl = ctl
  return d, struct.unpack("<Q", welcome[24:32])[0]


def drain(d: WS, sink: bytearray):
  while True:
    try:
      op, data = d.recv()
    except (socket.timeout, TimeoutError):
      return
    if op == 8:
      return
    sink += data


BEFORE = [
  "printf '\\e[31mred\\e[0m \\e[1;32mbold green\\e[0m \\e[4;3munder italic\\e[0m\\n'",
  "printf '\\e[7minverse\\e[0m \\e[38;5;208m256\\e[0m \\e[38;2;10;20;30;48;2;200;100;50mrgb\\e[0m\\n'",
  "ls --color=always",
  "printf 'unicode: caf\\xc3\\xa9 \\xe4\\xb8\\xad\\xe6\\x96\\x87 \\xf0\\x9f\\x9a\\x80 ok\\n'",
  "seq 1 40",
]
AFTER_SHELL = [
  "printf 'x%.0s' $(seq 1 130); echo",
  "printf '\\e[1;34mafter snapshot\\e[0m \\xe2\\x9c\\x93\\n'",
  "printf '\\e[?1049h\\e[2J\\e[Halt screen\\e[?1049l'; echo back",
]
AFTER_ALT = ["printf 'still alt \\e[33myellow\\e[0m'"]


def scenario(sock: str, cwd: str, name: str, before, after, alt: bool):
  sh = ["--shell=none", "--env", "PS1=$ ", "--env", "TERM=xterm-256color",
        "--env", "LANG=C.UTF-8", "--env", "LS_COLORS=di=01;34:ex=01;32",
        "--cwd", cwd, "--", "/bin/bash", "--norc", "--noprofile", "-i"]
  info = json.loads(rex(sock, "new", name, "--json", *sh))
  session = info.get("session_id") or info.get("id")
  block = rex(sock, "block", "ls", "-s", session, "--json")
  block = json.loads(block)
  block = (block[0] if isinstance(block, list) else block["blocks"][0])
  block = block.get("block_id") or block.get("id")
  time.sleep(1.0)
  for cmd in before:
    run_cmd(sock, block, cmd)
  if alt:
    run_cmd(sock, block, "printf '\\e[?1049h\\e[2J\\e[H\\e[1;35mALT\\e[0m '; cat")
  d, nonce = open_stream(sock, session, block)
  stream = bytearray()
  drain(d, stream)
  for cmd in after:
    rex(sock, "send", "-b", block, cmd + ("\n" if alt else ""))
    if not alt:
      rex(sock, "send-key", "-b", block, "enter")
    time.sleep(0.6)
  drain(d, stream)
  capture = rex(sock, "capture", "-b", block)
  marker = f"\x1b_rex1;{nonce};".encode()
  cut = bytes(stream).find(marker)
  return session, {
    "snapshot": bytes(stream[:cut]), "output": bytes(stream[cut:]),
    "capture": capture, "meta": {"nonce": nonce, "before": before, "after": after,
                                 "alt": alt},
  }


def main(out: str, tmp: str):
  sock, state = os.path.join(tmp, "rex.sock"), os.path.join(tmp, "state")
  cwd = os.path.join(tmp, "demo")
  os.makedirs(os.path.join(cwd, "dir"), exist_ok=True)
  for f in ("notes.txt", "run.sh"):
    open(os.path.join(cwd, f), "w").close()
  os.chmod(os.path.join(cwd, "run.sh"), 0o755)
  config = os.path.join(tmp, "init.lua")
  open(config, "w").close()
  server = subprocess.Popen(
    ["rex", "server", "run", "--listen", f"unix://{sock}", "--state-dir", state,
     "--restore=false", "--exit-empty", "--config", config],
    env=ENV, stdout=subprocess.DEVNULL, stderr=open(os.path.join(tmp, "server.log"), "w"))
  try:
    for _ in range(100):
      if os.path.exists(sock):
        break
      time.sleep(0.1)
    for name, after, alt in (("shell", AFTER_SHELL, False), ("alt", AFTER_ALT, True)):
      session, res = scenario(sock, cwd, name, BEFORE, after, alt)
      for kind in ("snapshot", "output"):
        open(os.path.join(out, f"{name}.{kind}.bin"), "wb").write(res[kind])
      open(os.path.join(out, f"{name}.capture.txt"), "w").write(res["capture"])
      json.dump(res["meta"], open(os.path.join(out, f"{name}.meta.json"), "w"), indent=1)
      rex(sock, "kill", session)
  finally:
    server.terminate()
    server.wait(10)


if __name__ == "__main__":
  main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp())
