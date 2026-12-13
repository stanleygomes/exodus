"""Decode masked client WebSocket frames found in strace write() lines."""
import re, sys, codecs
def unesc(s):
  return codecs.escape_decode(s.encode('latin1'))[0]
for line in open(sys.argv[1], encoding='latin1'):
  m = re.search(r'write\(\d+, "(.*)", \d+\)', line)
  if not m: continue
  b = unesc(m.group(1))
  if len(b) < 6 or b[0] not in (0x81, 0x82, 0x88, 0x89, 0x8a, 0x01, 0x80) or not (b[1] & 0x80): continue
  ln = b[1] & 0x7f; i = 2
  if ln == 126: ln = int.from_bytes(b[2:4], 'big'); i = 4
  elif ln == 127: ln = int.from_bytes(b[2:10], 'big'); i = 10
  key = b[i:i+4]; p = b[i+4:i+4+ln]
  data = bytes(x ^ key[j % 4] for j, x in enumerate(p))
  print(f'opcode={b[0]&0xf} len={ln}:', data[:2000])
