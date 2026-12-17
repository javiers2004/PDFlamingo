//! Conversión desde PDF: imágenes, Word, PowerPoint, Excel, Markdown y texto.
use crate::comun::*;
use crate::estructura::{self, Bloque, Tramo};
use crate::ocr::{self, OpcionesOcr};
use crate::optimizar::leer_imagen;
use crate::sistema;
use crate::vista::{self, Linea};
use anyhow::{anyhow, bail, Result};
use image::{DynamicImage, ImageFormat};
use lopdf::Object;
use pdfium_render::prelude::*;
use rust_xlsxwriter::{Format, FormatBorder, Workbook};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// Bytes del PDF ya descifrado y, si se pide, con OCR aplicado.
fn preparar(c: &Ctx, ruta: &Path) -> Result<Vec<u8>> {
    if c.op.bool("ocr", false) {
        return Ok(ocr::aplicar(c, ruta, &OpcionesOcr::de(c.op))?.0);
    }
    a_bytes(&mut c.cargar(ruta)?)
}

fn aviso_sin_texto(c: &Ctx, ruta: &Path, vacio: bool) {
    if vacio {
        c.avisar(format!("{} no tiene texto seleccionable (parece escaneado). Activa la opción OCR para leerlo", nombre(ruta)));
    }
}

pub fn a_imagenes(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let png = c.op.texto("formato", "jpg") == "png";
    let ppp = c.op.num("ppp", 150.0).clamp(24.0, 600.0);
    let calidad = c.op.num("calidad", 90.0).clamp(10.0, 100.0) as u8;
    let mut r = Vec::new();
    for ruta in e {
        if c.op.texto("modo", "paginas") == "extraer" {
            r.extend(extraer_imagenes(c, ruta)?);
            continue;
        }
        let total = { let _g = vista::cerrojo(); vista::abrir(ruta, c.clave().as_deref())?.pages().len() as u32 };
        for p in rangos(&c.op.texto("paginas", ""), total)? {
            c.progreso(p as usize - 1, total as usize, &format!("Página {p} de {total}"));
            let im = {
                let _g = vista::cerrojo();
                let d = vista::abrir(ruta, c.clave().as_deref())?;
                let pag = d.pages().get((p as i32 - 1) as _).map_err(|e| anyhow!("{e}"))?;
                vista::pintar(&pag, ppp)?
            };
            let s = c.destino(ruta, &format!("_{p:0w$}", w = total.to_string().len()), if png { "png" } else { "jpg" })?;
            guardar_imagen(&im, &s, calidad)?;
            r.push(s);
        }
    }
    Ok(r)
}

fn guardar_imagen(im: &DynamicImage, s: &Path, calidad: u8) -> Result<()> {
    if s.extension().is_some_and(|x| x == "png") {
        im.to_rgb8().save_with_format(s, ImageFormat::Png)?;
    } else {
        let f = std::io::BufWriter::new(std::fs::File::create(s)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(f, calidad).encode_image(&im.to_rgb8())?;
    }
    Ok(())
}

fn extraer_imagenes(c: &Ctx, ruta: &Path) -> Result<Vec<PathBuf>> {
    let d = c.cargar(ruta)?;
    let mut r = Vec::new();
    let mut raras = 0;
    let mascaras: Vec<_> = d.objects.values().filter_map(|o| o.as_stream().ok()?.dict.get(b"SMask").ok()?.as_reference().ok()).collect();
    for (id, o) in &d.objects {
        let Object::Stream(s) = o else { continue };
        if !matches!(s.dict.get(b"Subtype"), Ok(Object::Name(t)) if t == b"Image") || s.dict.has(b"ImageMask") || mascaras.contains(id) {
            continue;
        }
        let n = format!("_imagen{}", r.len() + 1);
        if s.filters().is_ok_and(|f| f == [b"DCTDecode"]) && s.content.starts_with(&[0xFF, 0xD8]) {
            let p = c.destino(ruta, &n, "jpg")?;
            std::fs::write(&p, &s.content)?;
            r.push(p);
        } else if let Some((im, _, _)) = leer_imagen(&d, *id, 1) {
            let p = c.destino(ruta, &n, "png")?;
            im.save_with_format(&p, ImageFormat::Png)?;
            r.push(p);
        } else {
            raras += 1;
        }
    }
    if raras > 0 {
        c.avisar(format!("{}: {raras} imágenes usan un formato poco común y no se han extraído", nombre(ruta)));
    }
    if r.is_empty() {
        bail!("{} no contiene imágenes que se puedan extraer", nombre(ruta));
    }
    Ok(r)
}

pub fn con_bloques(datos: Vec<u8>) -> Result<Vec<Vec<Bloque>>> {
    let _g = vista::cerrojo();
    let d = vista::abrir_bytes(datos, None)?;
    Ok(estructura::bloques(&estructura::leer(&d)))
}

pub fn a_markdown(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let b = con_bloques(preparar(c, ruta)?)?;
        let t = markdown(&b);
        aviso_sin_texto(c, ruta, t.trim().is_empty());
        let s = c.destino(ruta, "", "md")?;
        std::fs::write(&s, t)?;
        r.push(s);
    }
    Ok(r)
}

