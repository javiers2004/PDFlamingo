# Publicar PDFlamingo en las tiendas

Todo sale de dos archivos: [datos.toml](datos.toml) (nombre, identificador, tus datos) y [fichas.toml](fichas.toml) (textos). Una herramienta los lleva a cada proyecto y otra orden dice qué falta:

```
cargo run -p tiendas -- aplicar
cargo run -p tiendas -- comprobar
cargo run -p tiendas -- comprobar google      (solo una: microsoft, google, apple o linux)
```

| Tienda | Cuota | Paquete | Estado |
|---|---|---|---|
| Microsoft Store | Gratis | `.msix` | Construido y validado con makeappx. Falta instalarlo (ver abajo) |
| Google Play | 25 US$, un pago | `.aab` | Construido y probado en un emulador con Android 16 |
| Linux (`.deb`, AppImage) | Gratis | los dos | Construidos y probados en Ubuntu 24.04 |
| Snap Store | Gratis | `.snap` | Solo la receta. Se construye en un Linux con snapcraft |
| App Store (iPhone, iPad, Mac) | 99 US$ al año | `.ipa`, `.pkg` | Preparado desde Windows, sin construir: hace falta un Mac |

## 1. Antes de nada

1. **Reserva el nombre.** Las tiendas no admiten dos aplicaciones con el mismo. El 17 de diciembre de 2026 no encontré otro «PDFlamingo» en el App Store de España ni en GitHub, pero no miré los registros de marcas: búscalo en la OEPM y la EUIPO antes de publicar.
2. **Elige el identificador**, por ejemplo `es.tudominio.pdflamingo`. Después de publicar no se puede cambiar.
3. **Rellena `datos.toml`**: quién publica y un correo de atención. Los dos serán públicos.
4. Ejecuta `aplicar`. Si has cambiado el identificador, borra antes la carpeta `app/gen/android`: el guion de Google la vuelve a crear.
5. **Publica la política de privacidad.** Sube `tiendas/salida/web/privacidad.html` a una web tuya que funcione por https, escribe la dirección en `privacidad` y lee el texto entero: lo firmas tú.

Las capturas de `capturas/` llevan el nombre y el icono. Si cambias alguno, hay que repetirlas. El icono se dibuja en `icono.svg`; el de 32 píxeles o menos, en `icono-mini.svg`, y el de Android, en `plantillas/android/app/src/main/res/drawable`.

Cada vez que publiques una versión nueva, sube el número en `Cargo.toml` (`version = "1.0.1"`) y repite `aplicar`.

## 2. Microsoft Store

1. Crea la cuenta en Partner Center. Elige bien entre particular y empresa, porque no se puede cambiar.
2. Reserva el nombre y copia en `[microsoft]` los tres valores de **Identidad del producto**.
3. `powershell -ExecutionPolicy Bypass -File tiendas\microsoft\construir.ps1`
4. Pruébalo instalado: activa el modo de desarrollador de Windows y ejecuta `tiendas\microsoft\probar.ps1`. **No te saltes este paso**: es lo único de Windows que no he podido probar. Mira sobre todo abrir un PDF con doble clic, guardar, convertir con Word, firmar con un certificado y grabar audio.
5. Sube el `.msix`. No hace falta firmarlo: lo firma la tienda.

En el formulario:

- **runFullTrust**: pedirán una justificación. Está en `salida/fichas/microsoft/justificacion-runFullTrust.txt`.
- **Textos**: en `salida/fichas/microsoft`. La descripción empieza avisando de que Word, Excel y PowerPoint necesitan Office o LibreOffice; no lo quites, lo exige la política 10.2.4.
- **Logotipo**: `salida/microsoft/logotipo-300.png`. **Capturas**: `capturas/microsoft`.
- **Clasificación por edades**: todo «no». La aplicación no tiene contenido de otras personas, chat, compras ni publicidad.

## 3. Google Play

1. Crea la cuenta en Play Console. Con una cuenta personal nueva, Google exige una prueba cerrada con 12 personas durante 14 días seguidos antes de publicar.
2. Crea tu clave de subida: `tiendas\google\clave.ps1`. Guarda una copia del archivo y de la contraseña fuera del equipo.
3. `powershell -ExecutionPolicy Bypass -File tiendas\google\construir.ps1`
4. Sube `salida/google/PDFlamingo.aab`. La primera vez tiene que ser a mano.

