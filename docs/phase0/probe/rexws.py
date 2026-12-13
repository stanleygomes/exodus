"""Minimal WebSocket client over the Rex unix socket (stdlib only).

Used only for Phase 0 protocol discovery against the phase0-probe session.
"""

import base64
import json
import os
import socket
import struct

SOCK = os.path.join(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}"), "rex/server.sock")


class WS:
  def __init__(self, path: str, subprotocol: str, sock_path: str = SOCK):
    self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    self.s.connect(sock_path)
    key = base64.b64encode(os.urandom(16)).decode()
    req = (
      f"GET {path} HTTP/1.1\r\nHost: rex\r\nConnection: Upgrade\r\n"
      f"Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n"
      f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: {subprotocol}\r\n\r\n"
    )
    self.s.sendall(req.encode())
    buf = b""
    while b"\r\n\r\n" not in buf:
      chunk = self.s.recv(4096)
      if not chunk:
        raise ConnectionError(f"closed during handshake: {buf!r}")
      buf += chunk
    head, self.buf = buf.split(b"\r\n\r\n", 1)
    self.handshake = head.decode("latin1")
    if " 101 " not in self.handshake.splitlines()[0]:
      raise ConnectionError(self.handshake + "\n" + self.buf.decode("latin1"))

  def _read(self, n: int) -> bytes:
    while len(self.buf) < n:
      chunk = self.s.recv(65536)
      if not chunk:
        raise ConnectionError("closed")
      self.buf += chunk
    out, self.buf = self.buf[:n], self.buf[n:]
    return out

  def send(self, data, opcode: int | None = None):
    if isinstance(data, str):
      data = data.encode()
      opcode = opcode or 1
    opcode = opcode or 2
    hdr = bytes([0x80 | opcode])
    n = len(data)
    if n < 126:
      hdr += bytes([0x80 | n])
    elif n < 65536:
      hdr += bytes([0x80 | 126]) + struct.pack(">H", n)
    else:
      hdr += bytes([0x80 | 127]) + struct.pack(">Q", n)
    mask = os.urandom(4)
    body = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    self.s.sendall(hdr + mask + body)

  def recv(self):
    """Return (opcode, payload) for one complete message; answers pings."""
    msg, first_op = b"", None
    while True:
      b0, b1 = self._read(2)
      op, fin, n = b0 & 0x0F, b0 & 0x80, b1 & 0x7F
      if b0 & 0x40:
        raise ValueError("compressed frame (RSV1) not supported")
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
      if first_op is None:
        first_op = op
      msg += payload
      if fin:
        return first_op, msg

  def close(self):
    try:
      self.send(struct.pack(">H", 1000), 8)
    finally:
      self.s.close()


class Control:
  def __init__(self, name: str = "phase0-probe", log=None):
    self.ws = WS("/api/control", "rex.control.v1")
    self.n = 0
    self.events = []
    self.log = log
    hello = {
      "type": "hello",
      "client": {"kind": "cli", "platform": "linux", "name": name,
                 "version": "0.0.1"},
      "api_revision": 31,
    }
    self._send(hello)
    self.welcome = self._recv()

  def _send(self, obj):
    raw = json.dumps(obj)
    if self.log:
      self.log.write("C> " + raw + "\n")
    self.ws.send(raw)

  def _recv(self):
    op, data = self.ws.recv()
    if self.log:
      self.log.write(f"S< (op={op}) " + data.decode("utf-8", "replace") + "\n")
      self.log.flush()
    if op == 8:
      raise ConnectionError(f"close: {data!r}")
    return json.loads(data)

  def call(self, method: str, params=None):
    self.n += 1
    rid = f"p-{self.n}"
    req = {"type": "request", "id": rid, "method": method}
    if params is not None:
      req["payload"] = params
    self._send(req)
    while True:
      msg = self._recv()
      if msg.get("type") == "response" and msg.get("id") == rid:
        return msg
      if msg.get("type") == "error" and msg.get("id") == rid:
        return msg
      self.events.append(msg)

  def next_event(self):
    msg = self._recv()
    self.events.append(msg)
    return msg
