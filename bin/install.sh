#!/usr/bin/env bash
# Instala (ou remove) o Exodus: binário em $PREFIX/bin; .desktop, metainfo e
# ícone em $PREFIX/share. Idempotente. Funciona no checkout (binário de
# target/release) e dentro do .tar.gz da release (binário ao lado).
#
# Uso: bin/install.sh [--uninstall] [--prefix DIR]
#      sudo bin/install.sh --prefix /usr/local     # padrão: ~/.local
set -euo pipefail

app=dev.exodus.Exodus
prefix=${PREFIX:-$HOME/.local}
uninstall=0
while (($#)); do
  case $1 in
    --uninstall) uninstall=1 ;;
    --prefix) prefix=${2:?--prefix pede um diretório}; shift ;;
    *) echo "uso: $0 [--uninstall] [--prefix DIR]" >&2; exit 2 ;;
  esac
  shift
done

here=$(cd "$(dirname "$0")" && pwd)
if [[ -d $here/assets/linux ]]; then root=$here; else root=$(dirname "$here"); fi
assets=$root/assets/linux
bin=${EXODUS_BIN:-$root/exodus}
[[ -x $bin ]] || bin=${CARGO_TARGET_DIR:-$root/target}/release/exodus

bindir=$prefix/bin
share=$prefix/share
icon=icons/hicolor/scalable/apps/$app.svg
# tudo que o install põe (o uninstall remove só isto)
files=(
  "$bindir/exodus"
  "$share/applications/$app.desktop"
  "$share/metainfo/$app.metainfo.xml"
  "$share/$icon"
)

refresh() {
  # Um icon-theme.cache que não conhece o ícone esconde ele (o GTK confia no
  # cache): com cache (mesmo de outro app, sem index.theme), refaz; sem
  # cache e sem index.theme, não cria, e o GTK lê a pasta direto.
  local hicolor=$share/icons/hicolor
  if command -v gtk-update-icon-cache >/dev/null &&
    [[ -f $hicolor/icon-theme.cache || -f $hicolor/index.theme ]]; then
    gtk-update-icon-cache -q -f -t "$hicolor" || true
  fi
  touch "$hicolor" 2>/dev/null || true
  if command -v update-desktop-database >/dev/null && [[ -d $share/applications ]]; then
    update-desktop-database -q "$share/applications" || true
  fi
}

if ((uninstall)); then
  rm -f "${files[@]}"
  refresh
  echo "removido de $prefix"
  exit 0
fi

[[ -x $bin ]] || {
  echo "binário não encontrado: compile com 'cargo build --release -p exodus-app'" >&2
  exit 1
}
mkdir -p "$bindir" "$share/applications" 2>/dev/null || {
  echo "sem permissão em $prefix (use sudo para prefixos do sistema)" >&2
  exit 1
}
install -m 0755 "$bin" "$bindir/exodus"
# Exec com caminho absoluto: ~/.local/bin nem sempre está no PATH da sessão
sed -e "s|^Exec=.*|Exec=\"$bindir/exodus\"|" -e "s|^TryExec=.*|TryExec=$bindir/exodus|" \
  "$assets/$app.desktop" >"$share/applications/$app.desktop.tmp"
chmod 0644 "$share/applications/$app.desktop.tmp"
mv -f "$share/applications/$app.desktop.tmp" "$share/applications/$app.desktop"
install -D -m 0644 "$assets/$app.metainfo.xml" "$share/metainfo/$app.metainfo.xml"
install -D -m 0644 "$assets/$icon" "$share/$icon"
refresh
echo "instalado em $prefix (binário: $bindir/exodus)"
