# Construye el paquete para Microsoft Store: tiendas\salida\microsoft\PDFlamingo_<versión>_x64.msix
$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path "$PSScriptRoot\..\..")
cargo run -q -p tiendas -- aplicar
if ($LASTEXITCODE) { throw 'No se han podido aplicar los datos' }
cargo build --release -p pdflamingo
if ($LASTEXITCODE) { throw 'La construcción ha fallado' }
$destino = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
cargo run -q -p tiendas -- msix "$destino\release"
if ($LASTEXITCODE) { throw 'No se ha podido crear el paquete' }
