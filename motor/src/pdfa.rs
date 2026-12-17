//! Conversión a PDF/A y comprobación de conformidad.
//! Las páginas que no se pueden adaptar sin riesgo (fuentes sin incrustar, CMYK...) se convierten
//! en imagen con su texto invisible: se ven igual y siguen siendo buscables.
use crate::comun::*;
use crate::dibujo::{imagen, leer_fuente, Capa, Pintor};
use crate::vista;
use anyhow::{anyhow, bail, Context, Result};
use lopdf::{content::Content, dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
struct Nivel {
    parte: u8,
    letra: char,
}

fn nivel(t: &str) -> Result<Nivel> {
    let t = t.to_lowercase().replace("pdfa-", "").replace("pdf/a-", "");
    let mut c = t.chars();
    match (c.next(), c.next(), c.next()) {
        (Some(p @ '1'..='3'), Some(l @ ('a' | 'b' | 'u')), None) if !(p == '1' && l == 'u') => Ok(Nivel { parte: p as u8 - b'0', letra: l }),
        _ => bail!("Nivel PDF/A desconocido: {t}"),
    }
}

/// Todos los diccionarios de fuentes accesibles desde una página, también a través de formularios y anotaciones.
fn recursos(d: &Document, pag: ObjectId) -> Vec<(Dictionary, Vec<u8>)> {
    let mut r = Vec::new();
    let mut vistos = HashSet::new();
    let mut cola: Vec<(Dictionary, Vec<u8>)> = vec![(heredado(d, pag, b"Resources").and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default(), d.get_page_content(pag))];
    let mut formas: Vec<ObjectId> = Vec::new();
    if let Ok(an) = d.get_page_annotations(pag) {
        for a in an {
            if let Ok(n) = d.get_dict_in_dict(a, b"AP").and_then(|ap| ap.get(b"N")) {
                match n {
                    Object::Reference(id) if d.get_object(*id).is_ok_and(|o| o.as_stream().is_ok()) => formas.push(*id),
                    o => {
                        if let Ok((_, Object::Dictionary(x))) = d.dereference(o) {
                            formas.extend(x.iter().filter_map(|e| e.1.as_reference().ok()));
                        }
                    }
                }
            }
        }
    }
    loop {
        while let Some(id) = formas.pop() {
            if !vistos.insert(id) {
                continue;
            }
            if let Ok(s) = d.get_object(id).and_then(Object::as_stream) {
                let res = d.get_dict_in_dict(&s.dict, b"Resources").cloned().unwrap_or_default();
                cola.push((res, s.decompressed_content().unwrap_or_else(|_| s.content.clone())));
            }
        }
        let Some((res, cont)) = cola.pop() else { return r };
        for k in [&b"XObject"[..], b"Pattern"] {
            if let Ok(x) = d.get_dict_in_dict(&res, k) {
                formas.extend(x.iter().filter_map(|e| e.1.as_reference().ok()).filter(|i| d.get_object(*i).is_ok_and(|o| o.as_stream().is_ok_and(|s| !matches!(s.dict.get(b"Subtype"), Ok(Object::Name(t)) if t == b"Image")))));
            }
        }
        r.push((res, cont));
    }
}

fn fuentes(d: &Document, pag: ObjectId) -> Vec<(Option<ObjectId>, Dictionary)> {
    let mut r = Vec::new();
    for (res, _) in recursos(d, pag) {
        if let Ok(f) = d.get_dict_in_dict(&res, b"Font") {
            for (_, v) in f.iter() {
                if let Ok((id, Object::Dictionary(x))) = d.dereference(v) {
                    r.push((id, x.clone()));
                }
            }
        }
    }
    r
}

fn incrustada(d: &Document, f: &Dictionary) -> bool {
    let tipo = f.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
    if tipo == b"Type3" {
        return true;
    }
    let desc = if tipo == b"Type0" {
        let Some(h) = f.get(b"DescendantFonts").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok()).and_then(|a| a.first()).and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok()) else { return false };
        d.get_dict_in_dict(h, b"FontDescriptor")
    } else {
        d.get_dict_in_dict(f, b"FontDescriptor")
    };
    desc.is_ok_and(|x| x.has(b"FontFile") || x.has(b"FontFile2") || x.has(b"FontFile3"))
}

