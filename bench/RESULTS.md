# Resultados do benchmark (M4)

Gerado por `make bench` em 2026-12-13, contra um rex server isolado.
CPU: 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (8 núcleos). Build release. Método e limites: bench/README.md.

| Métrica | Medido | Meta | Situação |
| --- | --- | --- | --- |
| Grade medida | 329x81 células | ~300x80 (ultrawide) | sem meta |
| Tecla → eco aplicado (sem pintar) | p50 0.61 / p99 1.71 / max 1.78 ms (100 quadros) | sem meta | sem meta |
| Tecla → quadro com o eco pintado | p50 9.66 / p99 17.53 / max 18.12 ms (99 quadros) | ≤ 8 ms p99 | acima da meta |
| Quadro normal (digitando) | p50 0.07 / p99 0.19 / max 0.28 ms (150 quadros) | ≤ 4 ms p99 | ok |
| Quadro com `seq 1 200000` | p50 0.92 / p99 1.39 / max 1.45 ms (9 quadros) | ≤ 4 ms p99 | ok |
|   └ só moldar as linhas (prepaint) | p50 0.72 / p99 0.88 / max 1.05 ms (9 quadros) | sem meta | sem meta |
| Quadro pior caso (cor por célula) | p50 13.09 / p99 23.62 / max 28.22 ms (12 quadros) | ≤ 4 ms p99 | acima da meta |
|   └ só moldar as linhas (prepaint) | p50 2.78 / p99 3.65 / max 5.29 ms (12 quadros) | sem meta | sem meta |
| CPU parado | 1 ticks (10 ms) em 10 s; 0 quadros | ~0 (sem redesenho) | ok |
| RAM com 20 terminais (RSS do app) | 395 MB total (164 MB base + 231 MB dos terminais, 11.5 MB cada) | ≤ 200 MB | acima da meta |
| Abertura até o primeiro quadro com o terminal | mediana 198 ms (máx 210 ms; 5 execuções: 198 182 210 184 206) | ≤ 300 ms | ok |

## Vazão do feed (exodus-term, 300x80, sem rede nem GPU)

```
grade 300x80: leitura cheia 1.126 ms/quadro, sem mudança 0.0007 ms/quadro
feed: 50 MB em 0.266 s = 188 MB/s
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
