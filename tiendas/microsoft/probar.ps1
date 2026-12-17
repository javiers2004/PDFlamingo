# Instala el paquete en este equipo, sin firmar, para probarlo como lo recibirá quien lo descargue.
# Antes hay que activar el modo de desarrollador: Configuración > Sistema > Para desarrolladores.
# Para quitarlo: tiendas\microsoft\probar.ps1 -Quitar
param([switch]$Quitar)
$ErrorActionPreference = 'Stop'
$m = Resolve-Path "$PSScriptRoot\..\salida\microsoft\paquete\AppxManifest.xml"
$nombre = ([xml](Get-Content $m -Encoding UTF8)).Package.Identity.Name
if ($Quitar) { Get-AppxPackage $nombre | Remove-AppxPackage; return }
Add-AppxPackage -Register $m
$p = Get-AppxPackage $nombre
Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!App"
