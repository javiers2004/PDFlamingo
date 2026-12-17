#!/bin/bash
# App Store de iPhone y iPad. Se ejecuta en un Mac. SIN PROBAR: se preparó desde Windows.
# Necesita: Xcode 26 con tu cuenta, Rust, «cargo install tauri-cli», Homebrew y xcodegen (brew install xcodegen cocoapods).
set -euo pipefail
cd "$(dirname "$0")/../.."
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo run -q -p tiendas -- aplicar
export APPLE_DEVELOPMENT_TEAM="${APPLE_DEVELOPMENT_TEAM:-$(sed -n 's/^equipo = "\([^"]*\)".*/\1/p' tiendas/datos.toml)}"
[ -n "$APPLE_DEVELOPMENT_TEAM" ] || { echo "Falta [apple] equipo en tiendas/datos.toml"; exit 1; }
[ -d app/gen/apple ] || (cd app && cargo tauri ios init)
# Los iconos y la declaración de privacidad entran en el proyecto de Xcode.
cargo run -q -p tiendas -- aplicar
cp app/apple/PrivacyInfo.xcprivacy app/gen/apple/pdflamingo_iOS/
(cd app/gen/apple && xcodegen generate)
if [ "${1:-}" = simulador ]; then cd app && exec cargo tauri ios dev; fi
(cd app && cargo tauri ios build --export-method app-store-connect)
mkdir -p tiendas/salida/apple
find app/gen/apple/build -name '*.ipa' -exec cp {} tiendas/salida/apple/ \;
echo "Listo: tiendas/salida/apple. Sube el .ipa con la aplicación Transporter."
