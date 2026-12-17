# Construye el paquete para Google Play: tiendas\salida\google\PDFlamingo.aab
# Necesita JDK 21, el SDK de Android con el NDK 29 y los destinos de Rust (ver tiendas\LEEME.md).
$ErrorActionPreference = 'Stop'
$raiz = Resolve-Path "$PSScriptRoot\..\.."
$h = "$env:LOCALAPPDATA\PDFlamingo-herramientas"
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "$h\android" }
if (-not $env:NDK_HOME) { $env:NDK_HOME = (Get-ChildItem "$env:ANDROID_HOME\ndk" -Directory | Sort-Object Name | Select-Object -Last 1).FullName }
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = (Get-ChildItem 'C:\Program Files\Java', 'C:\Program Files\Eclipse Adoptium' -Directory -Filter 'jdk*' -ErrorAction SilentlyContinue | Select-Object -First 1).FullName }
foreach ($v in 'ANDROID_HOME', 'NDK_HOME', 'JAVA_HOME') { if (-not (Test-Path (Get-Item "env:$v").Value)) { throw "No encuentro la carpeta de $v" } }
Set-Location $raiz
cargo run -q -p tiendas -- aplicar
if ($LASTEXITCODE) { throw 'No se han podido aplicar los datos' }
if (-not (Test-Path app\gen\android\app\src\main\AndroidManifest.xml)) {
    Set-Location app
    cargo tauri android init --ci
    Set-Location ..
    cargo run -q -p tiendas -- aplicar
}
if (-not (Test-Path app\gen\android\keystore.properties)) { Write-Warning 'Sin clave de subida: el paquete saldrá sin firmar y Google lo rechazará. Créala con tiendas\google\clave.ps1' }
Set-Location app
# Sin la versión de 32 bits para Intel: no hay PDFium para ella ni teléfonos que la usen.
cargo tauri android build --aab --target aarch64 --target armv7 --target x86_64
$e = $LASTEXITCODE
Set-Location ..
if ($e) { throw 'La construcción ha fallado' }
New-Item -ItemType Directory -Force tiendas\salida\google | Out-Null
Copy-Item app\gen\android\app\build\outputs\bundle\universalRelease\app-universal-release.aab tiendas\salida\google\PDFlamingo.aab -Force
Get-Item tiendas\salida\google\PDFlamingo.aab | Select-Object Name, Length