/// Motivo por el que una página no se puede conservar tal cual, si lo hay.
fn problema(d: &Document, pag: ObjectId, parte: u8) -> Option<&'static str> {
    if fuentes(d, pag).iter().any(|f| !incrustada(d, &f.1)) {
        return Some("fuentes sin incrustar");
    }
    let es_cmyk = |o: &Object| -> bool {
        match d.dereference(o) {
            Ok((_, Object::Name(n))) => n == b"DeviceCMYK",
            Ok((_, Object::Array(a))) => a.iter().skip(1).take(3).any(|x| matches!(d.dereference(x), Ok((_, Object::Name(n))) if n == b"DeviceCMYK")) ,
            _ => false,
        }
    };
    for (res, cont) in recursos(d, pag) {
        if let Ok(c) = d.get_dict_in_dict(&res, b"ColorSpace") {
            if c.iter().any(|e| es_cmyk(e.1)) {
                return Some("colores CMYK");
            }
        }
        if let Ok(x) = d.get_dict_in_dict(&res, b"XObject") {
            for s in x.iter().filter_map(|e| d.dereference(e.1).ok()?.1.as_stream().ok()) {
                if s.dict.get(b"ColorSpace").is_ok_and(es_cmyk) {
                    return Some("colores CMYK");
                }
                if parte == 1 && (s.dict.has(b"SMask") || s.dict.has(b"Group")) {
                    return Some("transparencias");
                }
                if parte == 1 && s.filters().is_ok_and(|f| f.contains(&&b"JPXDecode"[..])) {
                    return Some("imágenes JPEG 2000");
                }
                if matches!(s.dict.get(b"Subtype"), Ok(Object::Name(t)) if t == b"PS") {
                    return Some("código PostScript");
                }
            }
        }
        if parte == 1 {
            if let Ok(g) = d.get_dict_in_dict(&res, b"ExtGState") {
                for e in g.iter().filter_map(|e| d.dereference(e.1).ok()?.1.as_dict().ok()) {
                    let baja = [&b"ca"[..], b"CA"].iter().any(|k| e.get(k).ok().and_then(|v| numero(d, v)).is_some_and(|v| v < 1.0));
                    if baja || e.get(b"SMask").is_ok_and(|s| !matches!(s, Object::Name(n) if n == b"None")) {
                        return Some("transparencias");
                    }
                }
            }
        }
        if let Ok(c) = Content::decode(&cont) {
            if c.operations.iter().any(|o| matches!(o.operator.as_str(), "k" | "K") || matches!(o.operator.as_str(), "cs" | "CS") && o.operands.first().is_some_and(es_cmyk)) {
                return Some("colores CMYK");
            }
        }
    }
    None
}

/// Incrusta Arial, Times o Courier en lugar de las fuentes estándar sin incrustar con codificación WinAnsi.
fn incrustar_estandar(d: &mut Document) -> Result<()> {
    let mut hechas: BTreeMap<&'static str, ObjectId> = BTreeMap::new();
    let ids: Vec<ObjectId> = d.objects.iter().filter(|(_, o)| matches!(o, Object::Dictionary(f) if f.has_type(b"Font"))).map(|x| *x.0).collect();
    for id in ids {
        let f = d.get_dictionary(id)?.clone();
        let tipo = f.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"").to_vec();
        if incrustada(d, &f) || !(tipo == b"Type1" || tipo == b"TrueType") || !matches!(f.get(b"Encoding"), Ok(Object::Name(n)) if n == b"WinAnsiEncoding") {
            continue;
        }
        let n = String::from_utf8_lossy(f.get(b"BaseFont").and_then(Object::as_name).unwrap_or(b"")).to_lowercase();
        if n.contains("symbol") || n.contains("dingbat") || !["helvetica", "arial", "times", "courier"].iter().any(|k| n.contains(k)) {
            continue;
        }
        let arch = crate::dibujo::archivo_fuente(&n, n.contains("bold"), n.contains("italic") || n.contains("oblique"));
        let Some(datos) = leer_fuente(arch) else { continue };
        let cara = ttf_parser::Face::parse(&datos, 0).map_err(|e| anyhow!("{e}"))?;
        let k = 1000.0 / cara.units_per_em() as f32;
        let desc = match hechas.get(arch) {
            Some(x) => *x,
            None => {
                let largo = datos.len() as i64;
                let a = d.add_object(Stream::new(dictionary! {"Length1" => largo}, datos.clone()));
                let b = cara.global_bounding_box();
                let ps = nombre_ps(&cara);
                let x = d.add_object(dictionary! {
                    "Type" => "FontDescriptor", "FontName" => Object::Name(ps), "Flags" => 32, "FontFile2" => a, "StemV" => 80,
                    "FontBBox" => arr(&[b.x_min as f32 * k, b.y_min as f32 * k, b.x_max as f32 * k, b.y_max as f32 * k]), "ItalicAngle" => real(cara.italic_angle()),
                    "Ascent" => real(cara.ascender() as f32 * k), "Descent" => real(cara.descender() as f32 * k), "CapHeight" => real(cara.capital_height().unwrap_or(700) as f32 * k),
                });
                hechas.insert(arch, x);
                x
            }
        };
        let w: Vec<Object> = (32u8..=255).map(|c| real(cara.glyph_index(winansi(c)).and_then(|g| cara.glyph_hor_advance(g)).unwrap_or(0) as f32 * k)).collect();
        let m = d.get_dictionary_mut(id)?;
        m.set("Subtype", "TrueType");
        m.set("BaseFont", Object::Name(nombre_ps(&cara)));
        m.set("FontDescriptor", desc);
        m.set("FirstChar", 32);
        m.set("LastChar", 255);
        m.set("Widths", w);
    }
    Ok(())
}

