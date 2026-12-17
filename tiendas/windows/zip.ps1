# Crea el zip para descargar desde GitHub: tiendas\salida\windows\PDFlamingo-<versión>-windows-x64.zip
$ErrorActionPreference = 'Stop'
$raiz = (Resolve-Path "$PSScriptRoot\..\..").Path
Set-Location $raiz
$m = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
$version = $m.packages[0].version
# Sin esto, el ejecutable llevaría escritas las rutas de este equipo, con el nombre de usuario.
$casa = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$casa=cargo", "--remap-path-prefix=$raiz=pdflamingo") -join [char]0x1f
$destino = "$($m.target_directory)\publicar"
# Tauri también guarda la ruta del proyecto: se compila desde una unidad temporal que apunta a él.
$letra = 'P', 'Q', 'R', 'S', 'T' | Where-Object { -not (Test-Path "${_}:\") } | Select-Object -First 1
if (-not $letra) { throw 'No queda ninguna letra de unidad libre' }
subst "${letra}:" $raiz
try {
    Set-Location "${letra}:\"
    cargo build --release -p pdflamingo -p pdflamingo-cli --target-dir $destino
    if ($LASTEXITCODE) { throw 'La construcción ha fallado' }
} finally {
    Set-Location $raiz
    subst "${letra}:" /D
}
foreach ($f in 'pdflamingo.exe', 'pdflamingo-cli.exe') {
    $texto = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$destino\release\$f"))
    if ($texto.Contains("\$env:USERNAME\")) { throw "$f lleva dentro el nombre de usuario de este equipo" }
}
$nombre = "PDFlamingo-$version-windows-x64"
$salida = "$raiz\tiendas\salida\windows"
Remove-Item $salida -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$salida\$nombre" | Out-Null
$c = "$salida\$nombre"
Copy-Item "$destino\release\pdflamingo.exe", "$destino\release\pdflamingo-cli.exe", "$destino\release\WebView2Loader.dll", recursos\pdfium.dll, app\ui\legal\licencias.txt $c
Copy-Item LICENSE "$c\LICENSE.txt"
Copy-Item recursos\licencias-pdfium $c -Recurse
(Get-Content "$PSScriptRoot\LEEME.txt" -Raw -Encoding UTF8).Replace('{VERSION}', $version) | Set-Content "$c\LEEME.txt" -Encoding UTF8 -NoNewline
Compress-Archive $c "$c.zip"
Remove-Item $c -Recurse
Get-Item "$c.zip" | Select-Object Name, Length
(Get-FileHash "$c.zip").Hash
