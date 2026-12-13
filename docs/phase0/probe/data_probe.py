"""Phase 0: open a rex.data.terminal.v1 stream on the phase0-probe session ONLY.

Usage: python3 -I data_probe.py OUTDIR
"""

import base64
import json
import os
import socket
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rexws import WS, Control  # noqa: E402

PROBE_SESSION = "session:01a26cdc-ac2b-70e1-aa1d-c6b5a8470312"
PROBE_BLOCK = "block:01a26cdc-ac2b-71c5-85b1-f0e5c0206fdf"
SUB = "rex.data.terminal.v1"


def main(out: str):
  log = open(os.path.join(out, "control-log.txt"), "w")
  c = Control("phase0-data-probe", log)
  r = c.call("target.resolve", {"kinds": ["session"], "queries": [PROBE_SESSION]})
  label = r["payload"]["results"][0]["target"]["label"]
  assert label == "phase0-probe", label
  c.call("session.attach", {"session_id": PROBE_SESSION})
  size0 = c.call("com.superlogical.terminal.size",
                 {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK, "args": {}})
  t = c.call("data.connect", {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK,
                              "data_ref_id": "terminal", "subprotocol": SUB})
  ticket = base64.urlsafe_b64decode(t["payload"]["ticket"] + "==")
  d = WS("/api/data", SUB)
  open(os.path.join(out, "data-handshake.txt"), "w").write(d.handshake)
  d.send(b"\x01" + ticket, 2)
  op, welcome = d.recv()
  info = {"op": op, "len": len(welcome), "first": welcome[:1].hex()}
  if welcome[:1] == b"\x81":
    info["grace_ms"] = struct.unpack("<I", welcome[20:24])[0]
    info["nonce"] = struct.unpack("<Q", welcome[24:32])[0]
    info["zero_bytes"] = welcome[17:20].hex()
  json.dump(info, open(os.path.join(out, "data-welcome.json"), "w"), indent=1)
  stream = open(os.path.join(out, "data-stream.bin"), "wb")
  frames = open(os.path.join(out, "data-frames.txt"), "w")
  d.s.settimeout(1.5)

  def drain(tag):
    while True:
      try:
        op, data = d.recv()
      except (socket.timeout, TimeoutError):
        return
      frames.write(f"[{tag}] op={op} len={len(data)} head={data[:48]!r}\n")
      frames.flush()
      if op == 8:
        return
      stream.write(data)
      stream.flush()

  drain("initial")
  steps = [
    ("write", "com.superlogical.terminal.write", {"data": "echo PHASE0_HELLO\n"}),
    ("paste", "block.event", None),
    ("resize-100x30", "com.superlogical.terminal.resize", {"cols": 100, "rows": 30}),
    ("key-enter", "client.key", None),
  ]
  for tag, method, args in steps:
    if method == "block.event":
      p = {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK,
           "event": {"type": "paste", "payload": {"text": "echo PASTED\n"}}}
    elif method == "client.key":
      p = {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK,
           "key": {"key": "enter", "mods": "", "consumed_mods": "", "text": "\r",
                   "unshifted_codepoint": 13, "composing": False, "action": "press"}}
    else:
      p = {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK, "args": args}
    res = c.call(method, p)
    frames.write(f"### {tag}: {json.dumps(res)[:400]}\n")
    drain(tag)
  size1 = c.call("com.superlogical.terminal.size",
                 {"session_id": PROBE_SESSION, "block_id": PROBE_BLOCK, "args": {}})
  json.dump({"before": size0, "after": size1}, open(os.path.join(out, "sizes.json"), "w"),
            indent=1)
  json.dump(c.events, open(os.path.join(out, "control-events.json"), "w"), indent=1)
  d.close()
  c.ws.close()


if __name__ == "__main__":
  main(sys.argv[1])
