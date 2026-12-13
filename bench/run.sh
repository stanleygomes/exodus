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
created=$(env -u REX_BLOCK -u REX_SESSION rex -S "unix://$sock" --autostart=false \
  api call session.create '{"label":"bench","initial_windows":[{"layout":{"block":{"flavor":"com.superlogical.terminal.shell","options":{"shell":"/bin/sh"}}}}]}')
session=$(printf '%s' "$created" | grep -o '"session_id" *: *"[^"]*"' | head -n 1 | sed 's/.*"\([^"]*\)"$/\1/')

# Config e cache do client no temporário: o config.toml do usuário traz a
# lista de hosts (o app conectaria nos remotos dele e gravaria a lista do
# server isolado por cima). O pisca do cursor fica desligado: é o único
# timer permitido e acordaria a medida de CPU parado.
mkdir -p "$tmp/config/exodus" "$tmp/cache"
printf '[terminal]\ncursor_blink = false\n' > "$tmp/config/exodus/config.toml"
export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache"

# Estado do client sempre no temporário (nunca o do usuário). Um com uma
# aba de editor salva (M12): a abertura não pode ler o arquivo nem
# carregar o tree-sitter enquanto a aba não é focada.
mkdir -p "$tmp/xdg-plain" "$tmp/xdg-editor/exodus"
printf 'fn main() {}\n' > "$tmp/main.rs"
printf '{"version":1,"tabs":[{"id":"local:editor:1","host":"local","session":"%s","pos":1,"path":"%s","line":0}]}\n' \
  "$session" "$tmp/main.rs" > "$tmp/xdg-editor/exodus/editors.json"

echo "bench: bateria completa (a janela abre; ~1 min)..." >&2
table=$(XDG_STATE_HOME="$tmp/xdg-plain" EXODUS_BENCH=full EXODUS_BENCH_FONT="${EXODUS_BENCH_FONT:-9.5}" EXODUS_BENCH_DIR="$root/bench" EXODUS_BENCH_TMP="$tmp" \
  ${BENCH_WRAP:-} "$bin" --endpoint "unix://$sock")

# open_runs <XDG_STATE_HOME>: tempos (ms) de OPEN_RUNS aberturas.
open_runs() {
  runs=""
  n=0
  while [ "$n" -lt "$OPEN_RUNS" ]; do
    n=$((n + 1))
    t0=$(date +%s%N)
    out=$(XDG_STATE_HOME="$1" EXODUS_BENCH=open "$bin" --endpoint "unix://$sock")
    t1=${out#OPEN_EPOCH_NS }
    runs="$runs $(( (t1 - t0) / 1000000 ))"
  done
  echo "$runs"
}
median_of() { printf '%s\n' $1 | sort -n | sed -n "$(( (OPEN_RUNS + 1) / 2 ))p"; }
max_of() { printf '%s\n' $1 | sort -n | tail -n 1; }

echo "bench: abertura ($OPEN_RUNS vezes, sem e com aba de editor)..." >&2
opens=$(open_runs "$tmp/xdg-plain")
median=$(median_of "$opens")
max=$(max_of "$opens")
if [ "$median" -le 300 ]; then st=ok; else st="acima da meta"; fi
eopens=$(open_runs "$tmp/xdg-editor")
emedian=$(median_of "$eopens")
emax=$(max_of "$eopens")
if [ "$emedian" -le 300 ]; then est=ok; else est="acima da meta"; fi

# tamanho do binário release: como sai do cargo e sem símbolos (o pacote)
size_mb() { awk -v b="$(stat -c %s "$1")" 'BEGIN { printf "%.1f", b / 1048576 }'; }
stripped="$tmp/exodus-stripped"
strip -o "$stripped" "$bin"
cpu=$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | sed 's/^ //')
{
  echo "# Resultados do benchmark"
  echo
  echo "Gerado por \`make bench\` em $(date +%F), contra um rex server isolado."
  echo "CPU: $cpu ($(nproc) núcleos). Build release. Método e limites: bench/README.md."
  echo
  echo "$table"
  echo "| Abertura até o primeiro quadro com o terminal | mediana ${median} ms (máx ${max} ms; ${OPEN_RUNS} execuções:${opens}) | ≤ 300 ms | $st |"
  echo "| Idem, com uma aba de editor salva (M12) | mediana ${emedian} ms (máx ${emax} ms; ${OPEN_RUNS} execuções:${eopens}) | ≤ 300 ms | $est |"
  echo "| Binário release (sem símbolos, como no pacote) | $(size_mb "$stripped") MB ($(size_mb "$bin") MB antes do strip) | sem meta | sem meta |"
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
