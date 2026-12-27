#!/usr/bin/env bash
# Próxima versão (semver) a partir dos Conventional Commits desde a última tag.
#   feat -> minor | fix, perf -> patch | tipo! ou footer "BREAKING CHANGE:" -> major
#   docs, chore, test, ci, refactor, style, build sozinhos: sem release
#
# Todos os commits desde a última tag entram (docs/chore/test/ci não lançam).
#
# Uso: bin/release.sh                      # mostra a versão e o changelog
#      bin/release.sh --publish            # CHANGELOG.md + tag vX.Y.Z + release (CI)
#      bin/release.sh --version v1.2.3     # força a versão (em vez da automática)
#      bin/release.sh --prerelease         # marca a release como pré-release
#
# Entrada "## vX.Y.Z — não lançada" no CHANGELOG.md (preparada à mão) vira o
# changelog e as notas dessa versão; publicar só põe a data nela.
set -euo pipefail
cd "$(dirname "$0")/.."

publish=0 forced="" pre=0
while (($#)); do
  case $1 in
    --publish) publish=1 ;;
    --version) forced=${2:?--version pede vX.Y.Z}; shift ;;
    --prerelease) pre=1 ;;
    *) echo "uso: $0 [--publish] [--version vX.Y.Z] [--prerelease]" >&2; exit 2 ;;
  esac
  shift
done
if [[ -n $forced && ! $forced =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "versão inválida: $forced (esperado vX.Y.Z)" >&2; exit 2
fi

# endereço dos commits no GitHub, tirado do remote (sem nada fixo aqui)
repo_url=$(git remote get-url origin 2>/dev/null | sed -E 's#^git@([^:]+):#https://\1/#; s#\.git$##' || true)

# Pré-releases (v1.0.0-alpha.1) não contam: a conta é a partir da última final.
last=$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' --exclude '*-*' 2>/dev/null || true)
range=${last:+$last..}HEAD
IFS=. read -r major minor patch <<<"${last#v}"
major=${major:-0} minor=${minor:-0} patch=${patch:-0}

declare -A section=([breaking]="" [feat]="" [fix]="" [perf]="" [other]="")
bump=0 # 0 nada, 1 patch, 2 minor, 3 major
re='^([a-z]+)(\([^)]*\))?(!)?: (.+)$'

while IFS=$'\x1f' read -r -d $'\x1e' hash subject body; do
  hash=${hash//$'\n'/}
  [[ -z $hash ]] && continue
  # o próprio commit do changelog não entra no changelog seguinte
  [[ $subject == "docs: atualiza changelog para "* ]] && continue
  [[ $subject == "chore(release): "* ]] && continue
  if [[ -n $repo_url ]]; then
    line="- ${subject} ([${hash:0:7}](${repo_url}/commit/${hash}))"
  else
    line="- ${subject} (${hash:0:7})"
  fi
  if [[ $subject =~ $re ]]; then
    type=${BASH_REMATCH[1]}
    # footer da spec: linha começando com "BREAKING CHANGE:", não a frase no meio
    if [[ -n ${BASH_REMATCH[3]} ]] || grep -qE '^BREAKING[ -]CHANGE: ' <<<"$body"; then
      section[breaking]+="$line"$'\n'
      bump=3
    fi
    case $type in
      feat) section[feat]+="$line"$'\n'; ((bump < 2)) && bump=2 ;;
      fix | perf) section[$type]+="$line"$'\n'; ((bump < 1)) && bump=1 ;;
      *) section[other]+="$line"$'\n' ;;
    esac
  else
    section[other]+="$line"$'\n'
  fi
done < <(git log --no-merges --format='%H%x1f%s%x1f%b%x1e' "$range")

if ((bump == 0)) && [[ -z $forced ]]; then
  echo "nada a lançar desde ${last:-o começo} (só docs/chore/test/ci/build/refactor)"
  exit 0
