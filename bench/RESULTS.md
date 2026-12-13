# Resultados do benchmark

Gerado por `make bench` em 2026-12-13, contra um rex server isolado.
CPU: 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (8 núcleos). Build release. Método e limites: bench/README.md.

| Métrica | Medido | Meta | Situação |
| --- | --- | --- | --- |
| Grade medida | 283x81 células | ~300x80 (ultrawide) | sem meta |
| Tecla → eco aplicado (sem pintar) | p50 0.81 / p99 1.85 / max 2.15 ms (100 quadros) | ≤ 3 ms p99 | ok |
| Tecla → quadro com o eco pintado | p50 9.27 / p99 18.43 / max 18.47 ms (100 quadros) | ≤ 20 ms p99 (1 vblank de 60 Hz + 3 ms) | ok |
| Quadro normal (digitando) | p50 0.23 / p99 0.34 / max 0.40 ms (153 quadros) | ≤ 4 ms p99 | ok |
| Quadro com `seq 1 200000` | p50 0.87 / p99 1.20 / max 2.55 ms (10 quadros) | ≤ 4 ms p99 | ok |
|   └ só moldar as linhas (prepaint) | p50 0.56 / p99 0.66 / max 0.77 ms (10 quadros) | sem meta | sem meta |
| Quadro pior caso (cor por célula) | p50 10.60 / p99 18.66 / max 22.73 ms (11 quadros) | ≤ 25 ms p99 (limite do GPUI) | ok |
|   └ só moldar as linhas (prepaint, nosso) | p50 2.15 / p99 3.44 / max 3.56 ms (11 quadros) | ≤ 4 ms p99 | ok |
| CPU parado (pisca do cursor desligado) | 0 ticks (10 ms) em 10 s; 0 quadros | ~0 (sem redesenho) | ok |
| RAM com 20 abas, 8 terminais vivos (como o app) | 271 MB total (181 MB base) | ≤ 300 MB | ok |
|   └ pior caso: 20 terminais vivos | 409 MB total (11.4 MB cada) | sem meta | sem meta |
| Abertura até o primeiro quadro com o terminal | mediana 221 ms (máx 381 ms; 5 execuções: 381 206 230 221 208) | ≤ 300 ms | ok |
| Idem, com uma aba de editor salva (M12) | mediana 226 ms (máx 316 ms; 5 execuções: 175 207 263 226 316) | ≤ 300 ms | ok |
| Binário release (sem símbolos, como no pacote) | 64.6 MB (73.8 MB antes do strip) | sem meta | sem meta |

## Vazão do feed (exodus-term, 300x80, sem rede nem GPU)

```
grade 300x80: leitura cheia 1.074 ms/quadro, sem mudança 0.0006 ms/quadro
feed: 50 MB em 0.241 s = 207 MB/s
```
Meta: "não pior que Ghostty" (sem referência instalada aqui: sem meta).

## Antes da otimização do M4 (M3 como entregue, mesma grade 329x81)

Medido com `make bench` antes de trocar a moldagem por linha pela de
glifo por célula (máquina com carga alta, load ~12 em 8 núcleos).

| Cenário (quadro, ms) | Antes p50 / p99 | Depois p50 / p99 |
| --- | --- | --- |
| Normal (digitando) | 2.15 / 5.54 | 0.08 / 0.13-0.25 |
| `seq 1 200000` | 32.19 / 42.86 | 1.43 / 1.72-1.90 |
| Pior caso (cor por célula) | 36.25 / 45.44 | 14-21 / 20-38 (varia com a carga da máquina) |
| Pior caso, só moldar | 23.71 / 32.65 | 2.4-4.1 / 3.7-6.2 |
