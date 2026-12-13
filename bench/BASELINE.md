## Antes da otimização do M4 (M3 como entregue, mesma grade 329x81)

Medido com `make bench` antes de trocar a moldagem por linha pela de
glifo por célula (máquina com carga alta, load ~12 em 8 núcleos).

| Cenário (quadro, ms) | Antes p50 / p99 | Depois p50 / p99 |
| --- | --- | --- |
| Normal (digitando) | 2.15 / 5.54 | 0.08 / 0.13-0.25 |
| `seq 1 200000` | 32.19 / 42.86 | 1.43 / 1.72-1.90 |
| Pior caso (cor por célula) | 36.25 / 45.44 | 14-21 / 20-38 (varia com a carga da máquina) |
| Pior caso, só moldar | 23.71 / 32.65 | 2.4-4.1 / 3.7-6.2 |