pub fn markdown_de(datos: Vec<u8>) -> Result<String> {
    Ok(markdown(&con_bloques(datos)?))
}

fn markdown(pags: &[Vec<Bloque>]) -> String {
    let esc = |t: &str| t.replace('\\', "\\\\").replace('*', "\\*").replace('_', "\\_").replace('`', "\\`").replace('<', "\\<");
    let rico = |v: &[Tramo]| -> String {
        let mut s = String::new();
        for t in v {
            let cuerpo = t.t.trim();
            if cuerpo.is_empty() {
                continue;
            }
            let m = match (t.negrita, t.cursiva) {
                (true, true) => "***",
                (true, false) => "**",
                (false, true) => "*",
                _ => "",
            };
            let x = format!("{m}{}{m}", esc(cuerpo));
            s.push_str(&match &t.enlace {
                Some(u) => format!("[{x}]({})", u.replace(' ', "%20").replace(')', "%29")),
                None => x,
            });
            if t.t.ends_with(' ') {
                s.push(' ');
            }
        }
        s.trim().to_string()
    };
    let mut o = String::new();
    let mut lista = false;
    for b in pags.iter().flatten() {
        let es = matches!(b, Bloque::Lista { .. });
        if !o.is_empty() && !(lista && es) {
            o.push('\n');
        }
        lista = es;
        match b {
            Bloque::Titulo(n, t) => { let _ = writeln!(o, "{} {}", "#".repeat(*n as usize), rico(t)); }
            Bloque::Parrafo(t) => { let _ = writeln!(o, "{}", rico(t)); }
            Bloque::Lista { marca, tramos } => { let _ = writeln!(o, "{} {}", marca.as_ref().filter(|m| m.starts_with(|c: char| c.is_ascii_digit())).map_or("-", |m| m.as_str()), rico(tramos)); }
            Bloque::Tabla(f) => {
                for (i, fila) in f.iter().enumerate() {
                    let _ = writeln!(o, "| {} |", fila.iter().map(|x| esc(x).replace('|', "\\|")).collect::<Vec<_>>().join(" | "));
                    if i == 0 {
                        let _ = writeln!(o, "|{}", " --- |".repeat(fila.len()));
                    }
                }
            }
        }
    }
    o
}

pub fn a_texto(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let detalle = c.op.bool("detallado", false);
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let b = preparar(c, ruta)?;
        let mut t = String::new();
        {
            let _g = vista::cerrojo();
            let d = vista::abrir_bytes(b, None)?;
            if detalle {
                t.push_str("\u{FEFF}Pagina;X;Y;Ancho;Fuente;Tamano;Longitud;Texto\r\n");
            }
            for (n, p) in d.pages().iter().enumerate() {
                let ls = vista::lineas(vista::palabras(&p), if detalle { 1.3 } else { 1000.0 });
                if detalle {
                    for l in ls {
                        let x = l.texto();
                        let _ = write!(t, "{};{:.2};{:.2};{:.2};{};{:.1};{};\"{}\"\r\n", n + 1, l.x, l.y, l.w, l.palabras[0].fuente, l.tam, x.chars().count(), x.replace('"', "\"\""));
                    }
                } else {
                    if n > 0 {
                        t.push_str("\n\n");
                    }
                    let mut ant: Option<Linea> = None;
                    for l in ls {
                        if ant.as_ref().is_some_and(|a| l.base - a.base > l.tam * 1.9) {
                            t.push('\n');
                        }
                        t.push_str(&l.texto());
                        t.push('\n');
                        ant = Some(l);
                    }
                }
            }
        }
        aviso_sin_texto(c, ruta, !detalle && t.trim().is_empty());
        let s = c.destino(ruta, "", if detalle { "csv" } else { "txt" })?;
        std::fs::write(&s, t)?;
        r.push(s);
    }
    Ok(r)
}

