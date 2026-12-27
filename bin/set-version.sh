#!/usr/bin/env bash
# Põe a versão X.Y.Z em todas as crates do workspace: [workspace.package],
# as dependências internas (=X.Y.Z, que o crates.io exige) e o Cargo.lock.
# Só texto, sem cargo: o job de release não instala o toolchain.
#
# Uso: bin/set-version.sh 1.2.3   (ou v1.2.3)
set -euo pipefail
cd "$(dirname "$0")/.."

version=${1:?uso: $0 X.Y.Z}
version=${version#v}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || {
  echo "versão inválida: $version" >&2
  exit 2
}

sed -i -E \
  -e "/^\[workspace\.package\]/,/^\[/ s/^version = \".*\"/version = \"$version\"/" \
  -e "s/^(exodus-[a-z]+ = \{ path = \"[^\"]+\", version = )\"=[^\"]*\"/\1\"=$version\"/" \
  Cargo.toml
# no lock, a linha version logo depois de name = "exodus-*"
awk -v v="$version" '
  /^name = "exodus-[a-z]+"$/ { own = 1; print; next }
  own && /^version = / { print "version = \"" v "\""; own = 0; next }
  { own = 0; print }
' Cargo.lock >Cargo.lock.new
mv Cargo.lock.new Cargo.lock

n=$(grep -c "\"=$version\"" Cargo.toml || true)
if [[ $n != 4 ]] || ! grep -qx "version = \"$version\"" Cargo.toml; then
  echo "Cargo.toml não ficou na versão $version" >&2
  exit 1
fi
echo "versão das crates: $version"
