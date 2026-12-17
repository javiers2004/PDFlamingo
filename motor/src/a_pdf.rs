//! Conversión a PDF: imágenes, documentos de Office, páginas web y escáner.
use crate::comun::*;
use crate::dibujo::{anadir_pagina, documento, imagen, Capa, Pintor};
use crate::editar::abrir_imagen;
use crate::sistema::{office, url_de, Navegador};
use anyhow::{bail, Context, Result};
use image::ImageDecoder;
use lopdf::{dictionary, Document, ObjectId, Stream};
use std::path::{Path, PathBuf};

/// Inserta un JPEG tal cual, sin volver a comprimirlo. Solo si no necesita girarse.
fn jpeg_directo(d: &mut Document, datos: &[u8]) -> Option<(ObjectId, u32, u32)> {
    if !datos.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut dec = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(datos)).ok()?;
    if !matches!(dec.orientation(), Ok(image::metadata::Orientation::NoTransforms)) {
        return None;
    }
    let cs = match dec.original_color_type() {
        image::ExtendedColorType::Rgb8 => "DeviceRGB",
        image::ExtendedColorType::L8 => "DeviceGray",
        _ => return None,
    };
    let (w, h) = dec.dimensions();
    let s = Stream::new(
        dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => cs, "BitsPerComponent" => 8, "Filter" => "DCTDecode"},
        datos.to_vec(),
    );
    Some((d.add_object(s.with_compression(false)), w, h))
}

pub fn imagenes(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let margen = match op.texto("margen", "ninguno").as_str() {
        "pequeno" => 20.0,
        "grande" => 45.0,
        "ninguno" => 0.0,
        otro => otro.parse().unwrap_or(0.0),
    };
    let pagina = |w: u32, h: u32| -> (f32, f32) {
        let (pw, ph) = (w as f32 * 0.75, h as f32 * 0.75);
        let (a, b) = match op.texto("tamano", "ajustar").as_str() {
            "a4" => (595.28, 841.89),
            "a3" => (841.89, 1190.55),
            "carta" => (612.0, 792.0),
            // Los lectores no admiten páginas de más de 14.400 puntos.
            _ => {
                let k = (14_000.0 / (pw.max(ph) + 2.0 * margen)).min(1.0);
                return (pw * k + 2.0 * margen, ph * k + 2.0 * margen);
            }
        };
        match op.texto("orientacion", "auto").as_str() {
            "horizontal" => (b, a),
            "vertical" => (a, b),
            _ if w > h => (b, a),
            _ => (a, b),
        }
    };
    let junta = op.bool("unir", true);
    let mut r = Vec::new();
    let mut d = documento();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let datos = std::fs::read(ruta).with_context(|| format!("No se puede leer {}", ruta.display()))?;
        let (id, w, h) = match jpeg_directo(&mut d, &datos) {
            Some(x) => x,
            None => {
                let im = abrir_imagen(&datos).with_context(|| nombre(ruta))?;
                let jpeg = datos.starts_with(&[0xFF, 0xD8]);
                (imagen(&mut d, &im, jpeg.then_some(92))?, im.width(), im.height())
            }
        };
        let (pw, ph) = pagina(w, h);
        let pag = anadir_pagina(&mut d, pw, ph)?;
        let k = ((pw - 2.0 * margen) / w as f32).min((ph - 2.0 * margen) / h as f32);
        let (iw, ih) = (w as f32 * k, h as f32 * k);
        let mut capa = Capa::nueva(Geo::de(&d, pag));
        capa.imagen(id, (pw - iw) / 2.0, (ph - ih) / 2.0, iw, ih);
        capa.aplicar(&mut d, &mut Pintor::default(), pag, false)?;
        if !junta {
            let s = c.destino(ruta, "", "pdf")?;
            guardar(&mut d, &s)?;
            r.push(s);
            d = documento();
        }
    }
    if junta {
        let s = if e.len() == 1 { c.destino(&e[0], "", "pdf")? } else { c.destino_nombre(&op.texto("nombre", "imagenes"), "pdf")? };
        guardar(&mut d, &s)?;
        r.push(s);
    }
    Ok(r)
}

