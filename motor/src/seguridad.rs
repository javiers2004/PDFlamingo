//! Proteger, desbloquear, censurar y comparar.
use crate::comun::*;
use crate::dibujo::{anadir_pagina, archivo_fuente, documento, imagen, Capa, Letra, Pintor};
use crate::vista::{self, Palabra};
use anyhow::{bail, Result};
use image::{Rgb, RgbImage};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{dictionary, Dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn proteger(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let usuario = op.texto("nueva_clave", "");
    if usuario.is_empty() {
        bail!("Escribe la contraseña que quieres ponerle");
    }
    let mut permisos = Permissions::COPYABLE_FOR_ACCESSIBILITY;
    if op.bool("imprimir", true) {
        permisos |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
    }
    if op.bool("copiar", true) {
        permisos |= Permissions::COPYABLE;
    }
    if op.bool("modificar", true) {
        permisos |= Permissions::MODIFIABLE | Permissions::ANNOTABLE | Permissions::FILLABLE | Permissions::ASSEMBLABLE;
    }
    // Sin clave de propietario propia se usa una al azar: los permisos no se podrán cambiar.
    let propietario = op.opcional("clave_propietario").unwrap_or_else(|| format!("{:032x}", rand::random::<u128>()));
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let mut d = Document::load_mem(&a_bytes(&mut d)?)?;
        if !d.trailer.has(b"ID") {
            let id = Object::String(rand::random::<[u8; 16]>().to_vec(), lopdf::StringFormat::Hexadecimal);
            d.trailer.set("ID", vec![id.clone(), id]);
        }
        let filtro: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let clave = rand::random::<[u8; 32]>();
        let estado = EncryptionState::try_from(EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filtro)]),
            file_encryption_key: &clave,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: &propietario,
            user_password: &usuario,
            permissions: permisos,
        })?;
        d.version = "2.0".into();
        d.encrypt(&estado)?;
        let mut b = Vec::new();
        d.save_to(&mut b)?;
        {
            // El resultado tiene que abrirse con la clave y no abrirse sin ella.
            let _g = vista::cerrojo();
            vista::abrir_bytes(b.clone(), Some(&usuario))?;
            if vista::abrir_bytes(b.clone(), None).is_ok() {
                bail!("El cifrado no ha funcionado");
            }
        }
        let s = c.destino(ruta, "_protegido", "pdf")?;
        std::fs::write(&s, b)?;
        r.push(s);
    }
    Ok(r)
}

pub fn desbloquear(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        if !d.was_encrypted() {
            c.avisar(format!("{} no tenía contraseña ni restricciones", nombre(ruta)));
        }
        let s = c.destino(ruta, "_desbloqueado", "pdf")?;
        guardar(&mut d, &s)?;
        r.push(s);
    }
    Ok(r)
}

/// Expresiones para los datos personales más comunes.
fn patron(n: &str) -> Option<&'static str> {
    Some(match n {
        "email" => r"(?i)[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}",
        "telefono" => r"(?:\+|00)\d{1,3}[ .\-]?(?:\d[ .\-]?){8,11}|\b[6789]\d{2}(?:[ .\-]?\d{3}){2}\b|\b[6789]\d{2}(?:[ .\-]?\d{2}){3}\b",
        "tarjeta" => r"\b(?:\d{4}[ \-]?){3}\d{1,4}\b|\b3[47]\d{2}[ \-]?\d{6}[ \-]?\d{5}\b",
        "dni" => r"(?i)\b(?:\d{8}|\d{2}\.\d{3}\.\d{3})[ \-]?[a-z]\b|\b[XYZ][ \-]?\d{7}[ \-]?[a-z]\b|\b[A-HJNP-SUVW][ \-]?\d{7}[ \-]?[0-9A-J]\b",
        "iban" => r"\b[A-Z]{2}\d{2}(?:[ \-]?[A-Z0-9]{4}){3,7}(?:[ \-]?[A-Z0-9]{1,3})?\b",
        "fecha" => r"\b\d{1,2}[/\-.]\d{1,2}[/\-.](?:\d{4}|\d{2})\b",
        _ => return None,
    })
}

