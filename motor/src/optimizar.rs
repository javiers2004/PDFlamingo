//! Comprimir y reparar.
use crate::comun::*;
use crate::vista;
use anyhow::{bail, Result};
use image::{imageops::FilterType, DynamicImage, GrayImage, RgbImage};
use lopdf::{content::Content, Dictionary, Document, LoadOptions, Object, ObjectId};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

type Matriz = [f32; 6];

fn por(a: Matriz, b: Matriz) -> Matriz {
    [
        a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn matriz(doc: &Document, o: &[Object]) -> Option<Matriz> {
    let v: Vec<f32> = o.iter().filter_map(|x| numero(doc, x)).collect();
    v.try_into().ok()
}

/// Tamaño máximo en puntos con que se muestra cada imagen.
fn usos(doc: &Document) -> HashMap<ObjectId, (f32, f32)> {
    let mut r = HashMap::new();
    for id in doc.get_pages().into_values() {
        if let Some(Object::Dictionary(res)) = heredado(doc, id, b"Resources") {
            recorre(doc, &doc.get_page_content(id), &res, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &mut r, 0);
        }
    }
    r
}

fn recorre(doc: &Document, datos: &[u8], res: &Dictionary, base: Matriz, r: &mut HashMap<ObjectId, (f32, f32)>, prof: usize) {
    if prof > 6 {
        return;
    }
    let Ok(c) = Content::decode(datos) else { return };
    let Ok(xo) = doc.get_dict_in_dict(res, b"XObject") else { return };
    let mut m = base;
    let mut pila = Vec::new();
    for op in c.operations {
        match op.operator.as_str() {
            "q" => pila.push(m),
            "Q" => m = pila.pop().unwrap_or(base),
            "cm" => {
                if let Some(x) = matriz(doc, &op.operands) {
                    m = por(x, m);
                }
            }
            "Do" => {
                let Some(Object::Name(n)) = op.operands.first() else { continue };
                let Ok(id) = xo.get(n).and_then(Object::as_reference) else { continue };
                let Ok(s) = doc.get_object(id).and_then(Object::as_stream) else { continue };
                if matches!(s.dict.get(b"Subtype"), Ok(Object::Name(t)) if t == b"Form") {
                    let mf = s.dict.get(b"Matrix").ok().and_then(|o| o.as_array().ok()).and_then(|a| matriz(doc, a)).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                    let sub = doc.get_dict_in_dict(&s.dict, b"Resources").unwrap_or(res);
                    let datos = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
                    recorre(doc, &datos, sub, por(mf, m), r, prof + 1);
                } else {
                    let e = r.entry(id).or_insert((0.0, 0.0));
                    e.0 = e.0.max(m[0].hypot(m[1]));
                    e.1 = e.1.max(m[2].hypot(m[3]));
                }
            }
            _ => {}
        }
    }
}

/// Número de canales de un espacio de color sencillo (1 o 3), o nada si no conviene tocarlo.
fn canales(doc: &Document, d: &Dictionary) -> Option<u8> {
    match doc.dereference(d.get(b"ColorSpace").ok()?).ok()?.1 {
        Object::Name(n) => match &n[..] {
            b"DeviceRGB" | b"RGB" => Some(3),
            b"DeviceGray" | b"G" => Some(1),
            _ => None,
        },
        Object::Array(a) => match a.first()? {
            Object::Name(n) if n == b"ICCBased" => {
                let s = doc.dereference(a.get(1)?).ok()?.1.as_stream().ok()?;
                match s.dict.get(b"N").ok()?.as_i64().ok()? {
                    3 => Some(3),
                    1 => Some(1),
                    _ => None,
                }
            }
            Object::Name(n) if n == b"CalRGB" => Some(3),
            Object::Name(n) if n == b"CalGray" => Some(1),
            _ => None,
        },
        _ => None,
    }
}

pub fn leer_imagen(doc: &Document, id: ObjectId, minimo: u32) -> Option<(DynamicImage, u8, usize)> {
    let s = doc.get_object(id).ok()?.as_stream().ok()?;
    let d = &s.dict;
    if !matches!(d.get(b"Subtype"), Ok(Object::Name(t)) if t == b"Image") || d.has(b"ImageMask") || d.has(b"Decode") || d.has(b"Mask") {
        return None;
    }
    if d.get(b"BitsPerComponent").ok()?.as_i64().ok()? != 8 {
        return None;
    }
    let n = canales(doc, d)?;
    let (w, h) = (d.get(b"Width").ok()?.as_i64().ok()? as u32, d.get(b"Height").ok()?.as_i64().ok()? as u32);
    if w.saturating_mul(h) < minimo {
        return None;
    }
    let filtros: Vec<Vec<u8>> = s.filters().unwrap_or_default().into_iter().map(<[u8]>::to_vec).collect();
    let im = match filtros.iter().map(Vec::as_slice).collect::<Vec<_>>()[..] {
        [b"DCTDecode"] => {
            let im = image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()?;
            if im.color().channel_count() != n {
                return None;
            }
            im
        }
        [b"FlateDecode"] | [b"LZWDecode"] | [] => {
            let b = if filtros.is_empty() { s.content.clone() } else { s.decompressed_content().ok()? };
            let falta = (w as usize) * (h as usize) * n as usize;
            let b = b.get(..falta)?.to_vec();
            if n == 3 { DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, b)?) } else { DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, b)?) }
        }
        _ => return None,
    };
    Some((im, n, s.content.len()))
}

