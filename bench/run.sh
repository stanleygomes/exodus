#!/bin/sh
# make bench: números × metas (PLAN §6), só contra um rex server isolado.
# Grava bench/RESULTS.md. A janela abre na sessão gráfica atual; precisa de
# `rex` no PATH, awk e uma sessão Wayland/X.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d /tmp/exodus-bench-XXXXXX)
sock="$tmp/rex.sock"
mkdir -p "$tmp/state"
: > "$tmp/init.lua"
OPEN_RUNS=${OPEN_RUNS:-5}

cd "$root"
echo "bench: compilando (release)..." >&2
cargo build --release -p exodus-app --bin exodus >&2
target=${CARGO_TARGET_DIR:-$root/target}
bin="$target/release/exodus"

echo "bench: vazão do feed (exodus-term)..." >&2
feed=$(cargo test -p exodus-term --release --test bench -- --ignored \
  --nocapture 2>&1 | grep -E '^(feed|grade 300x80):' || true)

env -u REX_BLOCK -u REX_SESSION rex server run --listen "unix://$sock" \
  --state-dir "$tmp/state" --config "$tmp/init.lua" \
  --restore=false --exit-empty > "$tmp/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null; rm -rf "$tmp"' EXIT INT TERM
i=0
while [ ! -S "$sock" ]; do
  i=$((i + 1))
  if [ "$i" -gt 100 ]; then cat "$tmp/server.log" >&2; exit 1; fi
  sleep 0.05
done
env -u REX_BLOCK -u REX_SESSION rex -S "unix://$sock" --autostart=false \
  api call session.create '{"label":"bench","initial_windows":[{"layout":{"block":{"flavor":"com.superlogical.terminal.shell","options":{"shell":"/bin/sh"}}}}]}' \
  > /dev/null

echo "bench: bateria completa (a janela abre; ~1 min)..." >&2
table=$(EXODUS_BENCH=full EXODUS_BENCH_FONT="${EXODUS_BENCH_FONT:-9.5}" EXODUS_BENCH_DIR="$root/bench" EXODUS_BENCH_TMP="$tmp" \
  ${BENCH_WRAP:-} "$bin" --endpoint "unix://$sock")

echo "bench: abertura ($OPEN_RUNS vezes)..." >&2
opens=""
n=0
while [ "$n" -lt "$OPEN_RUNS" ]; do
  n=$((n + 1))
  t0=$(date +%s%N)
  out=$(EXODUS_BENCH=open "$bin" --endpoint "unix://$sock")
  t1=${out#OPEN_EPOCH_NS }
  opens="$opens $(( (t1 - t0) / 1000000 ))"
done
median=$(printf '%s\n' $opens | sort -n | sed -n "$(( (OPEN_RUNS + 1) / 2 ))p")
max=$(printf '%s\n' $opens | sort -n | tail -n 1)
if [ "$median" -le 300 ]; then st=ok; else st="acima da meta"; fi

cpu=$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | sed 's/^ //')
{
  echo "# Resultados do benchmark (M4)"
  echo
  echo "Gerado por \`make bench\` em $(date +%F), contra um rex server isolado."
  echo "CPU: $cpu ($(nproc) núcleos). Build release. Método e limites: bench/README.md."
  echo
  echo "$table"
  echo "| Abertura até o primeiro quadro com o terminal | mediana ${median} ms (máx ${max} ms; ${OPEN_RUNS} execuções:${opens}) | ≤ 300 ms | $st |"
  echo
  echo "## Vazão do feed (exodus-term, 300x80, sem rede nem GPU)"
  echo
  echo '```'
  echo "$feed"
  echo '```'
  echo "Meta: \"não pior que Ghostty\" (sem referência instalada aqui: sem meta)."
  if [ -f bench/BASELINE.md ]; then
    echo
    cat bench/BASELINE.md
  fi
} > bench/RESULTS.md
cat bench/RESULTS.md