/// Busca textos y datos personales. Devuelve zonas para revisar antes de censurar.
pub fn detectar(ruta: &Path, op: Op) -> Result<Vec<Value>> {
    let mut exp: Vec<(String, Regex)> = Vec::new();
    for p in op.lista("patrones") {
        if let Some((n, r)) = p.as_str().and_then(|n| Some((n, patron(n)?))) {
            exp.push((n.to_string(), Regex::new(r)?));
        }
    }
    for t in op.lista("buscar").iter().filter_map(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) {
        let t: Vec<String> = t.split_whitespace().map(regex::escape).collect();
        exp.push(("texto".into(), Regex::new(&format!("(?i){}", t.join(r"\s+")))?));
    }
    let _g = vista::cerrojo();
    let doc = vista::abrir(ruta, op.opcional("clave").as_deref())?;
    let mut r = Vec::new();
    for (i, p) in doc.pages().iter().enumerate() {
        let ls = vista::lineas(vista::palabras(&p), 3.0);
        // El texto corrido de la página permite encontrar frases partidas entre renglones.
        let mut texto = String::new();
        let mut tramos: Vec<(usize, usize, &Palabra, usize)> = Vec::new();
        for (k, l) in ls.iter().enumerate() {
            for w in &l.palabras {
                let a = texto.len();
                texto.push_str(&w.t);
                tramos.push((a, texto.len(), w, k));
                texto.push(' ');
            }
        }
        for (tipo, e) in &exp {
            for m in e.find_iter(&texto) {
                let mut filas: BTreeMap<usize, [f32; 4]> = BTreeMap::new();
                for (_, _, w, k) in tramos.iter().filter(|t| t.0 < m.end() && t.1 > m.start()) {
                    let f = filas.entry(*k).or_insert([f32::MAX, f32::MAX, 0.0, 0.0]);
                    *f = [f[0].min(w.x), f[1].min(w.y), f[2].max(w.x + w.w), f[3].max(w.y + w.h)];
                }
                for f in filas.values() {
                    r.push(json!({"pagina": i + 1, "x": f[0] - 1.0, "y": f[1] - 1.0, "w": f[2] - f[0] + 2.0, "h": f[3] - f[1] + 2.0, "tipo": tipo, "texto": m.as_str()}));
                }
            }
        }
    }
    Ok(r)
}

fn tocan(p: &Palabra, z: &[f32; 4]) -> bool {
    p.x < z[0] + z[2] && p.x + p.w > z[0] && p.y < z[1] + z[3] && p.y + p.h > z[1]
}

