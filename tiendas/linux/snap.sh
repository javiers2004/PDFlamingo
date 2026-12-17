#!/bin/bash
# Construye el paquete de Snap. Hay que ejecutarlo en un Linux con snapcraft instalado (sudo snap install snapcraft --classic).
# Antes: bash tiendas/linux/construir.sh y cargo run -p tiendas -- snap <nombre del .deb>
set -euo pipefail
cd "$(dirname "$0")/../salida/linux"
cp ./*_"$(dpkg --print-architecture)".deb snap/
cd snap
snapcraft pack
ls -la ./*.snap
echo "Para probarlo: sudo snap install --dangerous ./*.snap"
echo "Para subirlo:  snapcraft login && snapcraft register && snapcraft upload --release=stable ./*.snap"
