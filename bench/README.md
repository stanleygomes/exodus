# bench

`make bench` roda `bench/run.sh`: sobe um rex server isolado (socket e estado
em pasta temporária; nunca o Rex do dono), abre o `exodus` release com
`EXODUS_BENCH=full` (o app dirige a si mesmo e escreve a tabela) e grava
`bench/RESULTS.md`. A janela abre na sessão gráfica atual. Config, estado e
cache do app ficam numa pasta temporária (nunca os do usuário).

Método (código em `crates/exodus-app/src/bench/`):

- **Grade**: a tela de teste é 1920x1080, então a fonte encolhe
  (`EXODUS_BENCH_FONT`, padrão 9.5) para caber ~300x80 células, o ultrawide
  de 3440 px. O custo do quadro depende do número de células.
- **Quadro**: tempo de CPU de prepaint + paint (sem GPU nem espera do
  compositor). Normal = digitando; `seq 1 200000`; pior caso = `colors.awk`
  (cor de texto e de fundo aleatórias em cada célula, 20 telas).
- **Tecla → quadro**: do `client.key` até o fim da pintura do primeiro
  quadro com o eco. Inclui a espera do próximo vblank (tela de 60 Hz:
  p50 ~8 ms, p99 ~17 ms por construção), por isso a meta é 1 vblank + 3 ms;
  "eco aplicado" é o tempo até o `Term` receber o eco, sem a espera (o
  pipeline nosso, meta 3 ms).
- **CPU parado**: ticks (10 ms) de utime+stime em 10 s com a tela parada,
  pisca do cursor desligado (é o único timer permitido: 1 quadro a cada
  600 ms, só com a janela ativa e o terminal focado).
- **RAM**: 20 `Term` (grade alvo, histórico de 10 000 linhas coloridas,
  teto de 10 MB cada) no mesmo processo; RSS total do app. Conta como o app:
  só as 8 abas mais recentes ficam vivas (`MAX_LIVE_TERMINALS`); o pior
  caso (20 vivas) sai embaixo, sem meta.
- **Pior caso de cores**: a meta de 4 ms vale para a parte nossa (moldar);
  o total tem meta de 25 ms porque o GPUI pinta uma primitiva por trecho
  de cor e de fundo (~23 mil com cor por célula).
- **Abertura**: do `exec` ao primeiro quadro com o terminal no ar (mediana).
- Máquina compartilhada: com carga alta os p99 oscilam; rode de novo.

Benchmark que piorar além da meta reprova (PLAN §6).