fn nombre_ps(c: &ttf_parser::Face) -> Vec<u8> {
    c.names().into_iter().filter(|x| x.name_id == ttf_parser::name_id::POST_SCRIPT_NAME).find_map(|x| x.to_string()).unwrap_or_else(|| "Arial".into()).into_bytes()
}

fn winansi(c: u8) -> char {
    const T: [u16; 32] = [0x20AC, 0x2022, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x2022, 0x017D, 0x2022, 0x2022, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x2022, 0x017E, 0x0178];
    match c {
        0x80..=0x9F => char::from_u32(T[c as usize - 0x80] as u32).unwrap(),
        0x7F => '\u{2022}',
        _ => c as char,
    }
}

pub fn convertir(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let pedido = nivel(&c.op.texto("nivel", "2b"))?;
    let mut r = Vec::new();
    for ruta in e {
        let mut d = c.cargar(ruta)?;
        let mut n = pedido;
        let etiquetado = d.catalog()?.has(b"StructTreeRoot") && d.catalog()?.get(b"MarkInfo").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok()).is_some_and(|m| matches!(m.get(b"Marked"), Ok(Object::Boolean(true))));
        if n.letra == 'a' && !etiquetado {
            if !c.op.bool("bajar_nivel", true) {
                bail!("{}: el nivel A exige un PDF etiquetado y este no lo está", nombre(ruta));
            }
            n.letra = if n.parte == 1 { 'b' } else { 'u' };
            c.avisar(format!("{}: no está etiquetado; se ha usado PDF/A-{}{} en lugar de {}a", nombre(ruta), n.parte, n.letra, n.parte));
        }
        incrustar_estandar(&mut d)?;
        limpiar(&mut d, n.parte, c)?;
        let idx = d.get_pages();
        let malas: Vec<(u32, ObjectId, &str)> = idx.iter().filter_map(|(k, id)| Some((*k, *id, problema(&d, *id, n.parte)?))).collect();
        if !malas.is_empty() {
            let motivos: HashSet<&str> = malas.iter().map(|m| m.2).collect();
            c.avisar(format!("{}: {} de {} páginas se han convertido en imagen por {} (el texto sigue siendo buscable)", nombre(ruta), malas.len(), idx.len(), motivos.into_iter().collect::<Vec<_>>().join(" y ")));
            if n.letra == 'a' {
                n.letra = if n.parte == 1 { 'b' } else { 'u' };
            }
            a_imagen(&mut d, &malas, c)?;
        }
        if n.letra == 'u' && idx.values().flat_map(|p| fuentes(&d, *p)).any(|f| matches!(f.1.get(b"Subtype"), Ok(Object::Name(t)) if t == b"Type0") && !f.1.has(b"ToUnicode")) {
            n.letra = 'b';
            c.avisar(format!("{}: alguna fuente no indica su texto Unicode; se ha usado el nivel B", nombre(ruta)));
        }
        if n.letra != 'a' {
            let cat = d.catalog_mut()?;
            cat.remove(b"StructTreeRoot");
            cat.remove(b"MarkInfo");
        }
        metadatos(&mut d, n, ruta)?;
        let b = guardar_a(&mut d, n.parte)?;
        let f = comprobar(&b, n)?;
        if !f.is_empty() {
            bail!("{}: el resultado no cumple PDF/A-{}{}: {}", nombre(ruta), n.parte, n.letra, f.join("; "));
        }
        let s = c.destino(ruta, &format!("_pdfa-{}{}", n.parte, n.letra), "pdf")?;
        std::fs::write(&s, b)?;
        r.push(s);
    }
    Ok(r)
}

