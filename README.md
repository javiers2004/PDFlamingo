<p align="center"><img src="app/ui/icono.png" alt="" width="88"></p>
<h1 align="center">PDFiera</h1>
<p align="center">Más de 40 herramientas PDF en una sola aplicación, sin subir tus documentos a ningún sitio.</p>

![Editor de PDFiera con unos apuntes de biología: texto subrayado, una nota adhesiva y una fórmula](tiendas/capturas/microsoft/2-apuntes.png)

PDFiera reúne lo que suelen ofrecer los servicios web de PDF, pero funciona en tu propio equipo. Está escrita en Rust, no usa inteligencia artificial y no necesita cuenta.

## Qué hace

| | |
|---|---|
| **Organizar** | Unir, dividir, dividir por contenido, extraer, eliminar y ordenar páginas, escanear |
| **Optimizar** | Comprimir, reparar, reconocer texto (OCR) |
| **Convertir a PDF** | Imágenes, Word, Excel, PowerPoint, HTML |
| **Convertir desde PDF** | JPG, Word, Excel, PowerPoint, PDF/A, texto, Markdown |
| **Editar** | Editor completo, girar, recortar, numerar, marca de agua, rellenar y crear formularios |
| **Seguridad y firma** | Firma a mano y con certificado, validar firmas, proteger, desbloquear, censurar, comparar, validar PDF/A |
| **Apuntes y estudio** | Cuadernos, margen para notas, varias páginas por hoja, reunir subrayados, crear índice |

También tiene un lector y flujos, que encadenan varias herramientas en un solo paso.

| Unir | Organizar |
|---|---|
| ![Unir dos PDF](tiendas/capturas/microsoft/3-unir.png) | ![Ordenar las páginas de un PDF](tiendas/capturas/microsoft/4-organizar.png) |

## Estado

| Sistema | Situación |
|---|---|
| Windows | Probada en Windows 11 |
| Linux | Probada en Ubuntu 24.04 |
| Android | Probada en un emulador con Android 16, no en un móvil real |
| Mac, iPhone y iPad | Código y guiones preparados, sin compilar ni probar |

No se han probado todavía un micrófono real, el DNIe ni otros certificados de tarjeta, un escáner físico, ni los resultados en Adobe Acrobat.

## Empezar en Windows

Hacen falta [Rust](https://rustup.rs) con `stable-x86_64-pc-windows-gnu` y MinGW-w64 en el PATH.

```powershell
cargo build --release
Copy-Item recursos\pdfium.dll target\release
.\target\release\lectorpdf.exe
```

`pdfium.dll` y `WebView2Loader.dll` tienen que estar junto al ejecutable. El segundo lo deja ahí la propia compilación.

Para usarla en otro sitio, copia juntos esos tres archivos en una carpeta. Los ejecutables y las carpetas internas conservan el nombre `lectorpdf`, el primero que tuvo el proyecto.

**Dónde guarda:** en la misma carpeta que el original, sin sobrescribirlo, o en la que elijas en Ajustes. La excepción es el editor: con «Guardar en el mismo archivo» actualiza el PDF abierto. Esa opción viene marcada en los cuadernos y en los PDF que ya se guardaron con el editor.

## Tomar apuntes

**Editar PDF** añade texto, notas adhesivas, comentarios, imágenes, audios (de un archivo o grabados), enlaces a webs, archivos y páginas, archivos adjuntos, tablas, fórmulas en LaTeX, pegatinas, dibujo, formas, subrayados y páginas nuevas. Todo lo añadido se puede volver a editar otro día.

| Tecla | Acción |
|---|---|
| M, T, L, R, B | Marcar texto, texto, lápiz, rotulador, borrador |
| Esc | Dejar la herramienta |
| Ctrl+S | Guardar y seguir |
| Ctrl+C, Ctrl+V | Copiar y pegar elementos, imágenes y texto |
| Ctrl+Z, Ctrl+Y | Deshacer y rehacer |

En **Apuntes y estudio** están los cuadernos, el margen para notas, varias páginas por hoja, la reunión de subrayados y notas y el índice automático.

## Qué necesita

| Para | Hace falta |
|---|---|
| La ventana de la aplicación | WebView2 (incluido en Windows 11) |
| Word, Excel y PowerPoint a PDF | Microsoft Office o LibreOffice |
| PDF a Word con más fidelidad | Microsoft Word |
| HTML a PDF | Microsoft Edge o Google Chrome |
| OCR | El idioma del documento, instalado en Windows |
| Grabar audio | Un micrófono y permiso para usarlo |

En los demás sistemas cambian algunas funciones: están en la tabla del final de [tiendas/LEEME.md](tiendas/LEEME.md).

## Cuándo usa la red

- **HTML a PDF** con una dirección web: descarga esa página.
- **Sello de tiempo** en la firma digital, si lo activas: envía una huella de la firma, no el documento.
- **Escanear con el móvil**: abre una dirección secreta en la red local. Se cierra al salir de la herramienta o a los 20 minutos.

## Límites conocidos

- Los audios, comentarios, enlaces y subrayados se guardan como anotaciones estándar del PDF. Cada lector decide qué hace con ellas: muchos navegadores no reproducen los audios adjuntos ni abren enlaces a archivos del disco.
- Un enlace a un archivo no lo copia dentro del PDF. Si vas a enviar el documento, usa «Archivo adjunto».
- Si pasas unos apuntes por otra herramienta (comprimir, numerar, girar…), el resultado conserva su aspecto, pero lo añadido deja de poder editarse. El original sigue siendo editable.
- **Recortar** oculta lo que queda fuera, pero no lo borra. Para eliminar datos, usa Censurar.
- **Firmar PDF** con varias personas funciona por turnos en el mismo equipo. No envía solicitudes por correo ni SMS.
- Esa firma es electrónica simple. Para firmar con certificado, usa **Firma digital**.
- Word se bloquea con algunos PDF. Al convertir uno de esos a Word, PDFiera lo detecta y usa su propio conversor, con un formato más sencillo.
- **Validar PDF/A** revisa los requisitos principales de la norma, no todos.

## Publicarla

La guía para Microsoft Store, Google Play, App Store y Linux está en [tiendas/LEEME.md](tiendas/LEEME.md).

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
lectorpdf-cli comprimir C:\salida "{\"nivel\":\"extrema\"}" informe.pdf
```

## Licencias de terceros

Las de las bibliotecas están en [app/ui/legal/licencias.txt](app/ui/legal/licencias.txt) y las de PDFium en [recursos/licencias-pdfium](recursos/licencias-pdfium).
