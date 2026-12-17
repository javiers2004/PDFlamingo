#!/bin/bash
# Lo que ocurre dentro del contenedor. El proyecto está en /proyecto, solo para leer.
set -euo pipefail
rm -rf /compilacion/target/release/bundle /compilacion/codigo
export CARGO_TARGET_DIR=/compilacion/target APPIMAGE_EXTRACT_AND_RUN=1
mkdir -p /compilacion/codigo
cd /proyecto
tar c --exclude=tiendas/salida --exclude=tiendas/capturas --exclude=app/gen --exclude=programa --exclude=.cargo . | tar x -C /compilacion/codigo
cd /compilacion/codigo
cp "recursos/pdfium/linux/$PDFIUM/libpdfium.so" app/linux/libpdfium.so
# En una carpeta de Windows los permisos no son los de Linux, y acabarían dentro de los paquetes.
find . -type f -exec chmod 644 {} +
find . -type d -exec chmod 755 {} +
cargo build --release -p pdflamingo-cli
(cd app && cargo tauri build)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p /salida/linux
arq=$(dpkg --print-architecture)
cp "$CARGO_TARGET_DIR"/release/bundle/deb/*_"$arq".deb "/salida/linux/pdflamingo_${version}_$arq.deb"
cp "$CARGO_TARGET_DIR"/release/bundle/appimage/*.AppImage "/salida/linux/pdflamingo_${version}_$arq.AppImage"
cp "$CARGO_TARGET_DIR/release/pdflamingo-cli" /salida/linux/
chown -R "$DUENO" /salida/linux
desktop-file-validate app/linux/pdflamingo.desktop
appstreamcli validate --no-net app/linux/metainfo.xml || true
lintian --no-tag-display-limit "/salida/linux/pdflamingo_${version}_$arq.deb" || true
ls -la /salida/linux
