#!/bin/sh
# Pubblica una release di Luci3D su GitHub (da Windows, con Git Bash, gh e Python).
#
#   ./pubblica-release.sh
#
# La versione viene da Cargo.toml:
#   0.1.3          -> release stabile: la ricevono tutti con l'aggiornamento automatico
#   0.1.3-beta.1   -> pre-release (beta): solo chi ha spuntato "Ricevi anche le versioni beta"
#
# Prima di lanciarlo:
#   1. versione in Cargo.toml, commit e push su main (lo script controlla che sia tutto pushato);
#   2. note della versione in note-release/v<versione>.md (testo in italiano, si vede nella
#      finestra "Aggiornamento disponibile").
# Lo script: test, compilazione Windows, zip Windows, attende la build Mac di GitHub Actions per
# lo stesso commit, scarica l'app Mac e crea la release con i due zip.
set -e
cd "$(dirname "$0")"

V=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
TAG="v$V"
NOTE="note-release/$TAG.md"
case "$V" in *-*) BETA=1 ;; *) BETA=0 ;; esac
REPO=matteo80/luci3d

[ -f "$NOTE" ] || { echo "Mancano le note: $NOTE"; exit 1; }
if gh release view "$TAG" -R "$REPO" >/dev/null 2>&1; then echo "La release $TAG esiste già"; exit 1; fi
git diff --quiet && git diff --cached --quiet || { echo "Ci sono modifiche non salvate: fai commit"; exit 1; }
git fetch -q origin main
SHA=$(git rev-parse HEAD)
[ "$SHA" = "$(git rev-parse origin/main)" ] || { echo "HEAD non è su origin/main: fai push"; exit 1; }
echo "== Luci3D $V ($([ $BETA = 1 ] && echo beta || echo stabile)), commit ${SHA%"${SHA#???????}"}"

echo "== Test e compilazione Windows"
cargo test --release -q
cargo build --release -q

echo "== Zip Windows"
TMP=$(mktemp -d)
mkdir -p "$TMP/Luci3D" dist
cp target/release/luci3d.exe "$TMP/Luci3D/"
cp packaging/LEGGIMI-WINDOWS.txt "$TMP/Luci3D/LEGGIMI.txt"
cp -r guida esempi firmware fixtures "$TMP/Luci3D/"
mkdir -p "$TMP/Luci3D/licenze" && cp assets/fonts/Inter-LICENSE.txt "$TMP/Luci3D/licenze/"
WIN="dist/Luci3D-$TAG-windows.zip"
rm -f "$WIN"
python -I - "$TMP" "$WIN" <<'PY'
import os, sys, zipfile
src, out = sys.argv[1], os.path.abspath(sys.argv[2])
os.chdir(src)
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for r, _, fs in os.walk("Luci3D"):
        for f in fs:
            p = os.path.join(r, f)
            z.write(p, p.replace(os.sep, "/"))
PY
ls -l "$WIN"

echo "== Build Mac su GitHub Actions"
RUN=""
for _ in $(seq 1 30); do
  RUN=$(gh run list -R "$REPO" -w "App per Mac" -L 20 --json databaseId,headSha -q ".[] | select(.headSha==\"$SHA\") | .databaseId" | head -1)
  [ -n "$RUN" ] && break
  sleep 10
done
[ -n "$RUN" ] || { echo "Nessuna build Mac per questo commit"; exit 1; }
gh run watch "$RUN" -R "$REPO" --exit-status >/dev/null || { echo "Build Mac fallita: gh run view $RUN -R $REPO --log-failed"; exit 1; }
AID=$(gh api "repos/$REPO/actions/runs/$RUN/artifacts" -q '.artifacts[0].id')
MAC="dist/Luci3D-$TAG-mac.zip"
for _ in 1 2 3; do
  curl -sSL -H "Authorization: Bearer $(gh auth token)" -o "$TMP/art.zip" "https://api.github.com/repos/$REPO/actions/artifacts/$AID/zip" && break
  sleep 5
done
unzip -oq "$TMP/art.zip" -d "$TMP/mac"
cp "$TMP/mac/Luci3D-$TAG-mac.zip" "$MAC"
ls -l "$MAC"

echo "== Release su GitHub"
PRE=""
[ $BETA = 1 ] && PRE="--prerelease"
gh release create "$TAG" -R "$REPO" --target "$SHA" --title "Luci3D $V" --notes-file "$NOTE" $PRE "$MAC" "$WIN"
rm -rf "$TMP"
echo "Pubblicata: https://github.com/$REPO/releases/tag/$TAG"
