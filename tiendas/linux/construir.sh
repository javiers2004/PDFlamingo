#!/bin/bash
# Construye el .deb, el AppImage y la receta de Snap. Necesita Docker (en Windows, desde WSL).
# Uso: bash tiendas/linux/construir.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
case "$(uname -m)" in x86_64) pdfium=x64 ;; aarch64) pdfium=arm64 ;; *) echo "Procesador no previsto: $(uname -m)"; exit 1 ;; esac
docker build -t pdflamingo-linux tiendas/linux
# La carpeta de compilación vive en un volumen: en una carpeta de Windows sería mucho más lenta.
docker run --rm -e PDFIUM="$pdfium" -e DUENO="$(id -u):$(id -g)" -v "$PWD":/proyecto:ro -v "$PWD/tiendas/salida":/salida -v pdflamingo-compilacion:/compilacion pdflamingo-linux bash /proyecto/tiendas/linux/dentro.sh
