#!/usr/bin/env bash
# Publie la version écrite dans Cargo.toml, si elle ne l'est pas déjà.
#   .github/publier.sh <dossier de l'installateur>
set -euo pipefail

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag="v$version"
[ "$(jq -r .version package.json)" = "$version" ] || { echo "Cargo.toml et package.json n'ont pas la même version." >&2; exit 1; }
if gh release view "$tag" >/dev/null 2>&1; then
  echo "$tag est déjà publiée."
  exit 0
fi

# Nouveautés de cette version, jusqu'au titre suivant.
notes=$(awk -v t="## $version" '$0 == t { on = 1; next } /^## / { on = 0 } on' NOUVEAUTES.md | sed '/./,$!d')
[ -n "$notes" ] || { echo "Aucune nouveauté écrite pour $version dans NOUVEAUTES.md." >&2; exit 1; }

# Toujours le même nom : le lien de téléchargement ne change jamais.
mkdir -p sortie
cp "$1"/*_"$version"_x64-setup.exe sortie/GoAway-installateur.exe

signature=$(cat "$1"/*_"$version"_x64-setup.exe.sig 2>/dev/null || true)
if [ -n "$signature" ]; then
  jq -n --arg version "$version" --arg notes "$notes" --arg signature "$signature" --arg date "$(date -u +%FT%TZ)" \
    --arg url "https://github.com/$GITHUB_REPOSITORY/releases/download/$tag/GoAway-installateur.exe" \
    '{version: $version, notes: $notes, pub_date: $date, platforms: {"windows-x86_64": {signature: $signature, url: $url}}}' > sortie/latest.json
else
  echo "::warning::Pas de clé de signature : cette version ne sera pas proposée aux GoAway déjà installés."
fi

gh release create "$tag" sortie/* --target "$GITHUB_SHA" --title "GoAway $version" --notes "$notes" --latest