/// Word, Excel o PowerPoint → PDF con el Office instalado, o LibreOffice si no lo hay.
pub fn de_office(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &format!("Convirtiendo {}", nombre(ruta)));
        let s = c.destino(ruta, "", "pdf")?;
        let ext = extension(ruta);
        let prog = match ext.as_str() {
            "doc" | "docx" | "docm" | "dotx" | "odt" | "rtf" | "txt" => "word",
            "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" => "excel",
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" => "powerpoint",
            _ => bail!("No se puede convertir un archivo .{ext} con esta herramienta"),
        };
        office(prog, "pdf", ruta, &s).with_context(|| nombre(ruta))?;
        r.push(s);
    }
    Ok(r)
}

pub fn extension(r: &Path) -> String {
    r.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Archivos HTML o direcciones web (`url`, una por línea) → PDF con Edge o Chrome.
pub fn de_html(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let mut origen: Vec<(String, String)> = Vec::new();
    for u in op.texto("url", "").split_whitespace() {
        let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
        if !u.starts_with("http://") && !u.starts_with("https://") {
            bail!("La dirección debe empezar por http:// o https://");
        }
        let n = u.split("://").nth(1).unwrap_or("web").trim_end_matches('/').replace(['/', '?', '&', '=', '#'], "_");
        origen.push((u, n.chars().take(80).collect()));
    }
    for r in e {
        let abs = std::fs::canonicalize(r).with_context(|| format!("No se encuentra {}", r.display()))?;
        origen.push((url_de(&abs), r.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
    }
    if origen.is_empty() {
        bail!("Escribe una dirección web o añade un archivo HTML");
    }
    let ancho = op.num("ancho", 1280.0).clamp(200.0, 6000.0);
    let margen = op.num("margen", 0.0).clamp(0.0, 300.0) / 96.0;
    let mut nav = Navegador::abrir()?;
    let mut r = Vec::new();
    for (i, (url, n)) in origen.iter().enumerate() {
        c.progreso(i, origen.len(), n);
        let alto = nav.ir(url, ancho as u32)?;
        let (w, h) = if op.bool("una_pagina", true) {
            // 200 pulgadas es el máximo que admiten los lectores de PDF.
            (ancho / 96.0 + 2.0 * margen, (alto / 96.0 + 2.0 * margen + 0.05).min(200.0))
        } else {
            match op.texto("tamano", "A4").to_uppercase().as_str() {
                "A0" => (33.11, 46.81),
                "A1" => (23.39, 33.11),
                "A2" => (16.54, 23.39),
                "A3" => (11.69, 16.54),
                "A5" => (5.83, 8.27),
                "CARTA" | "LETTER" => (8.5, 11.0),
                _ => (8.27, 11.69),
            }
        };
        let horizontal = !op.bool("una_pagina", true) && op.texto("orientacion", "vertical") == "horizontal";
        let pdf = nav.imprimir(w, h, margen, horizontal)?;
        let s = c.destino_nombre(n, "pdf")?;
        std::fs::write(&s, pdf)?;
        r.push(s);
    }
    Ok(r)
}

/// Abre el diálogo de escáner de Windows y devuelve la imagen capturada.
#[cfg(windows)]
pub fn escanear(destino: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(destino)?;
    let s = destino.join(format!("escaneo_{}.jpg", chrono::Local::now().format("%Y%m%d_%H%M%S")));
    let guion = r#"
$ErrorActionPreference = 'Stop'
try { $d = New-Object -ComObject WIA.CommonDialog; $i = $d.ShowAcquireImage(1, 0, 131072, '{B96B3CAE-0728-11D3-9D7B-0000F81EF32E}', $false, $true, $false) }
catch { if ($_.Exception.HResult -eq -2145320939 -or "$_" -match '80210015') { throw 'No se ha encontrado ningún escáner conectado' } else { throw } }
if ($null -eq $i) { throw 'Escaneo cancelado' }
$i.SaveFile($env:LP_SALIDA)
"#;
    crate::sistema::powershell(guion, &[("LP_SALIDA", &s.to_string_lossy())], 600)?;
    if !s.exists() {
        bail!("El escáner no ha devuelto ninguna imagen");
    }
    Ok(s)
}

#[cfg(not(windows))]
pub fn escanear(_destino: &Path) -> Result<PathBuf> {
    bail!("El escaneo directo solo está disponible en Windows")
}
