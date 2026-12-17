# Crea tu clave de subida de Google Play. Hazlo una sola vez y guarda una copia del archivo y de la contraseña.
# Si la pierdes, Google puede cambiarla, pero hay que pedirlo y esperar.
$ErrorActionPreference = 'Stop'
$raiz = Resolve-Path "$PSScriptRoot\..\.."
$destino = Read-Host 'Dónde guardar la clave, fuera del proyecto (por ejemplo C:\Claves\pdflamingo.jks)'
if (Test-Path $destino) { throw 'Ese archivo ya existe y no lo voy a sobrescribir' }
$s = Read-Host 'Contraseña de la clave (mínimo 6 caracteres)' -AsSecureString
$c = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))
if ($c.Length -lt 6 -or $c -match '[^\x21-\x7E]') { throw 'Usa al menos 6 caracteres, sin espacios, tildes ni eñes' }
$nombre = Read-Host 'Tu nombre o el de tu empresa'
$keytool = if ($env:JAVA_HOME) { "$env:JAVA_HOME\bin\keytool.exe" } else { (Get-ChildItem 'C:\Program Files\Java\*\bin\keytool.exe' | Select-Object -First 1).FullName }
New-Item -ItemType Directory -Force (Split-Path $destino) | Out-Null
# La contraseña va por una variable de entorno para que no se vea en la lista de procesos.
$env:LP_CLAVE = $c
& $keytool -genkeypair -keystore $destino -storetype PKCS12 -storepass:env LP_CLAVE -alias subida -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=$($nombre -replace '([,+=<>#;\"\\])', '\$1')"
$e = $LASTEXITCODE
Remove-Item env:LP_CLAVE
if ($e) { throw 'keytool ha fallado' }
$p = @("storeFile=$($destino -replace '\\', '/')", "storePassword=$($c -replace '\\', '\\')", 'keyAlias=subida', "keyPassword=$($c -replace '\\', '\\')")
[IO.File]::WriteAllLines("$raiz\app\gen\android\keystore.properties", $p)
Write-Host "Hecho. La contraseña queda escrita en app\gen\android\keystore.properties: no compartas ese archivo."
