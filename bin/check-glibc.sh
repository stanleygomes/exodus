#!/usr/bin/env bash
# Falha se o binário exigir símbolo GLIBC_ mais novo que o alvo mínimo
# (Ubuntu 22.04 = glibc 2.35, docs/PLAN.md §7.6).
#
# Uso: bin/check-glibc.sh <binário> [versão máxima, padrão 2.35]
set -euo pipefail

bin=${1:?uso: $0 <binário> [2.35]}
max=${2:-2.35}
[[ -f $bin ]] || { echo "glibc: $bin não existe" >&2; exit 2; }
syms=$(objdump -T "$bin" 2>/dev/null) || { echo "glibc: $bin não é dinâmico, ok"; exit 0; }
found=$(grep -o 'GLIBC_[0-9][0-9.]*' <<<"$syms" | sed 's/GLIBC_//' | sort -uV | tail -n1 || true)
[[ -n $found ]] || { echo "glibc: nenhum símbolo GLIBC_ em $bin"; exit 0; }
if [[ $(printf '%s\n%s\n' "$found" "$max" | sort -V | tail -n1) != "$max" ]]; then
  echo "glibc: $bin exige GLIBC_$found (máximo $max). Símbolos acima:" >&2
  grep -E 'GLIBC_[0-9]' <<<"$syms" | awk -v m="$max" '{
    v = $0; sub(/.*GLIBC_/, "", v); sub(/\).*/, "", v)
    split(v, a, "."); split(m, b, ".")
    if (a[1] > b[1] || (a[1] == b[1] && a[2] + 0 > b[2] + 0)) print "  " $NF " GLIBC_" v
  }' >&2
  exit 1
fi
echo "glibc: ok (máximo exigido GLIBC_$found ≤ $max)"