fn guardar_a(d: &mut Document, parte: u8) -> Result<Vec<u8>> {
    d.version = if parte == 1 { "1.4" } else { "1.7" }.into();
    a_bytes(d)
}

fn limpiar(d: &mut Document, parte: u8, c: &Ctx) -> Result<()> {
    if d.catalog()?.get(b"AcroForm").ok().and_then(|o| d.dereference(o).ok()).is_some_and(|o| o.1.as_dict().is_ok_and(|f| f.has(b"XFA"))) {
        c.avisar("Se ha quitado el formulario XFA, que PDF/A no permite");
    }
    let adjuntos = d.objects.values().any(|o| matches!(o, Object::Dictionary(x) if x.has(b"EF")));
    if adjuntos && parte < 3 {
        c.avisar("Se han quitado los archivos adjuntos: solo PDF/A-3 los admite");
    }
    const PROHIBIDAS: [&[u8]; 14] = [b"Launch", b"Sound", b"Movie", b"ResetForm", b"ImportData", b"JavaScript", b"Hide", b"SetOCGState", b"Rendition", b"Trans", b"GoTo3DView", b"NOP", b"SetState", b"RichMediaExecute"];
    let ids: Vec<ObjectId> = d.objects.keys().copied().collect();
    for id in ids {
        let es_accion = |o: &Object, d: &Document| d.dereference(o).ok().and_then(|o| o.1.as_dict().ok()).is_some_and(|a| a.get(b"S").and_then(Object::as_name).is_ok_and(|s| PROHIBIDAS.contains(&s)));
        let (mut quita_a, mut con_lzw) = (false, None);
        if let Ok(x) = d.get_object(id) {
            let dic = match x {
                Object::Dictionary(x) => Some(x),
                Object::Stream(s) => {
                    if s.filters().is_ok_and(|f| f.contains(&&b"LZWDecode"[..])) {
                        con_lzw = s.decompressed_content().ok();
                    }
                    Some(&s.dict)
                }
                _ => None,
            };
            quita_a = dic.and_then(|x| x.get(b"A").ok()).is_some_and(|a| es_accion(a, d));
        }
        match d.get_object_mut(id)? {
            Object::Stream(s) => {
                for k in [&b"F"[..], b"FFilter", b"FDecodeParms", b"OPI", b"Alternates", b"PieceInfo"] {
                    s.dict.remove(k);
                }
                if s.dict.has(b"Interpolate") {
                    s.dict.set("Interpolate", false);
                }
                if let Some(b) = con_lzw {
                    s.dict.remove(b"DecodeParms");
                    s.dict.remove(b"Filter");
                    s.set_plain_content(b);
                }
            }
            Object::Dictionary(x) => {
                x.remove(b"AA");
                x.remove(b"PieceInfo");
                if quita_a {
                    x.remove(b"A");
                }
                if parte < 3 {
                    x.remove(b"EF");
                } else if x.has(b"EF") {
                    if !x.has(b"AFRelationship") {
                        x.set("AFRelationship", "Unspecified");
                    }
                    if !x.has(b"UF") {
                        if let Ok(f) = x.get(b"F").cloned() {
                            x.set("UF", f);
                        }
                    }
                }
                if x.has_type(b"ExtGState") {
                    for k in [&b"TR"[..], b"TR2", b"HTP", b"HT"] {
                        x.remove(k);
                    }
                }
            }
            _ => {}
        }
    }
    let cat_id = d.trailer.get(b"Root")?.as_reference()?;
    let cat = d.get_dictionary_mut(cat_id)?;
    for k in [&b"OpenAction"[..], b"AA", b"Perms", b"Requirements", b"NeedsRendering"] {
        cat.remove(k);
    }
    if d.catalog()?.has(b"Names") {
        let n = sub_dic(d, cat_id, b"Names")?;
        n.remove(b"JavaScript");
        n.remove(b"AlternatePresentations");
        if parte < 3 {
            n.remove(b"EmbeddedFiles");
        }
    }
    if d.catalog()?.has(b"AcroForm") {
        let f = sub_dic(d, cat_id, b"AcroForm")?;
        f.remove(b"XFA");
        f.remove(b"NeedAppearances");
    }
    if d.catalog()?.has(b"OCProperties") {
        if parte == 1 {
            d.catalog_mut()?.remove(b"OCProperties");
        } else {
            let mut oc = d.catalog()?.get(b"OCProperties").and_then(|o| d.dereference(o))?.1.as_dict()?.clone();
            if let Some(mut k) = oc.get(b"D").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok().cloned()) {
                k.remove(b"AS");
                if !k.has(b"Name") {
                    k.set("Name", cadena("Capas"));
                }
                oc.set("D", k);
            }
            oc.remove(b"Configs");
            d.catalog_mut()?.set("OCProperties", oc);
        }
    }
    // Anotaciones: fuera las multimedia; el resto se marca como imprimible.
    for pag in d.get_pages().into_values() {
        let Some(l) = d.get_dictionary(pag)?.get(b"Annots").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()) else { continue };
        let mut q = Vec::new();
        for a in l {
            let Ok((id, Object::Dictionary(x))) = d.dereference(&a) else { continue };
            let t = x.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"").to_vec();
            let mala = matches!(&t[..], b"Sound" | b"Movie" | b"Screen" | b"3D" | b"RichMedia" | b"" | b"TrapNet" | b"Watermark") || t == b"FileAttachment" && parte < 3;
            let sin_ap = t != b"Link" && t != b"Popup" && !x.has(b"AP");
            if mala || sin_ap {
                continue;
            }
            let mut x = x.clone();
            x.set("F", (x.get(b"F").and_then(Object::as_i64).unwrap_or(0) | 4) & !(1 | 2 | 32 | 256));
            if t == b"Widget" {
                x.remove(b"A");
            }
            if parte == 1 {
                x.remove(b"CA");
            }
            // La apariencia solo puede tener la clave N.
            if let Some(ap) = x.get(b"AP").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok()).and_then(|m| m.get(b"N").ok()).cloned() {
                x.set("AP", dictionary! {"N" => ap});
            }
            match id {
                Some(id) => {
                    d.set_object(id, x);
                    q.push(id.into());
                }
                None => q.push(Object::Dictionary(x)),
            }
        }
        let p = d.get_dictionary_mut(pag)?;
        p.remove(b"PresSteps");
        p.remove(b"Trans");
        if q.is_empty() { p.remove(b"Annots"); } else { p.set("Annots", q); }
    }
    Ok(())
}

