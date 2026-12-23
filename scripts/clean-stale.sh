#!/usr/bin/env bash
# Apaga do perfil dev o que o cargo não usa mais.
#
# Com o layout novo do build-dir, cada recompilação com hash novo deixa
# um target/debug/build/<crate>/<hash>/ (o binário de teste do app tem
# centenas de MB) e o cargo nunca apaga o velho: o disco enche.
#
# Como saber o que é velho: o cargo diz, em JSON, os artefatos atuais do
# que o dia a dia compila (o mesmo do `make check` e do `make
# run-isolated`). Fica a pasta de unidade que aparece ali; o resto sai.
# Unidade mexida depois que o script começou (outra sessão compilando ao
# mesmo tempo) fica. Em incremental/ sai o que ninguém tocou em 7 dias.
#
# Apagar demais não quebra nada: no máximo o cargo recompila.
set -euo pipefail
cd "$(dirname "$0")/.."

build_dir=$(cargo metadata --format-version 1 --no-deps |
	grep -oE '"build_directory":"[^"]*"' | cut -d'"' -f4)
debug="$build_dir/debug"
[ -d "$debug/build" ] || { echo "nada para limpar em $debug"; exit 0; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
touch "$work/stamp"
sleep 1 # mtime com resolução de segundo: o que vier depois é mais novo

echo "perguntando ao cargo o que está em uso (pode compilar)..."
for cmd in "clippy --workspace --all-targets" \
	"test --workspace --no-run" \
	"build -p exodus-app --bin exodus"; do
	# shellcheck disable=SC2086 # cmd separa em palavras de propósito
	cargo $cmd --locked --message-format=json 2>/dev/null |
		grep -oE '"/[^"]*"' | tr -d '"' >>"$work/paths"
done

# Pasta da unidade de cada caminho; arquivo copiado para target/debug/
# (o binário exodus) é hardlink do que está dentro da unidade.
keep="$work/keep"
while read -r p; do
	case "$p" in
	"$debug"/build/*/*)
		rel=${p#"$debug"/build/}
		crate=${rel%%/*}
		rest=${rel#*/}
		echo "$debug/build/$crate/${rest%%/*}"
		;;
	"$debug"/*)
		if [ -f "$p" ]; then
			find "$debug/build" -samefile "$p" -printf '%h\n' | sed 's|/out$||'
		fi
		;;
	esac
done <"$work/paths" | sort -u >"$keep"

if [ "$(wc -l <"$keep")" -lt 10 ]; then
	echo "o cargo listou quase nada; não apago nada" >&2
	exit 1
fi

before=$(du -s "$debug" | cut -f1)
gone=0
for d in "$debug"/build/*/*/; do
	d=${d%/}
	grep -qxF "$d" "$keep" && continue
	[ -n "$(find "$d" -newer "$work/stamp" -print -quit)" ] && continue
	rm -rf "$d"
	gone=$((gone + 1))
done
old_inc=$(find "$debug/incremental" -mindepth 1 -maxdepth 1 -type d -mtime +7 2>/dev/null)
[ -n "$old_inc" ] && echo "$old_inc" | xargs rm -rf
after=$(du -s "$debug" | cut -f1)
echo "$gone unidades velhas apagadas, $(((before - after) / 1024)) MB livres"
