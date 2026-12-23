#!/bin/sh
# Abre o Exodus num rex server isolado e descartável (socket e estado em
# pasta temporária, morre junto). Nunca toca o Rex do dono nem o config dele.
#   scripts/run-isolated.sh [--release] [args do exodus...]
# EXODUS_SHELL troca o shell da sessão (padrão: /bin/sh).
set -eu

profile=""
if [ "${1:-}" = "--release" ]; then
  profile="--release"
  shift
fi

dir=$(mktemp -d /tmp/exodus-run-XXXXXX)
sock="$dir/rex.sock"
mkdir -p "$dir/state"
: > "$dir/init.lua"

env -u REX_BLOCK -u REX_SESSION rex server run --listen "unix://$sock" \
  --state-dir "$dir/state" --config "$dir/init.lua" \
  --restore=false --exit-empty > "$dir/server.log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null; rm -rf "$dir"' EXIT INT TERM

i=0
while [ ! -S "$sock" ]; do
  i=$((i + 1))
  if [ "$i" -gt 100 ]; then
    cat "$dir/server.log" >&2
    exit 1
  fi
  sleep 0.05
done

shell=${EXODUS_SHELL:-/bin/sh}
env -u REX_BLOCK -u REX_SESSION rex -S "unix://$sock" --autostart=false \
  api call session.create "{\"label\":\"isolado\",\"initial_windows\":[{\"layout\":{\"block\":{\"flavor\":\"com.superlogical.terminal.shell\",\"options\":{\"shell\":\"$shell\"}}}}]}" \
  > /dev/null

# Config, estado e cache do client também descartáveis: o config.toml real
# traz a lista de hosts (conectaria nos remotos e gravaria a lista do
# server isolado por cima da sua).
mkdir -p "$dir/config" "$dir/xdg-state" "$dir/cache"
# Os ajustes do desktop (dconf) vão copiados: sem eles o gsettings responde
# o padrão do GNOME (ex.: button-layout só com o fechar).
dconf="${XDG_CONFIG_HOME:-$HOME/.config}/dconf/user"
if [ -f "$dconf" ]; then
  mkdir -p "$dir/config/dconf"
  cp "$dconf" "$dir/config/dconf/user"
fi
export XDG_CONFIG_HOME="$dir/config" XDG_STATE_HOME="$dir/xdg-state" XDG_CACHE_HOME="$dir/cache"

# shellcheck disable=SC2086
cargo run $profile -p exodus-app --bin exodus -- --endpoint "unix://$sock" "$@"