fn a_imagen(d: &mut Document, malas: &[(u32, ObjectId, &str)], c: &Ctx) -> Result<()> {
    let b = a_bytes(&mut d.clone())?;
    let mut p = Pintor::default();
    for (i, (n, id, _)) in malas.iter().enumerate() {
        c.progreso(i, malas.len(), &format!("Adaptando la página {n}"));
        let (im, pal, w, h) = {
            let _g = vista::cerrojo();
            let doc = vista::abrir_bytes(b.clone(), None)?;
            let pg = doc.pages().get((*n as i32 - 1) as _).map_err(|e| anyhow!("{e}"))?;
            (vista::pintar(&pg, 220.0)?, vista::palabras(&pg), pg.width().value, pg.height().value)
        };
        let padre = d.get_dictionary(*id)?.get(b"Parent")?.clone();
        // Se conservan los enlaces; los campos ya están dibujados en la imagen.
        let g = Geo::de(d, *id);
        let mut enlaces = Vec::new();
        for a in d.get_dictionary(*id)?.get(b"Annots").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default() {
            if let Ok((_, Object::Dictionary(x))) = d.dereference(&a) {
                if let (Ok(b"Link"), Some(q)) = (x.get(b"Subtype").and_then(Object::as_name), x.get(b"Rect").ok().and_then(|o| rect(d, o))) {
                    let (p0, p1) = (g.a_visual(q[0], q[1]), g.a_visual(q[2], q[3]));
                    let mut x = x.clone();
                    x.set("Rect", arr(&[p0.0.min(p1.0), p0.1.min(p1.1), p0.0.max(p1.0), p0.1.max(p1.1)]));
                    x.remove(b"QuadPoints");
                    enlaces.push(Object::Dictionary(x));
                }
            }
        }
        let img = imagen(d, &im.to_rgb8().into(), Some(90))?;
        let mut nueva = dictionary! {"Type" => "Page", "Parent" => padre, "MediaBox" => arr(&[0.0, 0.0, w, h]), "Resources" => Dictionary::new()};
        if !enlaces.is_empty() {
            let ids: Vec<Object> = enlaces.into_iter().map(|x| d.add_object(x).into()).collect();
            nueva.set("Annots", ids);
        }
        d.set_object(*id, nueva);
        let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
        capa.imagen(img, 0.0, 0.0, w, h);
        for x in &pal {
            capa.invisible(d, &mut p, x.x, h - x.base, x.tam.max(1.0), x.w, 0.0, &x.t)?;
        }
        capa.aplicar(d, &mut p, *id, false)?;
    }
    p.cerrar(d)
}

