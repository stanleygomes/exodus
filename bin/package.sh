#!/usr/bin/env bash
# Gera em build/dist/ os três downloads da release, cada um com .sha256:
#   exodus-<tag>-linux-x86_64.tar.gz   binário + install.sh + assets/linux/ + licenses/
#   exodus-<tag>-linux-amd64.deb       cargo-deb ([package.metadata.deb])
#   exodus-<tag>-linux-x86_64.AppImage appimagetool, sem libs do sistema
# A versão do binário vem da tag, sem commit: o Cargo.toml só é ajustado na
# cópia de trabalho do CI.
#
# Uso: bin/package.sh v1.2.3
# Env: SKIP_BUILD=1 (usa o binário que já existe), GLIBC_MAX (padrão 2.35),
#      FORMATS="tar deb appimage", APPIMAGETOOL, APPIMAGE_RUNTIME (arquivo).
set -euo pipefail
cd "$(dirname "$0")/.."

tag=${1:?uso: $0 vX.Y.Z}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || {
  echo "versão inválida: $tag" >&2
  exit 2
}
version=${tag#v}
formats=${FORMATS:-tar deb appimage}
app=dev.exodus.Exodus
target=${CARGO_TARGET_DIR:-target}

if [[ -z ${SKIP_BUILD:-} ]]; then
  sed -i -E "/^\[workspace\.package\]/,/^\[/ s/^version = \".*\"/version = \"$version\"/" Cargo.toml
  # só as crates do workspace mudam de versão no lock (sem isso, --locked falha)
  cargo update --workspace
  # o Sobre mostra o commit (sem ele, "desenvolvimento")
  EXODUS_COMMIT=$(git rev-parse --short HEAD) cargo build --release --locked -p exodus-app
fi
# alvo mínimo: Ubuntu 22.04 (glibc 2.35), docs/PLAN.md §7.6
bin/check-glibc.sh "$target/release/exodus" "${GLIBC_MAX:-2.35}"

rm -rf build/dist build/stage
mkdir -p build/dist build/stage
bin=build/stage/exodus
install -m 0755 "$target/release/exodus" "$bin"
strip "$bin"

# licenses <pasta>: atribuição do que vai embutido no binário (ícones CC-BY e MIT, Inter OFL)
licenses() {
  install -D -m 0644 crates/exodus-app/assets/simple-icons/LICENSE.md "$1/simple-icons.md"
  install -D -m 0644 crates/exodus-app/assets/devicon/LICENSE.md "$1/devicon.md"
  install -D -m 0644 crates/exodus-app/assets/fonts/inter/LICENSE.txt "$1/inter.txt"
}

tarball() {
  local name="exodus-$tag-linux-x86_64" dir="build/stage/exodus-$tag-linux-x86_64"
  mkdir -p "$dir/assets"
  install -m 0755 "$bin" "$dir/exodus"
  install -m 0755 bin/install.sh "$dir/install.sh"
  cp -r assets/linux "$dir/assets/"
  cp LICENSE README.md "$dir/"
  licenses "$dir/licenses"
  tar --owner=0 --group=0 --numeric-owner -C build/stage -czf "build/dist/$name.tar.gz" "$name"
}

deb() {
  # Pré-release no Debian é com "~" (1.0.0~alpha.1 vem antes da 1.0.0);
  # com "-" o apt a poria depois da versão final.
  local deb_version=${version/-/\~}
  cargo deb -p exodus-app --no-build --locked --deb-version "$deb_version" \
    --output "build/dist/exodus-$tag-linux-amd64.deb"
}

appimage() {
  local dir=build/stage/AppDir icon=icons/hicolor/scalable/apps/$app.svg
  local tool=${APPIMAGETOOL:-appimagetool} runtime=()
  [[ -n ${APPIMAGE_RUNTIME:-} ]] && runtime=(--runtime-file "$APPIMAGE_RUNTIME")
  install -D -m 0755 "$bin" "$dir/usr/bin/exodus"
  install -D -m 0644 assets/linux/$app.desktop "$dir/usr/share/applications/$app.desktop"
  # o appimagetool só procura o nome antigo (.appdata.xml) para validar
  install -D -m 0644 assets/linux/$app.metainfo.xml "$dir/usr/share/metainfo/$app.appdata.xml"
  install -D -m 0644 "assets/linux/$icon" "$dir/usr/share/$icon"
  licenses "$dir/usr/share/doc/exodus/licenses"
  cp LICENSE "$dir/usr/share/doc/exodus/"
  cp "$dir/usr/share/applications/$app.desktop" "$dir/"
  cp "$dir/usr/share/$icon" "$dir/$app.svg"
  ln -s "$app.svg" "$dir/.DirIcon"
  ln -s usr/bin/exodus "$dir/AppRun"
  # sem FUSE no runner: o appimagetool (ele mesmo um AppImage) roda extraído
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tool" "${runtime[@]}" \
    "$dir" "build/dist/exodus-$tag-linux-x86_64.AppImage"
}

for f in $formats; do
  case $f in
    tar) tarball ;;
    deb) deb ;;
    appimage) appimage ;;
    *) echo "formato desconhecido: $f" >&2; exit 2 ;;
  esac
done
(cd build/dist && for f in exodus-*; do sha256sum "$f" >"$f.sha256"; done)
ls -1 build/dist
