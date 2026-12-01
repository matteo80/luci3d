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
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Luci3D</string>
  <key>CFBundleDisplayName</key><string>Luci3D</string>
  <key>CFBundleIdentifier</key><string>it.luci3d.app</string>
  <key>CFBundleExecutable</key><string>luci3d</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.1</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>10.15</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

echo ""
echo "Fatto: $(pwd)/$APP"
echo "Aprila con doppio clic (o trascinala in Applicazioni)."
echo "Esempio da provare: menu File > Apri… > esempi/demo.luci3d"
