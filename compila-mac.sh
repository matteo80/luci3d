#!/bin/sh
# Compila Luci3D sul Mac senza scaricare librerie (usa vendor.tar.gz) e crea Luci3D.app.
# Una volta sola prima: strumenti Xcode e Rust (vedi LEGGIMI-MAC.txt).
set -e
cd "$(dirname "$0")"

if ! command -v cargo >/dev/null 2>&1; then
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust non trovato: segui il punto 2 di LEGGIMI-MAC.txt"; exit 1
fi
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Strumenti Xcode non trovati: esegui  xcode-select --install  e riprova"; exit 1
fi

[ -d vendor ] || { echo "Estraggo le librerie…"; tar -xzf vendor.tar.gz; }

echo "Compilazione (la prima volta 10-30 minuti)…"
export MACOSX_DEPLOYMENT_TARGET=10.15
# LTO "thin": compilazione molto più rapida su un portatile dual-core, programma quasi identico
cargo build --release --offline \
  --config 'source.crates-io.replace-with="vendored-sources"' \
  --config 'source.vendored-sources.directory="vendor"' \
  --config 'profile.release.lto="thin"' \
  --config 'profile.release.codegen-units=16'

echo "Creo Luci3D.app…"
APP="Luci3D.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/luci3d "$APP/Contents/MacOS/luci3d"
cp -R fixtures "$APP/Contents/Resources/fixtures"
cp -R guida "$APP/Contents/Resources/guida"
cp assets/fonts/Inter-LICENSE.txt "$APP/Contents/Resources/"
cp packaging/Info.plist "$APP/Contents/Info.plist"
# Versione presa da Cargo.toml (unica fonte)
V=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${V%%-*}" "$APP/Contents/Info.plist"
# Icona: Luci3D.icns dalle PNG di packaging/icona
ICONSET=$(mktemp -d)/Luci3D.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/icona/icon-1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d packaging/icona/icon-1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Luci3D.icns"

echo ""
echo "Fatto: $(pwd)/$APP"
echo "Aprila con doppio clic (o trascinala in Applicazioni)."
echo "Esempio da provare: menu File > Apri… > esempi/demo.luci3d"
