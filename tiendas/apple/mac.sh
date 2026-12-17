#!/bin/bash
# Mac App Store. Se ejecuta en un Mac. SIN PROBAR: se preparó desde Windows.
# Necesita: Xcode 26, Rust, «cargo install tauri-cli», el perfil en app/apple/tienda.provisionprofile
# y los dos certificados de tu cuenta: «Apple Distribution» y «3rd Party Mac Developer Installer».
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${APPLE_SIGNING_IDENTITY:?Escribe tu certificado: export APPLE_SIGNING_IDENTITY=\"Apple Distribution: Nombre (EQUIPO)\"}"
: "${INSTALADOR:?Escribe el otro certificado: export INSTALADOR=\"3rd Party Mac Developer Installer: Nombre (EQUIPO)\"}"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo run -q -p tiendas -- aplicar
(cd app && cargo tauri build --bundles app --target universal-apple-darwin --config tauri.appstore.conf.json)
destino=$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
app=$(ls -d "$destino"/universal-apple-darwin/release/bundle/macos/*.app | head -1)
codesign --verify --deep --strict --verbose=2 "$app"
mkdir -p tiendas/salida/apple
xcrun productbuild --sign "$INSTALADOR" --component "$app" /Applications tiendas/salida/apple/PDFlamingo.pkg
echo "Listo: tiendas/salida/apple/PDFlamingo.pkg. Súbelo con la aplicación Transporter."