fn metadatos(d: &mut Document, n: Nivel, ruta: &std::path::Path) -> Result<()> {
    let icc = include_bytes!("../../recursos/sRGB-v2-micro.icc").to_vec();
    let icc = d.add_object(Stream::new(dictionary! {"N" => 3}, icc));
    let oi = d.add_object(dictionary! {
        "Type" => "OutputIntent", "S" => "GTS_PDFA1", "OutputConditionIdentifier" => Object::string_literal("sRGB IEC61966-2.1"),
        "Info" => Object::string_literal("sRGB IEC61966-2.1"), "DestOutputProfile" => icc,
    });
    let info = d.trailer.get(b"Info").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok().cloned()).unwrap_or_default();
    let leer = |k: &[u8]| info.get(k).ok().and_then(|o| d.dereference(o).ok()).map(|o| de_cadena(o.1)).filter(|t| !t.trim().is_empty());
    let titulo = leer(b"Title").unwrap_or_else(|| ruta.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let autor = leer(b"Author");
    let ahora = chrono::Utc::now();
    let xml = |t: &str| t.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let iso = ahora.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let programa = crate::NOMBRE.replace('&', "&amp;").replace('<', "&lt;");
    let xmp = format!(
        "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\"><pdfaid:part>{}</pdfaid:part><pdfaid:conformance>{}</pdfaid:conformance><dc:format>application/pdf</dc:format><dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>{}<xmp:CreateDate>{iso}</xmp:CreateDate><xmp:ModifyDate>{iso}</xmp:ModifyDate><xmp:CreatorTool>{programa}</xmp:CreatorTool><pdf:Producer>{programa}</pdf:Producer></rdf:Description></rdf:RDF></x:xmpmeta>\n{}<?xpacket end=\"w\"?>",
        n.parte, n.letra.to_ascii_uppercase(), xml(&titulo), autor.as_ref().map(|a| format!("<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>", xml(a))).unwrap_or_default(), format!("{}\n", " ".repeat(99)).repeat(20)
    );
    let m = d.add_object(Stream::new(dictionary! {"Type" => "Metadata", "Subtype" => "XML"}, xmp.into_bytes()).with_compression(false));
    let f = ahora.format("D:%Y%m%d%H%M%SZ").to_string();
    let mut i = dictionary! {"Title" => cadena(&titulo), "Creator" => cadena(crate::NOMBRE), "Producer" => cadena(crate::NOMBRE), "CreationDate" => Object::string_literal(f.as_str()), "ModDate" => Object::string_literal(f.as_str())};
    if let Some(a) = autor {
        i.set("Author", cadena(&a));
    }
    let i = d.add_object(i);
    d.trailer.set("Info", i);
    let id = Object::String(rand::random::<[u8; 16]>().to_vec(), lopdf::StringFormat::Hexadecimal);
    d.trailer.set("ID", vec![id.clone(), id]);
    let cat = d.catalog_mut()?;
    cat.set("Metadata", m);
    cat.set("OutputIntents", vec![oi.into()]);
    cat.remove(b"Version");
    cat.remove(b"Extensions");
    if n.letra == 'a' && !cat.has(b"Lang") {
        cat.set("Lang", Object::string_literal("es-ES"));
    }
    Ok(())
}