El `.aab` que hay ahora está **sin firmar** a propósito: la clave tiene que ser tuya.

En el formulario:

- **Seguridad de los datos**: no se recogen ni se comparten datos. Lo que se procesa solo en el dispositivo no cuenta como recogida, y compartir un archivo cuando lo pide la persona tampoco cuenta como compartir.
- **Permisos**: micrófono (grabar audio en los apuntes) e internet (sello de tiempo de las firmas). No se pide acceso a los archivos ni a la cámara: se usan el selector y la cámara del sistema.
- **Anuncios**: no. **Acceso a la aplicación**: todo disponible sin cuenta. **Público**: si marcas menores de 13 años se aplican normas adicionales.
- **Textos**: `salida/fichas/google`. **Icono y gráfico**: `salida/google`. **Capturas**: `capturas/google`.

Requisitos que ya cumple: Android 17 como versión de destino (se exige 16 o más), bibliotecas alineadas a 16 KB, y política de privacidad dentro de la aplicación.

## 4. Linux

En Windows, desde WSL con Docker: `bash tiendas/linux/construir.sh`. Deja en `salida/linux` el `.deb` y el AppImage, que puedes ofrecer en tu web sin pasar por ninguna tienda.

**Snap Store**, en un Linux con snapcraft:

1. `cargo run -p tiendas -- snap pdflamingo_1.0.0_amd64.deb`
2. `bash tiendas/linux/snap.sh`. Al terminar muestra las órdenes para probarlo y subirlo.

El micrófono no se concede solo: hay que pedir la conexión automática en el foro de Snapcraft o avisar de la orden que aparece en la descripción.

**Flathub no está preparado.** Sus normas prohíben los manifiestos hechos con IA y que una IA abra la solicitud, así que no lo he generado. Si te interesa, tiene que escribirlo una persona y declarar que el código se hizo con ayuda de IA.

## 5. Apple

Hace falta un Mac con Xcode 26, propio o alquilado por horas. Los guiones están escritos y sin probar:

1. Date de alta en el Apple Developer Program, crea la aplicación en App Store Connect y copia tu Team ID en `[apple]`.
2. **iPhone y iPad**: `bash tiendas/apple/iphone.sh simulador` para probar y `bash tiendas/apple/iphone.sh` para el paquete.
3. **Mac**: guarda el perfil en `app/apple/tienda.provisionprofile` y ejecuta `bash tiendas/apple/mac.sh`.
4. Sube los paquetes con Transporter.

Antes de enviarlo, comprueba en aparatos reales:

- Reconocer texto, que usa Vision, y firmar con un archivo `.pfx`.
- Hacer fotos, grabar audio y encontrar los resultados en Archivos.
- Los motivos declarados en `app/apple/PrivacyInfo.xcprivacy`. Apple avisa por correo si falta alguno.
- **Cifrado**: App Store Connect preguntará por él. La aplicación usa AES para proteger PDF, y RSA y ECDSA para firmar. No he dejado la respuesta puesta porque tiene efectos legales y debes darla tú.

Las capturas tienen que salir de un iPhone, un iPad y un Mac, o de sus simuladores. Las medidas están en `comprobar apple`.

## 6. Diferencias entre sistemas

| Función | Windows | Mac | Linux | Android | iPhone |
|---|---|---|---|---|---|
| Apuntes, edición, organizar, seguridad | Sí | Sí | Sí | Sí | Sí |
| PDF a Word, Excel, PowerPoint | Sí | Sí | Sí | Sí | Sí |
| Word, Excel y PowerPoint a PDF | Office o LibreOffice | No (aislada) | LibreOffice, salvo en Snap | No | No |
| Página web a PDF | Edge o Chrome | No (aislada) | Chrome, salvo en Snap | No | No |
| Reconocer texto (OCR) | Windows | Vision | Tesseract | No | Vision |
| Escanear | Escáner y móvil | Móvil | Móvil | Cámara | Cámara |
| Firma con certificado | Windows o `.pfx` | `.pfx` | `.pfx` | `.pfx` | `.pfx` |

Lo que un sistema no permite no aparece en la aplicación. Fuera de Windows, la comprobación de firmas dice si el documento está íntegro, pero no si el emisor es de confianza.