pub fn comprimir(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let nivel = c.op.texto("nivel", "recomendada");
    let (ppp, calidad) = match nivel.as_str() {
        "baja" => (None, 0),
        "recomendada" => (Some(150.0), 72),
        "extrema" => (Some(96.0), 42),
        n => bail!("Nivel de compresión desconocido: {n}"),
    };
    let mut r = Vec::new();
    for ruta in e {
        let mut d = c.cargar(ruta)?;
        let antes = std::fs::metadata(ruta)?.len() as usize;
        if let Some(ppp) = ppp {
            let u = usos(&d);
            let ids: Vec<ObjectId> = d.objects.keys().copied().collect();
            for (i, id) in ids.iter().enumerate() {
                if i % 50 == 0 {
                    c.progreso(i, ids.len(), &nombre(ruta));
                }
                let Some((im, n, peso)) = leer_imagen(&d, *id, 4096) else { continue };
                let (w, h) = (im.width() as f32, im.height() as f32);
                let (pw, ph) = u.get(id).copied().unwrap_or((w * 72.0 / ppp, h * 72.0 / ppp));
                // Escala que deja la imagen a la resolución pedida en su uso más grande.
                let f = ((pw * ppp / 72.0) / w).max((ph * ppp / 72.0) / h);
                let im = if f > 0.0 && f < 0.85 { im.resize_exact(((w * f) as u32).max(1), ((h * f) as u32).max(1), FilterType::Lanczos3) } else { im };
                let mut b = Vec::new();
                let mut cod = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, calidad);
                if n == 3 { cod.encode_image(&im.to_rgb8())? } else { cod.encode_image(&im.to_luma8())? }
                if b.len() * 100 < peso * 95 {
                    let s = d.get_object_mut(*id)?.as_stream_mut()?;
                    s.dict.set("Width", im.width() as i64);
                    s.dict.set("Height", im.height() as i64);
                    s.dict.set("Filter", "DCTDecode");
                    s.dict.remove(b"DecodeParms");
                    s.set_content(b);
                    s.allows_compression = false;
                }
            }
        }
        for o in d.objects.values_mut() {
            let dic = match o {
                Object::Dictionary(x) => x,
                Object::Stream(s) => &mut s.dict,
                _ => continue,
            };
            dic.remove(b"PieceInfo");
            dic.remove(b"Thumb");
        }
        if nivel == "extrema" {
            d.catalog_mut()?.remove(b"Metadata");
        }
        duplicados(&mut d);
        let b = a_bytes_compacto(&mut d)?;
        let s = c.destino(ruta, "_comprimido", "pdf")?;
        if b.len() < antes {
            std::fs::write(&s, &b)?;
            c.avisar(format!("{}: de {} a {} (−{} %)", nombre(ruta), tamano(antes), tamano(b.len()), 100 - b.len() * 100 / antes));
        } else {
            std::fs::copy(ruta, &s)?;
            c.avisar(format!("{} ya estaba optimizado: se conserva igual ({})", nombre(ruta), tamano(antes)));
        }
        r.push(s);
    }
    Ok(r)
}

pub fn tamano(b: usize) -> String {
    if b < 1_048_576 { format!("{:.0} KB", (b as f32 / 1024.0).max(1.0)) } else { format!("{:.1} MB", b as f32 / 1_048_576.0) }
}

