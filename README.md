**Español** · [English](README.en.md)

<p align="center"><img src="app/icons/128x128@2x.png" alt="Logo de PDFlamingo: un flamenco con cuerpo de documento PDF" width="112"></p>
<h1 align="center">PDFlamingo: editor de PDF sin conexión</h1>
<p align="center">Más de 40 herramientas para unir, dividir, comprimir, convertir, editar y firmar PDF en tu propio equipo, sin subir tus archivos a internet. Gratis y de código abierto.</p>
<p align="center"><a href="https://github.com/javiers2004/PDFlamingo/releases/latest"><b>Descargar para Windows</b></a></p>

![Editor de PDF de PDFlamingo con unos apuntes de biología: texto subrayado, una nota adhesiva y una fórmula](tiendas/capturas/microsoft/2-apuntes.png)

PDFlamingo es una **alternativa gratuita y local a iLovePDF, Smallpdf y otros servicios web de PDF**. Hace lo mismo que suelen ofrecer ellos, pero los documentos no salen de tu ordenador: no hay que crear una cuenta, no tiene anuncios y no usa servicios de inteligencia artificial. También es un editor pensado para **tomar apuntes sobre PDF**. Está escrita en Rust con Tauri y funciona en Windows, Linux y Android.

[Herramientas](#herramientas-pdf-incluidas) · [Apuntes](#tomar-apuntes-en-pdf) · [Instalar](#instalar-en-windows) · [Preguntas frecuentes](#preguntas-frecuentes) · [Límites](#límites-conocidos)

## Herramientas PDF incluidas

| Categoría | Qué puedes hacer |
|---|---|
| **Organizar PDF** | Unir PDF, dividir PDF por páginas o por contenido, extraer, eliminar y ordenar páginas, escanear a PDF |
| **Optimizar PDF** | Comprimir PDF, reparar PDF dañados, reconocer texto con OCR |
| **Convertir a PDF** | JPG a PDF, Word a PDF, Excel a PDF, PowerPoint a PDF, HTML a PDF |
| **Convertir desde PDF** | PDF a Word, PDF a Excel, PDF a PowerPoint, PDF a JPG, PDF a PDF/A, PDF a texto, PDF a Markdown |
| **Editar PDF** | Añadir texto e imágenes, girar, recortar, numerar páginas, marca de agua, rellenar y crear formularios |
| **Seguridad y firma** | Firmar PDF a mano o con certificado digital, validar firmas, proteger con contraseña, desbloquear, censurar, comparar, validar PDF/A |
| **Apuntes y estudio** | Cuadernos, margen para notas, varias páginas por hoja, reunir subrayados, crear índice |

También tiene un lector de PDF y flujos, que encadenan varias herramientas en un solo paso.

| Unir PDF | Organizar páginas |
|---|---|
| ![Pantalla para unir varios PDF en uno solo](tiendas/capturas/microsoft/3-unir.png) | ![Pantalla para ordenar, girar y eliminar páginas de un PDF](tiendas/capturas/microsoft/4-organizar.png) |

| Firmar PDF | Convertir PDF a Word |
|---|---|
| ![Pantalla para firmar un PDF](tiendas/capturas/microsoft/5-firmar.png) | ![Pantalla para convertir un PDF a Word](tiendas/capturas/microsoft/6-convertir.png) |

## Tomar apuntes en PDF

El editor añade texto, notas adhesivas, comentarios, imágenes, audios (de un archivo o grabados), enlaces a webs, archivos y páginas, archivos adjuntos, tablas, fórmulas en LaTeX, pegatinas, dibujo, formas, subrayados y páginas nuevas. Todo lo añadido se puede volver a editar otro día.

| Tecla | Acción |
|---|---|
| M, T, L, R, B | Marcar texto, texto, lápiz, rotulador, borrador |
| Esc | Dejar la herramienta |
| Ctrl+S | Guardar y seguir |
| Ctrl+C, Ctrl+V | Copiar y pegar elementos, imágenes y texto |
| Ctrl+Z, Ctrl+Y | Deshacer y rehacer |

## En qué sistemas funciona

| Sistema | Situación |
|---|---|
| Windows | Probada en Windows 11 |
| Linux | Probada en Ubuntu 24.04 |
| Android | Probada en un emulador con Android 16, no en un móvil real |
| Mac, iPhone y iPad | Código y guiones preparados, sin compilar ni probar |

No se han probado todavía un micrófono real, el DNIe ni otros certificados de tarjeta, un escáner físico, ni los resultados en Adobe Acrobat.

## Instalar en Windows

1. Descarga el `.zip` de la [última versión](https://github.com/javiers2004/PDFlamingo/releases/latest).
2. Extrae la carpeta entera.
3. Abre `pdflamingo.exe`. No hay que instalar nada.

El programa no está firmado, así que Windows puede mostrar «Windows protegió su PC». Pulsa **Más información** y **Ejecutar de todas formas** solo si lo has descargado de esta página.

### Compilarla

Hacen falta [Rust](https://rustup.rs) con `stable-x86_64-pc-windows-gnu` y MinGW-w64 en el PATH.

```powershell
git clone https://github.com/javiers2004/PDFlamingo.git
cd PDFlamingo
cargo build --release
Copy-Item recursos\pdfium.dll target\release
.\target\release\pdflamingo.exe
```

`pdfium.dll` y `WebView2Loader.dll` tienen que estar junto al ejecutable. El segundo lo deja ahí la propia compilación. Para usarla en otro sitio, copia juntos esos tres archivos en una carpeta.

### Qué necesita

| Para | Hace falta |
|---|---|
| La ventana de la aplicación | WebView2 (incluido en Windows 11) |
| Word, Excel y PowerPoint a PDF | Microsoft Office o LibreOffice |
| PDF a Word con más fidelidad | Microsoft Word |
| HTML a PDF | Microsoft Edge o Google Chrome |
| OCR | El idioma del documento, instalado en Windows |
| Grabar audio | Un micrófono y permiso para usarlo |

En los demás sistemas cambian algunas funciones: están en la tabla del final de [tiendas/LEEME.md](tiendas/LEEME.md).

## Preguntas frecuentes

### ¿Cómo puedo unir o editar PDF sin subirlos a internet?

Con PDFlamingo todo se procesa en tu dispositivo. Arrastra los archivos a la ventana, elige la herramienta y guarda el resultado.

### ¿Es gratis?

Sí, y de código abierto. No hay versión de pago, anuncios ni límite de documentos al día.

### ¿Cuándo se conecta a internet?

Solo en estos casos, y siempre porque lo pides tú:

- **HTML a PDF** con una dirección web: descarga esa página.
- **Sello de tiempo** en la firma digital, si lo activas: envía una huella de la firma, no el documento.

Además, **escanear con el móvil** abre una dirección secreta en tu red local, sin salir a internet. Se cierra al salir de la herramienta o a los 20 minutos.

### ¿Modifica mis archivos originales?

El resultado se guarda en la misma carpeta que el original, sin sobrescribirlo, o en la que elijas en Ajustes. La excepción es el editor: con «Guardar en el mismo archivo» actualiza el PDF abierto. Esa opción viene marcada en los cuadernos y en los PDF que ya se guardaron con el editor.

### ¿Se puede firmar un PDF con certificado digital?

Sí. **Firma digital** usa un certificado instalado en Windows o un archivo `.pfx`. **Firmar PDF** pone una firma dibujada, escrita o en imagen, que es una firma electrónica simple.

### ¿Convierte PDF a Word sin Microsoft Office?

Sí, con su propio conversor, que da un formato sencillo. Si tienes Microsoft Word, también puede usarlo para conservar mejor el aspecto original.

### ¿Reconoce el texto de un PDF escaneado?

Sí, en Windows y Linux. La herramienta de OCR hace que se pueda buscar y copiar el texto. En Android no está disponible.

## Límites conocidos

- Los audios, comentarios, enlaces y subrayados se guardan como anotaciones estándar del PDF. Cada lector decide qué hace con ellas: muchos navegadores no reproducen los audios adjuntos ni abren enlaces a archivos del disco.
- Un enlace a un archivo no lo copia dentro del PDF. Si vas a enviar el documento, usa «Archivo adjunto».
- Si pasas unos apuntes por otra herramienta (comprimir, numerar, girar…), el resultado conserva su aspecto, pero lo añadido deja de poder editarse. El original sigue siendo editable.
- **Recortar** oculta lo que queda fuera, pero no lo borra. Para eliminar datos, usa Censurar.
- **Firmar PDF** con varias personas funciona por turnos en el mismo equipo. No envía solicitudes por correo ni SMS.
- Esa firma es electrónica simple. Para firmar con certificado, usa **Firma digital**.
- Word se bloquea con algunos PDF. Al convertir uno de esos a Word, PDFlamingo lo detecta y usa su propio conversor, con un formato más sencillo.
- **Validar PDF/A** revisa los requisitos principales de la norma, no todos.

## Código

| Carpeta | Contenido |
|---|---|
| `motor/` | Biblioteca con todas las herramientas |
| `app/` | Ventana (Tauri) e interfaz, en `app/ui` |
| `cli/` | Las mismas herramientas desde la terminal |
| `recursos/` | PDFium para cada sistema, fuentes y licencias |
| `tiendas/` | Datos, textos, capturas y guiones para publicar en las tiendas |

Pruebas del motor:

```
cargo test -p motor --lib
```

Si la carpeta está en OneDrive, conviene compilar fuera de ella: crea `.cargo/config.toml` con tu ruta. Git lo ignora.

```toml
[build]
target-dir = "C:/ruta/para/compilar"
```

Ejemplo de terminal:

```
pdflamingo-cli comprimir C:\salida "{\"nivel\":\"extrema\"}" informe.pdf
```

## Licencia

PDFlamingo se distribuye con la [licencia MIT](LICENSE): puedes usarla, modificarla y compartirla si conservas el aviso.

Los componentes de terceros mantienen las suyas. Las de las bibliotecas están en [app/ui/legal/licencias.txt](app/ui/legal/licencias.txt) y las de PDFium en [recursos/licencias-pdfium](recursos/licencias-pdfium).

Para crear el `.zip` de Windows, ejecuta `tiendas\windows\zip.ps1`. La guía para publicarla en Microsoft Store, Google Play, App Store y Linux está en [tiendas/LEEME.md](tiendas/LEEME.md).