/// Interpreta un número escrito al estilo español o inglés. `coma`: la coma es el decimal.
fn como_numero(t: &str, coma: bool) -> Option<(f64, bool)> {
    let t = t.trim().replace(['\u{A0}', '\u{202F}', ' '], "").replace('−', "-");
    let (t, pct) = match t.strip_suffix('%') {
        Some(x) => (x.to_string(), true),
        None => (t, false),
    };
    let t = t.trim_matches(['€', '$']).to_string();
    let (n, neg) = match t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        Some(x) => (x.to_string(), true),
        None => (t.clone(), false),
    };
    let sin = n.trim_start_matches(['-', '+']);
    if sin.is_empty() || sin.len() > 15 || !sin.starts_with(|c: char| c.is_ascii_digit()) || !sin.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let (dec, mil) = if coma { (',', '.') } else { ('.', ',') };
    let (ent, frac) = sin.split_once(dec).unwrap_or((sin, ""));
    // «007», teléfonos y códigos largos son texto, no cantidades.
    if frac.contains([dec, mil]) || ent.len() > 1 && ent.starts_with('0') || !ent.contains(mil) && frac.is_empty() && ent.len() >= 9 {
        return None;
    }
    if ent.contains(mil) {
        let g: Vec<&str> = ent.split(mil).collect();
        if g[0].is_empty() || g[0].len() > 3 || g[1..].iter().any(|x| x.len() != 3) {
            return None;
        }
    }
    let v: f64 = format!("{}.{}", ent.replace(mil, ""), if frac.is_empty() { "0" } else { frac }).parse().ok()?;
    let v = if neg || n.starts_with('-') { -v } else { v };
    Some((if pct { v / 100.0 } else { v }, pct))
}

/// ¿El documento usa la coma como decimal? Se decide por mayoría.
fn usa_coma(b: &[Vec<Bloque>]) -> bool {
    let (mut c, mut p) = (0, 0);
    let re = regex::Regex::new(r"\d([.,])(\d{1,2})(?:\D|$)").unwrap();
    for f in b.iter().flatten().filter_map(|x| if let Bloque::Tabla(f) = x { Some(f) } else { None }) {
        for m in f.iter().flatten().filter_map(|x| re.captures(x)) {
            if &m[1] == "," { c += 1 } else { p += 1 }
        }
    }
    c >= p
}

