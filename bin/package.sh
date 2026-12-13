#!/usr/bin/env bash
# Gera build/dist/exodus-<versão>-linux-x86_64.tar.gz (+ .sha256) a partir do
# código no checkout atual. A versão do binário vem da tag, sem commit: o
# Cargo.toml só é ajustado na cópia de trabalho do CI.
#
# Uso: bin/package.sh v1.2.3
set -euo pipefail
cd "$(dirname "$0")/.."

tag=${1:?uso: $0 vX.Y.Z}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || {
  echo "versão inválida: $tag" >&2
  exit 2
}
version=${tag#v}

sed -i -E "/^\[workspace\.package\]/,/^\[/ s/^version = \".*\"/version = \"$version\"/" Cargo.toml
cargo build --release --locked -p exodus-app

name="exodus-$tag-linux-x86_64"
stage="build/$name"
rm -rf "$stage" build/dist
mkdir -p "$stage" build/dist
install -m 0755 target/release/exodus "$stage/exodus"
cp LICENSE README.md "$stage/"
# .desktop e ícone entram quando existirem (M9 / logo)
[[ -d assets/linux ]] && cp -r assets/linux/. "$stage/"

tar -C build -czf "build/dist/$name.tar.gz" "$name"
(cd build/dist && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
echo "✅ build/dist/$name.tar.gz"