fi
case $bump in
  3) version="v$((major + 1)).0.0" ;;
  2) version="v${major}.$((minor + 1)).0" ;;
  *) version="v${major}.${minor}.$((patch + 1))" ;;
esac
version=${forced:-$version}

changes=$(mktemp) notes=$(mktemp)
trap 'rm -f "$changes" "$notes"' EXIT
# Entrada preparada à mão no CHANGELOG.md ("## vX.Y.Z — não lançada"):
# vira o changelog e as notas desta versão no lugar da lista de commits.
pending="## $version — não lançada"
prepared=""
if [[ -f CHANGELOG.md ]] && grep -qxF "$pending" CHANGELOG.md; then
  prepared=$(awk -v h="$pending" '$0 == h { on = 1; next } on && /^## / { exit } on' CHANGELOG.md)
fi
if [[ -n $prepared ]]; then
  printf '%s\n\n' "$(sed -e '/./,$!d' <<<"$prepared")" >"$changes"
else
{
  for key in breaking feat fix perf other; do
    [[ -z ${section[$key]} ]] && continue
    case $key in
      breaking) echo "### Breaking changes" ;;
      feat) echo "### Novidades" ;;
      fix) echo "### Correções" ;;
      perf) echo "### Performance" ;;
      other) echo "### Outros" ;;
    esac
    printf '%s\n' "${section[$key]}"
  done
} >"$changes"
fi
{
  cat "$changes"
  echo "### Download"
  echo
  echo "Linux x86_64 (Wayland/X11, Ubuntu 22.04+), cada um com \`.sha256\`. Requer um Rex Server."
  echo
  echo "| Formato | Instalar |"
  echo "| --- | --- |"
  echo "| \`exodus-$version-linux-amd64.deb\` | \`sudo apt install ./exodus-$version-linux-amd64.deb\` |"
  echo "| \`exodus-$version-linux-x86_64.tar.gz\` | \`tar xzf exodus-$version-linux-x86_64.tar.gz && exodus-$version-linux-x86_64/install.sh\` |"
  echo "| \`exodus-$version-linux-x86_64.AppImage\` | \`chmod +x exodus-$version-linux-x86_64.AppImage && ./exodus-$version-linux-x86_64.AppImage\` |"
  echo
  [[ -n $last ]] && echo "Desde ${last}."
} >"$notes"

echo "versão: ${last:-nenhuma} -> $version"
echo
cat "$notes"

((publish)) || exit 0
# CHANGELOG.md e versão das crates (Cargo.toml/lock): commit no master
# antes da tag, pra que a tag aponte pro código com a versão certa
branch=$(git rev-parse --abbrev-ref HEAD)
if [[ -n $prepared ]]; then
  # a entrada preparada só ganha a data
  awk -v h="$pending" -v d="## $version — $(date -u +%Y-%m-%d)" \
    '$0 == h { print d; next } { print }' CHANGELOG.md >CHANGELOG.md.new
else
  {
    echo "# Changelog"
    echo
    echo "## $version — $(date -u +%Y-%m-%d)"
    echo
    cat "$changes"
    if [[ -f CHANGELOG.md ]]; then tail -n +3 CHANGELOG.md; fi
  } >CHANGELOG.md.new
fi
mv CHANGELOG.md.new CHANGELOG.md
bin/set-version.sh "$version"
git add CHANGELOG.md Cargo.toml Cargo.lock
git commit -q -m "chore(release): $version"
git push origin "HEAD:$branch"
git tag -a "$version" -m "release $version"
git push origin "$version"
flags=()
((pre)) && flags+=(--prerelease)
gh release create "$version" --title "$version" --notes-file "$notes" --verify-tag "${flags[@]}"
echo "✅ release $version publicado"
# o CI usa a versão pra anexar os instaladores
if [[ -n ${GITHUB_OUTPUT:-} ]]; then echo "tag=$version" >>"$GITHUB_OUTPUT"; fi