pub fn a_excel(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let varias = c.op.texto("hojas", "una") == "varias";
    let solo = c.op.bool("solo_tablas", false);
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let b = con_bloques(preparar(c, ruta)?)?;
        aviso_sin_texto(c, ruta, b.iter().all(Vec::is_empty));
        let coma = usa_coma(&b);
        let tablas = b.iter().flatten().filter(|x| matches!(x, Bloque::Tabla(_))).count();
        if tablas == 0 && !b.iter().all(Vec::is_empty) {
            c.avisar(format!("{}: no se han detectado tablas; se ha volcado el texto", nombre(ruta)));
        }
        let mut lib = Workbook::new();
        let (borde, fuerte) = (Format::new().set_border(FormatBorder::Thin), Format::new().set_bold());
        let cab = Format::new().set_border(FormatBorder::Thin).set_bold();
        let (entero, dosdec, pct) = (borde.clone().set_num_format("#,##0"), borde.clone().set_num_format("#,##0.00"), borde.clone().set_num_format("0.00%"));
        let mut fila = 0u32;
        let mut hoja = lib.add_worksheet();
        hoja.set_name(if varias { "Página 1" } else { "Documento" })?;
        for (n, pag) in b.iter().enumerate() {
            if varias && n > 0 {
                hoja.autofit();
                hoja = lib.add_worksheet();
                hoja.set_name(format!("Página {}", n + 1))?;
                fila = 0;
            }
            for x in pag {
                match x {
                    Bloque::Tabla(f) => {
                        for (k, celdas) in f.iter().enumerate() {
                            for (j, t) in celdas.iter().enumerate() {
                                match como_numero(t, coma) {
                                    Some((v, true)) => hoja.write_number_with_format(fila, j as u16, v, &pct)?,
                                    Some((v, _)) => hoja.write_number_with_format(fila, j as u16, v, if v.fract() == 0.0 && !t.contains(if coma { ',' } else { '.' }) { &entero } else { &dosdec })?,
                                    None => hoja.write_string_with_format(fila, j as u16, t, if k == 0 { &cab } else { &borde })?,
                                };
                            }
                            fila += 1;
                        }
                        fila += 1;
                    }
                    _ if solo && tablas > 0 => {}
                    Bloque::Titulo(_, t) => {
                        hoja.write_string_with_format(fila, 0, estructura::plano(t), &fuerte)?;
                        fila += 1;
                    }
                    Bloque::Parrafo(t) => {
                        hoja.write_string(fila, 0, estructura::plano(t))?;
                        fila += 1;
                    }
                    Bloque::Lista { marca, tramos } => {
                        hoja.write_string(fila, 0, format!("{} {}", marca.as_deref().unwrap_or("•"), estructura::plano(tramos)))?;
                        fila += 1;
                    }
                }
            }
        }
        // Columnas legibles: el texto corrido de la primera no debe ensanchar la hoja.
        let mut anchos = [0usize; 64];
        for f in b.iter().flatten().filter_map(|x| if let Bloque::Tabla(f) = x { Some(f) } else { None }) {
            for (j, t) in f.iter().flat_map(|f| f.iter().enumerate()).filter(|x| x.0 < 64) {
                anchos[j] = anchos[j].max(t.chars().count());
            }
        }
        for h in lib.worksheets_mut() {
            for (j, a) in anchos.iter().enumerate().filter(|x| *x.1 > 0) {
                h.set_column_width(j as u16, (*a as f64 + 3.0).clamp(9.0, 50.0))?;
            }
        }
        let s = c.destino(ruta, "", "xlsx")?;
        lib.save(&s)?;
        r.push(s);
    }
    Ok(r)
}

fn xml(t: &str) -> String {
    let limpio: String = t.chars().filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}')).collect();
    limpio.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn empaquetar(s: &Path, partes: Vec<(String, Vec<u8>)>) -> Result<()> {
    let mut z = zip::ZipWriter::new(std::fs::File::create(s)?);
    let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, d) in partes {
        z.start_file(n, o)?;
        z.write_all(&d)?;
    }
    z.finish()?;
    Ok(())
}

const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn a_word(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let propio = c.op.texto("motor", "word") == "propio";
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &format!("Convirtiendo {}", nombre(ruta)));
        let b = preparar(c, ruta)?;
        let s = c.destino(ruta, "", "docx")?;
        if !propio && sistema::word_abre_pdf() {
            let t = Temporal::nueva()?;
            let f = t.0.join("entrada.pdf");
            std::fs::write(&f, &b)?;
            match sistema::office("word", "docx", &f, &s) {
                Ok(()) => {
                    r.push(s);
                    continue;
                }
                Err(x) => c.avisar(format!("Word no ha podido convertir {} ({x}). Se ha usado el conversor de {}, con un formato más sencillo", nombre(ruta), crate::NOMBRE)),
            }
        }
        let b = con_bloques(b)?;
        aviso_sin_texto(c, ruta, b.iter().all(Vec::is_empty));
        docx(&b, &s)?;
        r.push(s);
    }
    Ok(r)
}