/// Censura real: la página se sustituye por una imagen con las zonas tapadas y se
/// vuelve a añadir, invisible, solo el texto que no estaba censurado.
pub fn censurar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut salidas = Vec::new();
    for ruta in e {
        let mut zonas = c.op.lista("zonas");
        if c.op.0["patrones"].is_array() || c.op.0["buscar"].is_array() {
            zonas.extend(detectar(ruta, c.op)?);
        }
        let mut por: BTreeMap<u32, Vec<[f32; 4]>> = BTreeMap::new();
        for z in &zonas {
            let n = |k: &str| z[k].as_f64().unwrap_or(0.0) as f32;
            if n("w") > 0.5 && n("h") > 0.5 {
                por.entry(z["pagina"].as_u64().unwrap_or(1) as u32).or_default().push([n("x"), n("y"), n("w"), n("h")]);
            }
        }
        if por.is_empty() {
            if e.len() == 1 {
                bail!("No hay nada que censurar: marca alguna zona o busca un texto");
            }
            c.avisar(format!("{}: no se ha encontrado nada que censurar", nombre(ruta)));
            continue;
        }
        let tinta = color(&c.op.texto("color", "#000000")).map(|v| (v * 255.0) as u8);
        let mut d = c.cargar(ruta)?;
        if d.catalog()?.has(b"AcroForm") {
            d = aplanar(&mut d)?;
        }
        let bytes = a_bytes(&mut d)?;
        let mut paginas: Vec<(u32, RgbImage, Vec<Palabra>, f32, f32)> = Vec::new();
        {
            let _g = vista::cerrojo();
            let doc = vista::abrir_bytes(bytes.clone(), None)?;
            for (i, (n, zs)) in por.iter().enumerate() {
                c.progreso(i, por.len(), &format!("Censurando la página {n}"));
                let p = doc.pages().get((*n as i32 - 1) as _).map_err(|_| anyhow::anyhow!("La página {n} no existe"))?;
                let mut im = vista::pintar(&p, 220.0)?.to_rgb8();
                let k = im.width() as f32 / p.width().value;
                for z in zs {
                    let (x0, y0) = ((z[0] * k).floor().max(0.0) as u32, (z[1] * k).floor().max(0.0) as u32);
                    let (x1, y1) = ((((z[0] + z[2]) * k).ceil() as u32).min(im.width()), (((z[1] + z[3]) * k).ceil() as u32).min(im.height()));
                    for y in y0..y1 {
                        for x in x0..x1 {
                            im.put_pixel(x, y, Rgb(tinta));
                        }
                    }
                }
                let pal = vista::palabras(&p).into_iter().filter(|w| !zs.iter().any(|z| tocan(w, z))).collect();
                paginas.push((*n, im, pal, p.width().value, p.height().value));
            }
        }
        let mut d = Document::load_mem(&bytes)?;
        let idx = d.get_pages();
        let mut pin = Pintor::default();
        for (n, im, pal, w, h) in paginas {
            let id = idx[&n];
            let padre = d.get_dictionary(id)?.get(b"Parent")?.clone();
            let img = imagen(&mut d, &im.into(), Some(88))?;
            d.set_object(id, dictionary! {"Type" => "Page", "Parent" => padre, "MediaBox" => arr(&[0.0, 0.0, w, h]), "CropBox" => arr(&[0.0, 0.0, w, h]), "Rotate" => 0, "Resources" => Dictionary::new()});
            let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
            capa.imagen(img, 0.0, 0.0, w, h);
            for p in &pal {
                capa.invisible(&mut d, &mut pin, p.x, h - p.base, p.tam.max(1.0), p.w, 0.0, &p.t)?;
            }
            capa.aplicar(&mut d, &mut pin, id, false)?;
        }
        pin.cerrar(&mut d)?;
        // Los metadatos, marcadores, adjuntos y etiquetas también pueden contener el texto.
        d.trailer.remove(b"Info");
        let cat = d.catalog_mut()?;
        for k in [&b"Metadata"[..], b"StructTreeRoot", b"MarkInfo", b"Outlines", b"Names", b"Dests", b"AcroForm", b"OpenAction", b"AA", b"AF", b"PieceInfo"] {
            cat.remove(k);
        }
        let b = a_bytes(&mut d)?;
        comprobar(&b, &por)?;
        let s = c.destino(ruta, "_censurado", "pdf")?;
        std::fs::write(&s, b)?;
        c.avisar(format!("{}: {} zonas censuradas de forma permanente en {} páginas. También se han quitado metadatos, marcadores y adjuntos", nombre(ruta), por.values().map(Vec::len).sum::<usize>(), por.len()));
        salidas.push(s);
    }
    if salidas.is_empty() {
        bail!("No se ha encontrado nada que censurar");
    }
    Ok(salidas)
}

fn comprobar(b: &[u8], por: &BTreeMap<u32, Vec<[f32; 4]>>) -> Result<()> {
    let _g = vista::cerrojo();
    let doc = vista::abrir_bytes(b.to_vec(), None)?;
    for (n, zs) in por {
        let p = doc.pages().get((*n as i32 - 1) as _).map_err(|e| anyhow::anyhow!("{e}"))?;
        // Se encoge la zona un punto: las palabras vecinas pueden rozar el borde.
        let z2: Vec<[f32; 4]> = zs.iter().map(|z| [z[0] + 1.0, z[1] + 1.0, (z[2] - 2.0).max(0.1), (z[3] - 2.0).max(0.1)]).collect();
        if vista::palabras(&p).iter().any(|w| z2.iter().any(|z| tocan(w, z))) {
            bail!("La comprobación ha encontrado texto bajo una zona censurada: no se ha guardado nada");
        }
    }
    Ok(())
}

/// Convierte formularios y anotaciones en contenido fijo.
pub fn aplanar(d: &mut Document) -> Result<Document> {
    let b = a_bytes(d)?;
    let r = {
        let _g = vista::cerrojo();
        let doc = vista::abrir_bytes(b, None)?;
        for mut p in doc.pages().iter() {
            p.flatten().map_err(|e| anyhow::anyhow!("No se puede aplanar: {e}"))?;
        }
        doc.save_to_bytes().map_err(|e| anyhow::anyhow!("{e}"))?
    };
    let mut n = cargar_bytes(&r, None)?;
    n.catalog_mut()?.remove(b"AcroForm");
    Ok(n)
}

