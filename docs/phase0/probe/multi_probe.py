"""Phase 0: two clients on the phase0-probe session; size/ownership/sync/resume.

Usage: python3 -I multi_probe.py OUTDIR
"""

import base64
import json
import os
import re
import socket
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rexws import WS, Control  # noqa: E402

S = "session:01a26cdc-ac2b-70e1-aa1d-c6b5a8470312"
B = "block:01a26cdc-ac2b-71c5-85b1-f0e5c0206fdf"
SUB = "rex.data.terminal.v1"
APC = re.compile(rb"\x1b_rex1;(\d+);(.*?)\x1b\\")


class Stream:
  def __init__(self, ctl: Control, name: str, out: str):
    t = ctl.call("data.connect", {"session_id": S, "block_id": B,
                                  "data_ref_id": "terminal", "subprotocol": SUB})
    self.ws = WS("/api/data", SUB)
    self.ws.send(b"\x01" + base64.urlsafe_b64decode(t["payload"]["ticket"] + "=="), 2)
    op, w = self.ws.recv()
    assert w[0] == 0x81, w
    self.token, self.nonce = w[1:17], struct.unpack("<Q", w[24:32])[0]
    self.count = 0
    self.buf = b""
    self.name = name
    self.f = open(os.path.join(out, f"stream-{name}.bin"), "wb")
    self.ws.s.settimeout(1.0)

  def drain(self):
    got = b""
    while True:
      try:
        op, data = self.ws.recv()
      except (socket.timeout, TimeoutError):
        break
      if op == 8:
        got += b"<CLOSE " + data + b">"
        break
      self.count += len(data)
      got += data
      self.f.write(data)
    self.buf += got
    return got

  def apcs(self, data):
    return [json.loads(m.group(2)) for m in APC.finditer(data)
            if int(m.group(1)) == self.nonce]


def tcall(c, m, args):
  return c.call("com.superlogical.terminal." + m, {"session_id": S, "block_id": B,
                                                  "args": args})


def main(out):
  rep = []

  def note(k, v):
    rep.append({k: v})
    print(k, json.dumps(v)[:500])

  logA = open(os.path.join(out, "ctlA.txt"), "w")
  logB = open(os.path.join(out, "ctlB.txt"), "w")
  a, b = Control("probe-A", logA), Control("probe-B", logB)
  lab = a.call("target.resolve", {"kinds": ["session"], "queries": [S]})
  assert lab["payload"]["results"][0]["target"]["label"] == "phase0-probe"
  note("A.attach", a.call("session.attach", {"session_id": S})["payload"].get("client_id"))
  note("B.attach", b.call("session.attach", {"session_id": S})["payload"].get("client_id"))
  sa, sb = Stream(a, "A", out), Stream(b, "B", out)
  sa.drain(); sb.drain()
  note("A.stream.initial_apcs", sa.apcs(sa.buf))
  note("size0", tcall(a, "size", {}))
  # No owner: A resizes -> applies at once
  note("A.resize(100x30)", tcall(a, "resize", {"columns": 100, "rows": 30}))
  note("A.sees", sa.apcs(sa.drain())); note("B.sees", sb.apcs(sb.drain()))
  # A takes ownership; B requests a different size -> deferred
  note("A.own(take)", a.call("session.own_block", {"session_id": S, "block_ids": [B],
                                                   "mode": "take"}))
  note("B.resize(120x40)", tcall(b, "resize", {"columns": 120, "rows": 40}))
  note("A.sees", sa.apcs(sa.drain())); note("B.sees", sb.apcs(sb.drain()))
  note("size1", tcall(a, "size", {}))
  # B queues for ownership; A disowns -> B becomes owner and its size applies
  note("B.own(request)", b.call("session.own_block", {"session_id": S, "block_ids": [B],
                                                      "mode": "request"}))
  note("A.disown", a.call("session.disown_block", {"session_id": S, "block_ids": [B]}))
  note("A.sees", sa.apcs(sa.drain())); note("B.sees", sb.apcs(sb.drain()))
  note("size2", tcall(a, "size", {}))
  # Sync: B types, both streams see the output
  tcall(b, "write", {"data": "echo SYNC_$((6*7))\n"})
  ga, gb = sa.drain(), sb.drain()
  note("sync", {"A_has": b"SYNC_42" in ga, "B_has": b"SYNC_42" in gb,
                "identical": ga == gb})
  # Resume: drop A's data socket without close frame, resume with exact count
  sa.ws.s.close()
  r = WS("/api/data", SUB)
  r.send(b"\x02" + sa.token + struct.pack("<Q", sa.count), 2)
  op, w = r.recv()
  note("resume.welcome", {"first": hex(w[0]), "len": len(w),
                          "same_nonce": struct.unpack("<Q", w[24:32])[0] == sa.nonce})
  tcall(b, "write", {"data": "echo AFTER_RESUME\n"})
  r.s.settimeout(1.0)
  got = b""
  try:
    while True:
      op, d = r.recv()
      got += d
  except (socket.timeout, TimeoutError):
    pass
  note("resume.stream", {"bytes": len(got), "has_after": b"AFTER_RESUME" in got,
                         "starts_with_snapshot": got[:8] == b"GHOSTSNP"})
  # Second HELLO by same client while a stream exists -> expect REJECT 0x02
  t = a.call("data.connect", {"session_id": S, "block_id": B, "data_ref_id": "terminal",
                              "subprotocol": SUB})
  x = WS("/api/data", SUB)
  x.send(b"\x01" + base64.urlsafe_b64decode(t["payload"]["ticket"] + "=="), 2)
  op, w = x.recv()
  note("dup.hello", {"op": op, "msg": w[:2].hex()})
  note("format.vt", {"head": tcall(a, "format", {"format": "vt", "extra_cursor": True,
                                                 "extra_modes": True})["payload"]
                     .get("content", "")[:200]})
  note("clients", a.call("session.list_clients", {"session_id": S})["payload"])
  # Size back to default-ish; release ownership
  b.call("session.disown_block", {"session_id": S, "block_ids": [B]})
  json.dump({"report": rep, "eventsA": a.events, "eventsB": b.events},
            open(os.path.join(out, "multi-report.json"), "w"), indent=1)
  for s in (r, sb.ws):
    s.close()
  a.ws.close(); b.ws.close()


if __name__ == "__main__":
  main(sys.argv[1])
