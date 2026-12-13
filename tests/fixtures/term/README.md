# tests/fixtures/term

Data stream real de um rex server **isolado** (Rex 1.0.1, API 31), gravado
por `scripts/term-capture-fixture.py`. Bash sem rc, prompt `$ `, sem dado
pessoal. Por cenário (`shell` = tela normal, `alt` = snapshot tirado na tela
alternativa):

- `*.snapshot.bin`: snapshot Ghostty (`GHOSTSNP` v1) exatamente como chega
  depois do WELCOME, até o primeiro `ESC _ rex1;<nonce>;`.
- `*.output.bin`: o resto do stream (APC `resize` do Rex + VT cru).
- `*.capture.txt`: `rex capture` do bloco no fim (a resposta certa).
- `*.meta.json`: nonce e comandos rodados antes/depois de conectar.

Regravar: `python3 -I scripts/term-capture-fixture.py tests/fixtures/term`.