/// Diferencias de texto entre dos PDF, con su posición, para resaltarlas en pantalla.
pub fn diferencias(a: &Path, b: &Path, op: Op) -> Result<Value> {
    let leer = |r: &Path| -> Result<(Vec<(usize, Palabra)>, usize)> {
        let _g = vista::cerrojo();
        let d = vista::abrir(r, op.opcional("clave").as_deref())?;
        let mut v = Vec::new();
        for (i, p) in d.pages().iter().enumerate() {
            v.extend(vista::palabras(&p).into_iter().map(|w| (i + 1, w)));
        }
        Ok((v, d.pages().len() as usize))
    };
    let ((pa, na), (pb, nb)) = (leer(a)?, leer(b)?);
    let ta: Vec<&str> = pa.iter().map(|w| w.1.t.as_str()).collect();
    let tb: Vec<&str> = pb.iter().map(|w| w.1.t.as_str()).collect();
    let mut cambios = Vec::new();
    for o in similar::capture_diff_slices(similar::Algorithm::Patience, &ta, &tb) {
        if o.tag() == similar::DiffTag::Equal {
            continue;
        }
        let zonas = |v: &[(usize, Palabra)]| -> Vec<Value> {
            let mut r: Vec<(usize, f32, [f32; 4])> = Vec::new();
            for (n, w) in v {
                match r.last_mut() {
                    Some(u) if u.0 == *n && (u.1 - w.base).abs() < 2.0 && w.x >= u.2[0] => {
                        u.2 = [u.2[0], u.2[1].min(w.y), (w.x + w.w).max(u.2[2]), u.2[3].max(w.y + w.h)];
                    }
                    _ => r.push((*n, w.base, [w.x, w.y, w.x + w.w, w.y + w.h])),
                }
            }
            r.iter().map(|(n, _, z)| json!({"pagina": n, "x": z[0], "y": z[1], "w": z[2] - z[0], "h": z[3] - z[1]})).collect()
        };
        let (x, y) = (o.old_range(), o.new_range());
        cambios.push(json!({
            "tipo": match o.tag() { similar::DiffTag::Delete => "eliminado", similar::DiffTag::Insert => "añadido", _ => "cambiado" },
            "antes": ta[x.clone()].join(" "), "despues": tb[y.clone()].join(" "), "a": zonas(&pa[x]), "b": zonas(&pb[y]),
        }));
    }
    Ok(json!({"cambios": cambios, "paginas_a": na, "paginas_b": nb, "sin_texto": ta.is_empty() || tb.is_empty()}))
}