/// Comprobación propia de los requisitos más importantes. No sustituye a un validador certificado.
fn comprobar(b: &[u8], n: Nivel) -> Result<Vec<String>> {
    let d = cargar_bytes(b, None)?;
    let mut f = Vec::new();
    let mut si = |malo: bool, t: &str| {
        if malo && !f.contains(&t.to_string()) {
            f.push(t.to_string());
        }
    };
    let cat = d.catalog()?;
    let xmp = cat.get(b"Metadata").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_stream().ok()).map(|s| String::from_utf8_lossy(&s.decompressed_content().unwrap_or_else(|_| s.content.clone())).into_owned()).unwrap_or_default();
    let dice = |k: &str| regex::Regex::new(&format!("pdfaid:{k}\\s*(?:=\\s*[\"']|>)\\s*(\\w+)")).ok().and_then(|r| Some(r.captures(&xmp)?[1].to_string()));
    si(dice("part") != Some(n.parte.to_string()), "los metadatos no declaran esa parte de PDF/A");
    let orden = |c: char| "bua".find(c.to_ascii_lowercase()).unwrap_or(0);
    si(dice("conformance").and_then(|c| c.chars().next()).is_none_or(|c| orden(c) < orden(n.letra)), "los metadatos no declaran ese nivel");
    si(!d.trailer.has(b"ID"), "falta el identificador del documento");
    si(d.was_encrypted() || d.trailer.has(b"Encrypt"), "está cifrado");
    si(!cat.get(b"OutputIntents").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok()).is_some_and(|a| !a.is_empty()), "falta el perfil de color de salida");
    si(cat.has(b"AA"), "contiene acciones automáticas");
    si(n.letra == 'a' && !cat.has(b"StructTreeRoot"), "no está etiquetado");
    for p in d.get_pages().into_values() {
        if let Some(m) = problema(&d, p, n.parte) {
            si(true, &format!("hay {m}"));
        }
    }
    for o in d.objects.values() {
        let x = match o {
            Object::Dictionary(x) => x,
            Object::Stream(s) => {
                si(s.filters().is_ok_and(|f| f.contains(&&b"LZWDecode"[..])), "usa compresión LZW");
                &s.dict
            }
            _ => continue,
        };
        si(matches!(x.get(b"S"), Ok(Object::Name(s)) if s == b"JavaScript" || s == b"Launch"), "contiene JavaScript o ejecuta programas");
        si(n.parte < 3 && x.has(b"EF"), "contiene archivos adjuntos");
    }
    Ok(f)
}

/// Comprueba si los archivos cumplen un nivel y lo explica en los avisos.
pub fn validar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let n = nivel(&c.op.texto("nivel", "2b"))?;
    let mut t = vec![(format!("Validación PDF/A-{}{}", n.parte, n.letra), 1u8)];
    for r in e {
        let f = comprobar(&std::fs::read(r)?, n).with_context(|| nombre(r))?;
        t.push((nombre(r), 2));
        if f.is_empty() {
            c.avisar(format!("{}: supera la comprobación de PDF/A-{}{}", nombre(r), n.parte, n.letra));
            t.push(("Supera la comprobación.".into(), 0));
        } else {
            c.avisar(format!("{}: no cumple PDF/A-{}{}: {}", nombre(r), n.parte, n.letra, f.join("; ")));
            t.extend(f.into_iter().map(|x| (format!("• {x}"), 0)));
        }
    }
    t.push(("Es una comprobación de los requisitos principales. Para una certificación formal usa un validador como veraPDF.".into(), 0));
    let s = c.destino_nombre("validacion_pdfa", "pdf")?;
    std::fs::write(&s, crate::firma::texto_a_pdf(&t)?)?;
    Ok(vec![s])
}