/// Deja una sola copia de los flujos idénticos (logotipos y fuentes repetidos).
fn duplicados(d: &mut Document) {
    let mut vistos: HashMap<Vec<u8>, ObjectId> = HashMap::new();
    let mut cambio: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (id, o) in &d.objects {
        let Object::Stream(s) = o else { continue };
        if s.content.len() < 256 {
            continue;
        }
        let mut h = Sha256::new();
        h.update(format!("{:?}", s.dict));
        h.update(&s.content);
        match vistos.entry(h.finalize().to_vec()) {
            std::collections::hash_map::Entry::Occupied(v) => {
                cambio.insert(*id, *v.get());
            }
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(*id);
            }
        }
    }
    if cambio.is_empty() {
        return;
    }
    fn cambia(o: &mut Object, m: &HashMap<ObjectId, ObjectId>) {
        match o {
            Object::Reference(id) => {
                if let Some(n) = m.get(id) {
                    *id = *n;
                }
            }
            Object::Array(a) => a.iter_mut().for_each(|x| cambia(x, m)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, x)| cambia(x, m)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, x)| cambia(x, m)),
            _ => {}
        }
    }
    d.objects.values_mut().for_each(|o| cambia(o, &cambio));
}

pub fn reparar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for ruta in e {
        c.progreso(0, 1, &nombre(ruta));
        let datos = std::fs::read(ruta)?;
        let clave = c.clave();
        let mut candidatos: Vec<(usize, Vec<u8>, &str)> = Vec::new();
        let mut prueba = |b: Vec<u8>, via: &'static str| {
            let n = paginas_visibles(&b);
            if n > 0 {
                candidatos.push((n, b, via));
            }
        };
        if let Ok(mut d) = cargar_bytes(&datos, clave.as_deref()) {
            if let Ok(b) = a_bytes(&mut d) {
                prueba(b, "se ha reconstruido la estructura");
            }
        }
        let o = LoadOptions { password: clave.clone(), force_reconstruct: true, ..Default::default() };
        if let Ok(mut d) = Document::load_mem_with_options(&datos, o) {
            rehacer_arbol(&mut d);
            if let Ok(b) = a_bytes(&mut d) {
                prueba(b, "se han recuperado los objetos uno a uno");
            }
        }
        let por_pdfium = {
            let _g = vista::cerrojo();
            vista::abrir_bytes(datos.clone(), clave.as_deref()).ok().and_then(|d| d.save_to_bytes().ok())
        };
        if let Some(b) = por_pdfium {
            prueba(b, "se ha regenerado la tabla de referencias");
        }
        // Gana quien más páginas recupera; a igualdad, el método menos agresivo.
        let Some(mejor) = candidatos.into_iter().rev().max_by_key(|x| x.0) else {
            bail!("{}: el daño es demasiado grande y no se ha podido recuperar ninguna página", nombre(ruta));
        };
        c.avisar(format!("{}: {}; {} páginas recuperadas", nombre(ruta), mejor.2, mejor.0));
        let s = c.destino(ruta, "_reparado", "pdf")?;
        std::fs::write(&s, mejor.1)?;
        r.push(s);
    }
    Ok(r)
}

fn paginas_visibles(b: &[u8]) -> usize {
    let _g = vista::cerrojo();
    let Ok(d) = vista::abrir_bytes(b.to_vec(), None) else { return 0 };
    let n = d.pages().iter().filter(|p| vista::pintar(p, 20.0).is_ok()).count();
    n
}

/// Si el árbol de páginas está roto, cuelga todas las páginas sueltas de uno nuevo.
fn rehacer_arbol(d: &mut Document) {
    let validas: HashSet<ObjectId> = d.get_pages().into_values().collect();
    let sueltas: Vec<ObjectId> = d.objects.iter().filter(|(_, o)| matches!(o, Object::Dictionary(x) if x.has_type(b"Page"))).map(|(i, _)| *i).collect();
    if sueltas.len() <= validas.len() {
        return;
    }
    let mut kids = Vec::new();
    let raiz = d.new_object_id();
    for id in &sueltas {
        let hereda: Vec<_> = [&b"MediaBox"[..], b"Resources", b"Rotate", b"CropBox"].iter().filter_map(|k| Some((*k, heredado(d, *id, k)?))).collect();
        if let Ok(p) = d.get_dictionary_mut(*id) {
            for (k, v) in hereda {
                p.set(k, v);
            }
            p.set("Parent", raiz);
            if !p.has(b"MediaBox") {
                p.set("MediaBox", arr(&[0.0, 0.0, 595.28, 841.89]));
            }
            kids.push(Object::Reference(*id));
        }
    }
    let n = kids.len() as i64;
    d.set_object(raiz, lopdf::dictionary! {"Type" => "Pages", "Kids" => kids, "Count" => n});
    if let Ok(cat) = d.catalog_mut() {
        cat.set("Pages", raiz);
    } else {
        let cat = d.add_object(lopdf::dictionary! {"Type" => "Catalog", "Pages" => raiz});
        d.trailer.set("Root", cat);
    }
}