pub fn comparar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let [a, b] = e else { bail!("Añade exactamente dos PDF para compararlos") };
    let superponer = c.op.texto("modo", "texto") == "superponer";
    let dif = if superponer { Value::Null } else { diferencias(a, b, c.op)? };
    if dif["sin_texto"] == true {
        bail!("Uno de los PDF no tiene texto seleccionable. Usa el modo Superponer o pasa antes OCR PDF");
    }
    let pinta = |r: &Path| -> Result<Vec<(RgbImage, f32, f32)>> {
        let _g = vista::cerrojo();
        let d = vista::abrir(r, c.clave().as_deref())?;
        let v = d.pages().iter().map(|p| Ok((vista::pintar(&p, 110.0)?.to_rgb8(), p.width().value, p.height().value))).collect();
        v
    };
    let (ia, ib) = (pinta(a)?, pinta(b)?);
    let mut doc = documento();
    let mut pin = Pintor::default();
    let letra = archivo_fuente("Arial", true, false);
    let rojo = [0.85, 0.15, 0.15];
    let verde = [0.1, 0.6, 0.25];
    let mut marcas: HashMap<(char, u64), Vec<Value>> = HashMap::new();
    for x in dif["cambios"].as_array().into_iter().flatten() {
        for lado in ["a", "b"] {
            for z in x[lado].as_array().into_iter().flatten() {
                marcas.entry((lado.chars().next().unwrap(), z["pagina"].as_u64().unwrap_or(0))).or_default().push(z.clone());
            }
        }
    }
    let mut distintas = 0;
    for i in 0..ia.len().max(ib.len()) {
        c.progreso(i, ia.len().max(ib.len()), &format!("Página {}", i + 1));
        let (x, y) = (ia.get(i), ib.get(i));
        if superponer {
            let (w, h) = [x, y].into_iter().flatten().fold((0.0f32, 0.0f32), |m, p| (m.0.max(p.1), m.1.max(p.2)));
            let (im, hay) = superpuestas(x.map(|p| &p.0), y.map(|p| &p.0));
            distintas += hay as usize;
            let id = anadir_pagina(&mut doc, w, h + 24.0)?;
            let img = imagen(&mut doc, &im.into(), Some(85))?;
            let mut capa = Capa::nueva(Geo::de(&doc, id));
            capa.imagen(img, 0.0, 0.0, w, h);
            let f = capa.texto(&mut doc, &mut pin, 8.0, h + 8.0, &Letra { archivo: letra, tam: 9.0, color: rojo }, &format!("Solo en {}", nombre(a)))?;
            capa.texto(&mut doc, &mut pin, 24.0 + f, h + 8.0, &Letra { archivo: letra, tam: 9.0, color: [0.1, 0.35, 0.85] }, &format!("Solo en {}", nombre(b)))?;
            capa.aplicar(&mut doc, &mut pin, id, false)?;
            continue;
        }
        let wa = x.or(y).map(|p| p.1).unwrap_or(0.0);
        let wb = y.or(x).map(|p| p.1).unwrap_or(0.0);
        let h = x.map(|p| p.2).unwrap_or(0.0).max(y.map(|p| p.2).unwrap_or(0.0));
        let id = anadir_pagina(&mut doc, wa + wb + 12.0, h + 24.0)?;
        let mut capa = Capa::nueva(Geo::de(&doc, id));
        for (lado, pag, dx, col, quien) in [('a', x, 0.0, rojo, a), ('b', y, wa + 12.0, verde, b)] {
            capa.texto(&mut doc, &mut pin, dx + 8.0, h + 8.0, &Letra { archivo: letra, tam: 9.0, color: col }, &format!("{} · página {}", nombre(quien), i + 1))?;
            let Some((im, w, ph)) = pag else { continue };
            let img = imagen(&mut doc, &im.clone().into(), Some(85))?;
            capa.imagen(img, dx, h - ph, *w, *ph);
            for z in marcas.get(&(lado, i as u64 + 1)).into_iter().flatten() {
                let n = |k: &str| z[k].as_f64().unwrap_or(0.0) as f32;
                capa.inicio(0.0, 0.0, 0.0, 0.3);
                capa.rectangulo(dx + n("x"), h - n("y") - n("h"), n("w"), n("h"), Some(col), None);
                capa.fin();
            }
        }
        capa.aplicar(&mut doc, &mut pin, id, false)?;
    }
    pin.cerrar(&mut doc)?;
    c.avisar(if superponer {
        format!("{distintas} páginas con diferencias visibles")
    } else {
        format!("{} cambios de texto encontrados", dif["cambios"].as_array().map_or(0, Vec::len))
    });
    let s = c.destino_nombre("comparacion", "pdf")?;
    guardar(&mut doc, &s)?;
    Ok(vec![s])
}

/// Común en gris, lo que solo está en A en rojo y lo que solo está en B en azul.
fn superpuestas(a: Option<&RgbImage>, b: Option<&RgbImage>) -> (RgbImage, bool) {
    let (w, h) = [a, b].into_iter().flatten().fold((1, 1), |m, i| (m.0.max(i.width()), m.1.max(i.height())));
    let gris = |i: Option<&RgbImage>, x: u32, y: u32| -> i32 {
        i.filter(|i| x < i.width() && y < i.height()).map(|i| i.get_pixel(x, y)).map_or(255, |p| (p[0] as i32 * 3 + p[1] as i32 * 6 + p[2] as i32) / 10)
    };
    let mut distintos = 0u32;
    let r = RgbImage::from_fn(w, h, |x, y| {
        let (ga, gb) = (gris(a, x, y), gris(b, x, y));
        if (ga - gb).abs() < 60 {
            let g = (170 + (ga + gb) / 2 / 3).min(255) as u8;
            return Rgb([g, g, g]);
        }
        distintos += 1;
        if ga < gb { Rgb([217, 38, 38]) } else { Rgb([26, 90, 217]) }
    });
    (r, distintos > 20)
}