/// Escribe un .docx sencillo a partir de la estructura.
pub fn docx(pags: &[Vec<Bloque>], s: &Path) -> Result<()> {
    let correr = |v: &[Tramo]| -> String {
        v.iter()
            .map(|t| format!("<w:r><w:rPr>{}{}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", if t.negrita { "<w:b/>" } else { "" }, if t.cursiva { "<w:i/>" } else { "" }, xml(&t.t)))
            .collect()
    };
    let mut o = format!("{CAB}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>");
    for (i, p) in pags.iter().enumerate() {
        if i > 0 {
            o.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
        for b in p {
            match b {
                Bloque::Titulo(n, t) => { let _ = write!(o, "<w:p><w:pPr><w:pStyle w:val=\"Titulo{}\"/></w:pPr>{}</w:p>", (*n).clamp(1, 4), correr(t)); }
                Bloque::Parrafo(t) => { let _ = write!(o, "<w:p>{}</w:p>", correr(t)); }
                Bloque::Lista { marca, tramos } => {
                    let _ = write!(o, "<w:p><w:pPr><w:ind w:left=\"567\" w:hanging=\"283\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r><w:r><w:tab/></w:r>{}</w:p>", xml(marca.as_deref().unwrap_or("•")), correr(tramos));
                }
                Bloque::Tabla(f) => {
                    o.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>");
                    for l in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                        let _ = write!(o, "<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>");
                    }
                    o.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
                    o.push_str(&"<w:gridCol/>".repeat(f.first().map_or(1, Vec::len)));
                    o.push_str("</w:tblGrid>");
                    for fila in f {
                        o.push_str("<w:tr>");
                        for x in fila {
                            let _ = write!(o, "<w:tc><w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>", xml(x));
                        }
                        o.push_str("</w:tr>");
                    }
                    o.push_str("</w:tbl><w:p/>");
                }
            }
        }
    }
    o.push_str("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    let mut est = format!("{CAB}<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>");
    for (n, t) in [(1, 36), (2, 30), (3, 26), (4, 23)] {
        let _ = write!(est, "<w:style w:type=\"paragraph\" w:styleId=\"Titulo{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{t}\"/></w:rPr></w:style>", n - 1);
    }
    est.push_str("</w:styles>");
    let ct = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    empaquetar(s, vec![
        ("[Content_Types].xml".into(), format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{ct}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{ct}.styles+xml\"/></Types>").into_bytes()),
        ("_rels/.rels".into(), format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>").into_bytes()),
        ("word/_rels/document.xml.rels".into(), format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/styles\" Target=\"styles.xml\"/></Relationships>").into_bytes()),
        ("word/document.xml".into(), o.into_bytes()),
        ("word/styles.xml".into(), est.into_bytes()),
    ])
}

struct Diapositiva {
    fondo: Vec<u8>,
    cajas: Vec<Vec<Linea>>,
    w: f32,
    h: f32,
}

pub fn a_powerpoint(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for ruta in e {
        let b = preparar(c, ruta)?;
        let mut ds = Vec::new();
        {
            let _g = vista::cerrojo();
            let d = vista::abrir_bytes(b, None)?;
            let total = d.pages().len() as usize;
            for (n, mut p) in d.pages().iter().enumerate() {
                c.progreso(n, total, &format!("Diapositiva {}", n + 1));
                let todas = vista::palabras(&p);
                // Se quita el texto del fondo; lo que no se pueda quitar se deja dibujado y no se duplica.
                for k in (0..p.objects().len()).rev() {
                    if p.objects().get(k).is_ok_and(|o| o.as_text_object().is_some()) {
                        let _ = p.objects_mut().remove_object_at_index(k);
                    }
                }
                let _ = p.regenerate_content();
                let quedan = vista::palabras(&p);
                let libres: Vec<_> = todas.into_iter().filter(|w| !quedan.iter().any(|q| (q.x - w.x).abs() < 1.0 && (q.y - w.y).abs() < 1.0 && q.t == w.t)).collect();
                let im = vista::pintar(&p, 150.0)?.to_rgb8();
                let mut fondo = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut fondo, 88).encode_image(&im)?;
                let cajas = vista::cajas(vista::lineas(libres, 1.3));
                ds.push(Diapositiva { fondo, cajas, w: p.width().value, h: p.height().value });
            }
        }
        aviso_sin_texto(c, ruta, ds.iter().all(|d| d.cajas.is_empty()));
        let s = c.destino(ruta, "", "pptx")?;
        pptx(&ds, &s)?;
        r.push(s);
    }
    Ok(r)
}

