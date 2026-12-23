#!/usr/bin/env bash
# Instalador de um comando (README): baixa o .tar.gz da última release,
# confere o sha256 e roda o install.sh dele (padrão ~/.local, sem sudo).
# Antes, confere se o Rex está instalado e se o servidor está no ar.
#
#   curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash
#   ... | bash -s -- --uninstall
#
# Env: EXODUS_VERSION (tag, padrão: a última), EXODUS_PREFIX (padrão ~/.local),
#      EXODUS_SKIP_REX_CHECK=1, EXODUS_BASE_URL (testes: pasta com os downloads),
#      EXODUS_SKIP_ATTESTATION=1 (não confere a origem do pacote),
#      EXODUS_FROM_APP=1 (o Atualizar do app: sem o aviso de PATH, que lá é o
#      do serviço do Rex, não o do shell da pessoa).
set -euo pipefail

repo=https://github.com/stanleygomes/exodus
prefix=${EXODUS_PREFIX:-$HOME/.local}

say() { printf '%s\n' "$*"; }
warn() { printf '! %s\n' "$*" >&2; }
die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

if [[ ${1:-} == --uninstall ]]; then
  rm -f "$prefix/bin/exodus" "$prefix/share/applications/dev.exodus.Exodus.desktop" \
    "$prefix/share/metainfo/dev.exodus.Exodus.metainfo.xml" \
    "$prefix/share/icons/hicolor/scalable/apps/dev.exodus.Exodus.svg"
  say "Exodus removed from $prefix (your config in ~/.config/exodus was kept)"
  exit 0
fi

# --- sistema ---
[[ $(uname -s) == Linux ]] || die "Exodus runs on Linux only"
[[ $(uname -m) == x86_64 ]] || die "only x86_64 builds are published ($(uname -m) found)"
for tool in curl tar sha256sum; do
  command -v "$tool" >/dev/null || die "'$tool' is required"
done
glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}')
if [[ -n $glibc ]] && [[ $(printf '%s\n2.35\n' "$glibc" | sort -V | head -1) != 2.35 ]]; then
  die "glibc $glibc is too old: Exodus needs 2.35+ (Ubuntu 22.04 or newer)"
fi

# --- Rex: o Exodus é um cliente dele, não roda terminal sozinho ---
rex_ok=1
if [[ -z ${EXODUS_SKIP_REX_CHECK:-} ]]; then
  if ! command -v rex >/dev/null; then
    die "Rex not found. Exodus is a client for Rex Server: install Rex first,
       then run this again (EXODUS_SKIP_REX_CHECK=1 skips this check)"
  fi
  # só olha o socket padrão do servidor, sem falar com ele
  sock=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/rex/server.sock
  [[ -S $sock ]] || rex_ok=0
fi

# --- download ---
if [[ -n ${EXODUS_BASE_URL:-} ]]; then
  base=$EXODUS_BASE_URL
  tag=${EXODUS_VERSION:?EXODUS_BASE_URL needs EXODUS_VERSION}
else
  tag=${EXODUS_VERSION:-}
  if [[ -z $tag ]]; then
    # o redirect de /releases/latest diz a tag, sem a API (sem limite de taxa)
    latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$repo/releases/latest") ||
      die "could not reach GitHub"
    tag=${latest##*/}
    [[ $tag == v* ]] || die "no Exodus release published yet"
  fi
  base=$repo/releases/download/$tag
fi
name=exodus-$tag-linux-x86_64

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
say "Downloading Exodus $tag…"
if ! curl -fsSL --proto '=https,file' -o "$tmp/$name.tar.gz" "$base/$name.tar.gz"; then
  # A release sai antes dos pacotes: o workflow anexa uns minutos depois.
  if [[ -z ${EXODUS_BASE_URL:-} ]] && curl -fsSLI -o /dev/null "$repo/releases/tag/$tag"; then
    die "$tag exists but its packages are still being built: try again in a few minutes"
  fi
  die "download failed: $base/$name.tar.gz (is $tag a release? exodus update --list)"
fi
curl -fsSL --proto '=https,file' -o "$tmp/$name.tar.gz.sha256" "$base/$name.tar.gz.sha256" ||
  die "checksum download failed"
(cd "$tmp" && sha256sum -c --quiet "$name.tar.gz.sha256") || die "checksum mismatch"

# --- origem: o pacote saiu do Actions deste repositório? ---
# O sha256 vem do mesmo lugar que o pacote: só pega download corrompido. A
# atestação é assinada pelo GitHub e diz de qual workflow o pacote saiu.
# Só as versões depois desta têm atestação; e conferir pede o `gh` logado
# (sem ele, segue só com o sha256).
attested_after=v1.2.0
newer_than() { [[ $1 != "$2" && $(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -1) == "$1" ]]; }
if [[ -z ${EXODUS_BASE_URL:-} && -z ${EXODUS_SKIP_ATTESTATION:-} ]] &&
  newer_than "$tag" "$attested_after" &&
  command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
  gh attestation verify "$tmp/$name.tar.gz" --repo stanleygomes/exodus \
    --signer-workflow stanleygomes/exodus/.github/workflows/package.yml >/dev/null 2>&1 ||
    die "could not verify that this download was built by the Exodus repository
       (gh attestation verify failed). Not installing it.
       EXODUS_SKIP_ATTESTATION=1 skips this check"
fi
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"

# --- instala ---
"$tmp/$name/install.sh" --prefix "$prefix" >/dev/null
say "Exodus $tag installed in $prefix/bin/exodus"
if [[ -z ${EXODUS_FROM_APP:-} && ":$PATH:" != *":$prefix/bin:"* ]]; then
  warn "$prefix/bin is not in your PATH: open it from the app menu, or add it to PATH"
fi
if ((!rex_ok)); then
  say "Rex server not running: Exodus starts one on first launch ('rex server install' keeps it up from boot)"
fi
say "Open \"Exodus\" from the app menu, or run: exodus"