fn pptx(ds: &[Diapositiva], s: &Path) -> Result<()> {
    const EMU: f32 = 12700.0;
    const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
    const GRUPO: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";
    let (w0, h0) = (ds[0].w, ds[0].h);
    let rels = |v: &[(&str, String)]| -> Vec<u8> {
        let l: String = v.iter().enumerate().map(|(i, (t, d))| format!("<Relationship Id=\"rId{}\" Type=\"{REL}/{t}\" Target=\"{d}\"/>", i + 1)).collect();
        format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{l}</Relationships>").into_bytes()
    };
    let mut partes: Vec<(String, Vec<u8>)> = Vec::new();
    let (mut tipos, mut lista) = (String::new(), String::new());
    let mut pres = vec![("slideMaster", "slideMasters/slideMaster1.xml".to_string())];
    for (i, d) in ds.iter().enumerate() {
        let n = i + 1;
        // Todas las diapositivas comparten tamaño: las páginas distintas se encajan centradas.
        let k = (w0 / d.w).min(h0 / d.h);
        let (ox, oy) = ((w0 - d.w * k) / 2.0, (h0 - d.h * k) / 2.0);
        let emu = |v: f32| (v * EMU).round() as i64;
        let mut x = format!("{CAB}<p:sld {NS}><p:cSld><p:spTree>{GRUPO}<p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"Fondo\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>", emu(ox), emu(oy), emu(d.w * k), emu(d.h * k));
        for (j, caja) in d.cajas.iter().enumerate() {
            let cx = caja.iter().map(|l| l.x).fold(f32::MAX, f32::min);
            let cw = caja.iter().map(|l| l.x + l.w).fold(0.0, f32::max) - cx;
            let arriba = caja[0].base - caja[0].tam * 0.95;
            let abajo = caja.last().unwrap().base + caja.last().unwrap().tam * 0.3;
            let inter = if caja.len() > 1 { (caja.last().unwrap().base - caja[0].base) / (caja.len() - 1) as f32 } else { caja[0].tam * 1.2 };
            let _ = write!(x, "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"Texto {}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr><a:lnSpc><a:spcPts val=\"{}\"/></a:lnSpc></a:pPr>", j + 3, j + 1, emu(ox + cx * k), emu(oy + arriba * k), emu(cw * k + 4.0), emu((abajo - arriba) * k), (inter * k * 100.0).round() as i64);
            for (q, l) in caja.iter().enumerate() {
                if q > 0 {
                    x.push_str("<a:br/>");
                }
                let mut grupos: Vec<(&vista::Palabra, String)> = Vec::new();
                for p in &l.palabras {
                    match grupos.last_mut() {
                        Some((u, t)) if u.negrita == p.negrita && u.cursiva == p.cursiva && u.color == p.color && u.fuente == p.fuente => {
                            t.push(' ');
                            t.push_str(&p.t);
                        }
                        Some((_, t)) => {
                            t.push(' ');
                            grupos.push((p, p.t.clone()));
                        }
                        None => grupos.push((p, p.t.clone())),
                    }
                }
                for (p, t) in grupos {
                    let _ = write!(x, "<a:r><a:rPr lang=\"es-ES\" sz=\"{}\" b=\"{}\" i=\"{}\"><a:solidFill><a:srgbClr val=\"{:02X}{:02X}{:02X}\"/></a:solidFill><a:latin typeface=\"{}\"/></a:rPr><a:t>{}</a:t></a:r>", ((p.tam * k * 100.0).round() as i64).max(100), p.negrita as u8, p.cursiva as u8, p.color[0], p.color[1], p.color[2], xml(&familia(&p.fuente)), xml(&t));
                }
            }
            x.push_str("</a:p></p:txBody></p:sp>");
        }
        x.push_str("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>");
        partes.push((format!("ppt/slides/slide{n}.xml"), x.into_bytes()));
        partes.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("image", format!("../media/fondo{n}.jpg"))])));
        partes.push((format!("ppt/media/fondo{n}.jpg"), d.fondo.clone()));
        let _ = write!(tipos, "<Override PartName=\"/ppt/slides/slide{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>");
        let _ = write!(lista, "<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + i, n + 1);
        pres.push(("slide", format!("slides/slide{n}.xml")));
    }
    let ct = "application/vnd.openxmlformats-officedocument";
    let emu = |v: f32| ((v * EMU).round() as i64).clamp(914_400, 51_206_400);
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let tema = format!("{CAB}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"PDFlamingo\"><a:themeElements><a:clrScheme name=\"PDFlamingo\"><a:dk1><a:srgbClr val=\"000000\"/></a:dk1><a:lt1><a:srgbClr val=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"44546A\"/></a:dk2><a:lt2><a:srgbClr val=\"E7E6E6\"/></a:lt2><a:accent1><a:srgbClr val=\"C8342C\"/></a:accent1><a:accent2><a:srgbClr val=\"ED7D31\"/></a:accent2><a:accent3><a:srgbClr val=\"A5A5A5\"/></a:accent3><a:accent4><a:srgbClr val=\"FFC000\"/></a:accent4><a:accent5><a:srgbClr val=\"5B9BD5\"/></a:accent5><a:accent6><a:srgbClr val=\"70AD47\"/></a:accent6><a:hlink><a:srgbClr val=\"0563C1\"/></a:hlink><a:folHlink><a:srgbClr val=\"954F72\"/></a:folHlink></a:clrScheme><a:fontScheme name=\"PDFlamingo\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"PDFlamingo\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>", format!("<a:ln w=\"9525\">{fill}</a:ln>").repeat(3), "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3));
    partes.splice(0..0, [
        ("[Content_Types].xml".to_string(), format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{ct}.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"{ct}.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"{ct}.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"{ct}.theme+xml\"/>{tipos}</Types>").into_bytes()),
        ("_rels/.rels".into(), rels(&[("officeDocument", "ppt/presentation.xml".into())])),
        ("ppt/presentation.xml".into(), format!("{CAB}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{lista}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>", emu(w0), emu(h0)).into_bytes()),
        ("ppt/_rels/presentation.xml.rels".into(), rels(&pres)),
        ("ppt/slideMasters/slideMaster1.xml".into(), format!("{CAB}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GRUPO}</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>").into_bytes()),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), rels(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("theme", "../theme/theme1.xml".into())])),
        ("ppt/slideLayouts/slideLayout1.xml".into(), format!("{CAB}<p:sldLayout {NS} type=\"blank\"><p:cSld name=\"En blanco\"><p:spTree>{GRUPO}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>").into_bytes()),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), rels(&[("slideMaster", "../slideMasters/slideMaster1.xml".into())])),
        ("ppt/theme/theme1.xml".into(), tema.into_bytes()),
    ]);
    empaquetar(s, partes)
}

/// «ABCDEF+Calibri-Bold» → «Calibri».
fn familia(f: &str) -> String {
    let f = f.split_once('+').map_or(f, |x| x.1);
    let f = f.split([',', '-']).next().unwrap_or(f);
    let f = f.trim_end_matches("MT").trim_end_matches("PS");
    match f {
        "TimesNewRoman" | "Times" => "Times New Roman".into(),
        "CourierNew" => "Courier New".into(),
        "Helvetica" | "" => "Arial".into(),
        x => x.to_string(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn numeros() {
        assert_eq!(como_numero("1.250,50 €", true), Some((1250.5, false)));
        assert_eq!(como_numero("1,250.50", false), Some((1250.5, false)));
        assert_eq!(como_numero("12 %", true), Some((0.12, true)));
        assert_eq!(como_numero("-3", true), Some((-3.0, false)));
        assert_eq!(como_numero("612345678", true), None);
        assert_eq!(como_numero("007", true), None);
        assert_eq!(como_numero("12/03/2026", true), None);
        assert_eq!(como_numero("1.2.3", true), None);
        assert_eq!(como_numero("Mesa", true), None);
    }
}
