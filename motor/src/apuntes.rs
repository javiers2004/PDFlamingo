//! Apuntes: enlaces, audios, notas y subrayados como anotaciones estándar del PDF; edición que se
//! puede continuar otro día; cuadernos, márgenes para notas, varias páginas por hoja e índices.
use crate::comun::*;
use crate::desde_pdf;
use crate::dibujo::{anadir_pagina, documento, Capa, Letra, Pintor};
use crate::estructura::{plano, Bloque};
use crate::firma::texto_a_pdf;
use crate::organizar::{destino_explicito, destinos, escribir_marcadores, marcadores, Marcador};
use crate::seguridad::aplanar;
use crate::vista;
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

/// Clave del catálogo donde se guardan los elementos para poder seguir editándolos.
// Es el primer nombre que tuvo el programa. No se cambia: los PDF ya editados dejarían de reconocerse.
pub const GUARDADO: &[u8] = b"LectorPDF";
/// Marca de los flujos de contenido que dibujó el editor.
pub const CAPA: &[u8] = b"LPdfCapa";
const AUDIO: [&str; 10] = ["mp3", "m4a", "aac", "wav", "ogg", "oga", "opus", "flac", "webm", "wma"];
const MAX_ADJUNTO: u64 = 300 * 1024 * 1024;

pub fn es_audio(nombre: &str) -> bool {
    nombre.rsplit_once('.').is_some_and(|x| AUDIO.contains(&x.1.to_lowercase().as_str()))
}

/// Elementos que no se dibujan en la página, sino que van como anotación.
pub fn es_anotacion(tipo: &str) -> bool {
    matches!(tipo, "audio" | "adjunto" | "nota" | "marcatexto" | "enlace")
}

fn n(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(0.0) as f32
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn nombre_pdf(t: &[u8]) -> Object {
    Object::Name(t.to_vec())
}

// ---------- Enlaces ----------

/// Dirección web lista para un PDF. Solo se admiten esquemas que abren el navegador o el correo.
pub fn url_limpia(u: &str) -> Result<String> {
    let u = u.trim();
    if u.is_empty() {
        bail!("Escribe la dirección del enlace");
    }
    let min = u.to_lowercase();
    let u = if ["http://", "https://", "mailto:", "tel:"].iter().any(|e| min.starts_with(e)) {
        u.to_string()
    } else if Regex::new(r"^[a-z][a-z0-9+\-]*:(//|\D)")?.is_match(&min) {
        bail!("Ese tipo de enlace no está permitido: {u}");
    } else if u.contains('@') && !u.contains('/') {
        format!("mailto:{u}")
    } else {
        format!("https://{u}")
    };
    let mut r = String::new();
    for b in u.bytes() {
        if b.is_ascii_graphic() && !b"<>\"\\^`{|}".contains(&b) {
            r.push(b as char);
        } else {
            r.push_str(&format!("%{b:02X}"));
        }
    }
    Ok(r)
}

/// Ruta en la notación del PDF. Es relativa a `base` si comparten alguna carpeta: así el enlace
/// sigue funcionando al mover juntos el PDF y el archivo.
fn ruta_pdf(base: &Path, r: &Path) -> String {
    let limpia = |p: &Path| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"));
    let (base, r) = (limpia(base), limpia(r));
    let (a, b): (Vec<Component>, Vec<Component>) = (base.components().collect(), r.components().collect());
    let igual = |x: &Component, y: &Component| x.as_os_str().to_string_lossy().to_lowercase() == y.as_os_str().to_string_lossy().to_lowercase();
    let k = a.iter().zip(&b).take_while(|(x, y)| igual(x, y)).count();
    let texto = |c: &Component| c.as_os_str().to_string_lossy().into_owned();
    if k > 2 {
        let mut v = vec!["..".to_string(); a.len() - k];
        v.extend(b[k..].iter().map(texto));
        return v.join("/");
    }
    let t = r.to_string_lossy().replace('\\', "/");
    match t.split_once(":/") {
        Some((u, resto)) if u.len() == 1 => format!("/{u}/{resto}"),
        _ => t,
    }
}

fn ruta_de_pdf(base: &Path, t: &str) -> PathBuf {
    let t = t.trim_start_matches("file:///").replace('\\', "/");
    let c: Vec<char> = t.chars().take(3).collect();
    let p = if c.len() == 3 && c[0] == '/' && c[1].is_ascii_alphabetic() && c[2] == '/' {
        PathBuf::from(format!("{}:/{}", c[1], &t[3..]))
    } else {
        base.join(&t)
    };
    // Se resuelven los «..» a mano: el archivo puede no existir.
    let mut r = PathBuf::new();
    for x in p.components() {
        match x {
            Component::ParentDir => drop(r.pop()),
            Component::CurDir => {}
            x => r.push(x),
        }
    }
    r
}

fn accion(e: &Value, base: &Path, idx: &std::collections::BTreeMap<u32, ObjectId>) -> Result<Dictionary> {
    Ok(match s(e, "tipo") {
        "pagina" => {
            let p = e["pagina"].as_u64().unwrap_or(0) as u32;
            let id = *idx.get(&p).with_context(|| format!("Un enlace apunta a la página {p}, que no existe"))?;
            dictionary! {"S" => "GoTo", "D" => vec![id.into(), "Fit".into()]}
        }
        "archivo" => {
            let r = Path::new(s(e, "ruta"));
            if s(e, "ruta").is_empty() {
                bail!("Elige el archivo del enlace");
            }
            let t = ruta_pdf(base, r);
            let f = dictionary! {"Type" => "Filespec", "F" => cadena(&t), "UF" => cadena(&t)};
            if extension(r) == "pdf" {
                dictionary! {"S" => "GoToR", "F" => f, "D" => vec![0.into(), "Fit".into()], "NewWindow" => true}
            } else {
                dictionary! {"S" => "Launch", "F" => f, "NewWindow" => true}
            }
        }
        _ => dictionary! {"S" => "URI", "URI" => Object::string_literal(url_limpia(s(e, "url"))?)},
    })
}

fn extension(r: &Path) -> String {
    crate::a_pdf::extension(r)
}

// ---------- Escribir anotaciones ----------

fn tipo_mime(nombre: &str) -> &'static [u8] {
    match nombre.rsplit_once('.').map(|x| x.1.to_lowercase()).as_deref() {
        Some("mp3") => b"audio/mpeg",
        Some("m4a" | "aac") => b"audio/mp4",
        Some("wav") => b"audio/wav",
        Some("ogg" | "oga" | "opus") => b"audio/ogg",
        Some("flac") => b"audio/flac",
        Some("webm") => b"audio/webm",
        Some("pdf") => b"application/pdf",
        Some("txt" | "md") => b"text/plain",
        Some("jpg" | "jpeg") => b"image/jpeg",
        Some("png") => b"image/png",
        _ => b"application/octet-stream",
    }
}

/// Dibujo de cada icono. Tiene que parecerse al que muestra la interfaz (editor.js).
fn icono(capa: &mut Capa, tipo: &str, w: f32, h: f32, col: [f32; 3]) {
    let blanco = [1.0; 3];
    match tipo {
        "audio" => {
            capa.elipse(0.5, 0.5, w - 1.0, h - 1.0, Some(col), None);
            capa.poligono(&[(w * 0.38, h * 0.28), (w * 0.38, h * 0.72), (w * 0.74, h * 0.5)], blanco);
        }
        "nota" => {
            capa.rectangulo(0.5, 0.5, w - 1.0, h - 1.0, Some(col), Some((col.map(|v| v * 0.7), 0.8)));
            for k in [0.7, 0.5, 0.3] {
                capa.trazo(&[(w * 0.22, h * k), (w * if k < 0.4 { 0.58 } else { 0.78 }, h * k)], [0.15; 3], h * 0.06);
            }
        }
        _ => {
            capa.rectangulo(w * 0.12, 0.5, w * 0.76, h - 1.0, Some(blanco), Some((col, 1.0)));
            let g = h * 0.07;
            capa.trazo(&[(w * 0.42, h * 0.62), (w * 0.42, h * 0.3), (w * 0.5, h * 0.22), (w * 0.6, h * 0.3), (w * 0.6, h * 0.7), (w * 0.5, h * 0.8), (w * 0.4, h * 0.76)], col, g);
        }
    }
}

/// Añade a las páginas los elementos que son anotaciones y los enlaces de los demás.
/// `base` es la carpeta donde quedará el PDF, para los enlaces relativos.
pub fn anotar(d: &mut Document, els: &[Value], base: &Path) -> Result<()> {
    let idx = d.get_pages();
    let fecha = Object::string_literal(chrono::Local::now().format("D:%Y%m%d%H%M%S").to_string());
    let p = Pintor::default();
    for (i, el) in els.iter().enumerate() {
        let tipo = s(el, "tipo");
        let con_enlace = el["enlace"].is_object();
        if !es_anotacion(tipo) && !con_enlace {
            continue;
        }
        let pag = el["pagina"].as_u64().unwrap_or(1) as u32;
        let pid = *idx.get(&pag).with_context(|| format!("La página {pag} no existe"))?;
        let g = Geo::de(d, pid);
        let m = g.matriz();
        let giro = [m[0], m[1], m[2], m[3], 0.0, 0.0];
        let (x, y, w, h) = (n(el, "x"), n(el, "y"), n(el, "w").max(1.0), n(el, "h").max(1.0));
        let id = match s(el, "id") {
            "" => format!("{i}"),
            t => t.to_string(),
        };
        let col = color(if s(el, "color").is_empty() { "#1f63b0" } else { s(el, "color") });
        let mut a = dictionary! {"Type" => "Annot", "P" => pid, "F" => 4, "M" => fecha.clone(), "CreationDate" => fecha.clone(), "C" => arr(&col)};
        let mut nuevas = Vec::new();
        let texto = s(el, "texto");
        match tipo {
            "audio" | "adjunto" => {
                let ruta = Path::new(s(el, "archivo"));
                let t = std::fs::metadata(ruta).with_context(|| format!("No se encuentra el archivo adjunto {}", ruta.display()))?;
                if t.len() > MAX_ADJUNTO {
                    bail!("{} pesa demasiado para incrustarlo (máximo 300 MB). Puedes enlazarlo en vez de adjuntarlo", nombre(ruta));
                }
                let nom = if s(el, "nombre").is_empty() { nombre(ruta) } else { s(el, "nombre").to_string() };
                let ef = d.add_object(Stream::new(
                    dictionary! {"Type" => "EmbeddedFile", "Subtype" => nombre_pdf(tipo_mime(&nom)), "Params" => dictionary!{"Size" => t.len() as i64, "ModDate" => fecha.clone()}},
                    std::fs::read(ruta)?,
                ));
                let simple: String = nom.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect();
                let fs = d.add_object(dictionary! {"Type" => "Filespec", "F" => cadena(&simple), "UF" => cadena(&nom), "EF" => dictionary!{"F" => ef, "UF" => ef}});
                a.set("Subtype", "FileAttachment");
                a.set("FS", fs);
                a.set("Name", if tipo == "audio" { "Tag" } else { "Paperclip" });
                a.set("Contents", cadena(if texto.is_empty() { &nom } else { texto }));
                let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
                icono(&mut capa, tipo, w, h, col);
                a.set("AP", dictionary! {"N" => capa.objeto(d, &p, giro)});
                a.set("Rect", arr(&g.rect_usuario(x, y, w, h)));
                nuevas.push((format!("lp-{id}"), a));
            }
            "nota" => {
                a.set("Subtype", "Text");
                a.set("Name", "Note");
                a.set("Contents", cadena(texto));
                a.set("Open", false);
                let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
                icono(&mut capa, tipo, w, h, col);
                a.set("AP", dictionary! {"N" => capa.objeto(d, &p, giro)});
                a.set("Rect", arr(&g.rect_usuario(x, y, w, h)));
                nuevas.push((format!("lp-{id}"), a));
            }
            "marcatexto" => {
                let zs: Vec<[f32; 4]> = el["zonas"].as_array().into_iter().flatten().map(|z| [n(z, "x"), n(z, "y"), n(z, "w"), n(z, "h")]).collect();
                if zs.is_empty() {
                    continue;
                }
                let modo = s(el, "modo");
                a.set("Subtype", match modo { "subrayar" => "Underline", "tachar" => "StrikeOut", "ondulado" => "Squiggly", _ => "Highlight" });
                if !texto.is_empty() {
                    a.set("Contents", cadena(texto));
                }
                let c = zs.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |m, z| [m[0].min(z[0]), m[1].min(z[1]), m[2].max(z[0] + z[2]), m[3].max(z[1] + z[3])]);
                let (w, h) = (c[2] - c[0], c[3] - c[1]);
                let mut q = Vec::new();
                let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
                for z in &zs {
                    for (px, py) in [(z[0], z[1]), (z[0] + z[2], z[1]), (z[0], z[1] + z[3]), (z[0] + z[2], z[1] + z[3])] {
                        let (u, v) = g.a_usuario(px, g.alto() - py);
                        q.extend([u, v]);
                    }
                    let (zx, zy) = (z[0] - c[0], h - (z[1] - c[1]) - z[3]);
                    let gr = (z[3] * 0.07).max(0.6);
                    match modo {
                        "subrayar" => capa.trazo(&[(zx, zy + z[3] * 0.08), (zx + z[2], zy + z[3] * 0.08)], col, gr),
                        "tachar" => capa.trazo(&[(zx, zy + z[3] * 0.42), (zx + z[2], zy + z[3] * 0.42)], col, gr),
                        "ondulado" => {
                            let pts: Vec<(f32, f32)> = (0..=(z[2] / 2.0) as usize).map(|k| (zx + k as f32 * 2.0, zy + z[3] * 0.08 + if k % 2 == 0 { 0.0 } else { 1.4 })).collect();
                            capa.trazo(&pts, col, gr * 0.8);
                        }
                        _ => {
                            capa.inicio(0.0, 0.0, 0.0, 1.0);
                            capa.multiplicar();
                            capa.rectangulo(zx, zy, z[2], z[3], Some(col), None);
                            capa.fin();
                        }
                    }
                }
                a.set("QuadPoints", arr(&q));
                a.set("AP", dictionary! {"N" => capa.objeto(d, &p, giro)});
                a.set("Rect", arr(&g.rect_usuario(c[0], c[1], w, h)));
                nuevas.push((format!("lp-{id}"), a));
            }
            _ => {}
        }
        if con_enlace {
            // Un elemento girado se cubre con la caja que lo contiene.
            let (sn, cs) = n(el, "giro").to_radians().sin_cos();
            let (bw, bh) = (w * cs.abs() + h * sn.abs(), w * sn.abs() + h * cs.abs());
            let borde = el["borde"] == true;
            let l = dictionary! {
                "Type" => "Annot", "Subtype" => "Link", "P" => pid, "F" => 4, "H" => "I", "A" => accion(&el["enlace"], base, &idx)?,
                "Rect" => arr(&g.rect_usuario(x + (w - bw) / 2.0, y + (h - bh) / 2.0, bw, bh)), "Border" => arr(&[0.0, 0.0, if borde { 1.0 } else { 0.0 }]), "C" => arr(&col),
            };
            nuevas.push((format!("lp-{id}-e"), l));
        }
        for (nm, mut a) in nuevas {
            a.set("NM", cadena(&nm));
            let a = d.add_object(a);
            anadir_anotacion(d, pid, a)?;
        }
    }
    Ok(())
}

fn anadir_anotacion(d: &mut Document, pid: ObjectId, a: ObjectId) -> Result<()> {
    let mut l = lista_anotaciones(d, pid);
    l.push(a.into());
    d.get_dictionary_mut(pid)?.set("Annots", l);
    Ok(())
}

fn lista_anotaciones(d: &Document, pid: ObjectId) -> Vec<Object> {
    d.get_dictionary(pid).and_then(|x| x.get(b"Annots")).and_then(|o| d.dereference(o)).ok().and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default()
}

// ---------- Leer anotaciones ----------

fn dic<'a>(d: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    d.dereference(o).ok()?.1.as_dict().ok()
}
fn campo<'a>(d: &'a Document, x: &'a Dictionary, k: &[u8]) -> Option<&'a Object> {
    Some(d.dereference(x.get(k).ok()?).ok()?.1)
}
fn cad(d: &Document, x: &Dictionary, k: &[u8]) -> String {
    campo(d, x, k).map(de_cadena).unwrap_or_default()
}
/// Nombre del archivo de un Filespec, que también puede ser una simple cadena.
fn nombre_fs(d: &Document, o: &Object) -> String {
    match d.dereference(o).map(|x| x.1) {
        Ok(Object::Dictionary(f)) => match cad(d, f, b"UF") {
            t if t.is_empty() => cad(d, f, b"F"),
            t => t,
        },
        Ok(o) => de_cadena(o),
        _ => String::new(),
    }
}

fn leer_enlace(d: &Document, a: &Dictionary, nombres: &HashMap<Vec<u8>, Object>, pags: &HashMap<ObjectId, u32>, base: &Path) -> Option<Value> {
    let ir = |o: &Object| -> Option<Value> {
        let dest = destino_explicito(d, nombres, o)?;
        let p = match dest.first()? {
            Object::Reference(r) => *pags.get(r)?,
            Object::Integer(i) => *i as u32 + 1,
            _ => return None,
        };
        Some(json!({"tipo": "pagina", "pagina": p}))
    };
    if let Ok(o) = a.get(b"Dest") {
        return ir(o);
    }
    let x = dic(d, a.get(b"A").ok()?)?;
    match campo(d, x, b"S")?.as_name().ok()? {
        b"URI" => Some(json!({"tipo": "web", "url": cad(d, x, b"URI")})),
        b"GoTo" => ir(x.get(b"D").ok()?),
        b"Launch" | b"GoToR" => {
            let t = nombre_fs(d, x.get(b"F").ok()?);
            (!t.is_empty()).then(|| json!({"tipo": "archivo", "ruta": ruta_de_pdf(base, &t)}))
        }
        _ => None,
    }
}

fn zona_visual(g: &Geo, q: [f32; 4]) -> Value {
    let (a, b) = g.a_visual(q[0], q[1]);
    let (c, e) = g.a_visual(q[2], q[3]);
    json!({"x": a.min(c), "y": g.alto() - b.max(e), "w": (a - c).abs(), "h": (b - e).abs()})
}

/// Enlaces, notas, subrayados, audios y adjuntos del documento, con su posición visible.
pub fn anotaciones(ruta: &Path, clave: Option<&str>) -> Result<Vec<Value>> {
    anotaciones_de(&cargar(ruta, clave)?, ruta.parent().unwrap_or(Path::new(".")))
}

fn anotaciones_de(d: &Document, base: &Path) -> Result<Vec<Value>> {
    let idx = d.get_pages();
    let pags: HashMap<ObjectId, u32> = idx.iter().map(|(a, b)| (*b, *a)).collect();
    let nombres = destinos(d);
    let mut r = Vec::new();
    for (np, pid) in &idx {
        let g = Geo::de(d, *pid);
        for (i, o) in lista_anotaciones(d, *pid).iter().enumerate() {
            let Some(a) = dic(d, o) else { continue };
            let Some(q) = a.get(b"Rect").ok().and_then(|x| rect(d, x)) else { continue };
            let sub = campo(d, a, b"Subtype").and_then(|x| x.as_name().ok()).unwrap_or(b"");
            let mut v = zona_visual(&g, q);
            v["id"] = format!("{np}:{i}").into();
            v["pagina"] = (*np).into();
            v["texto"] = cad(d, a, b"Contents").into();
            let c: Vec<f32> = campo(d, a, b"C").and_then(|x| x.as_array().ok()).map(|x| x.iter().filter_map(|n| numero(d, n)).collect()).unwrap_or_default();
            if let [x, y, z] = c[..] {
                v["color"] = format!("#{:02x}{:02x}{:02x}", (x * 255.0) as u8, (y * 255.0) as u8, (z * 255.0) as u8).into();
            }
            match sub {
                b"Link" => {
                    let Some(e) = leer_enlace(d, a, &nombres, &pags, base) else { continue };
                    v["tipo"] = "enlace".into();
                    v["enlace"] = e;
                }
                b"Text" | b"FreeText" => v["tipo"] = if sub == b"Text" { "nota" } else { "texto" }.into(),
                b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly" => {
                    v["tipo"] = "marcatexto".into();
                    v["modo"] = match sub { b"Underline" => "subrayar", b"StrikeOut" => "tachar", b"Squiggly" => "ondulado", _ => "resaltar" }.into();
                    let p: Vec<f32> = campo(d, a, b"QuadPoints").and_then(|x| x.as_array().ok()).map(|x| x.iter().filter_map(|n| numero(d, n)).collect()).unwrap_or_default();
                    v["zonas"] = p.chunks_exact(8).map(|c| {
                        let (xs, ys): (Vec<f32>, Vec<f32>) = c.chunks(2).map(|p| (p[0], p[1])).unzip();
                        let f = |v: &[f32]| (v.iter().copied().fold(f32::MAX, f32::min), v.iter().copied().fold(f32::MIN, f32::max));
                        let ((a, b), (c, e)) = (f(&xs), f(&ys));
                        zona_visual(&g, [a, c, b, e])
                    }).collect::<Vec<_>>().into();
                }
                b"FileAttachment" => {
                    let nom = nombre_limpio(&a.get(b"FS").map(|f| nombre_fs(d, f)).unwrap_or_default());
                    v["tipo"] = if es_audio(&nom) { "audio" } else { "adjunto" }.into();
                    v["nombre"] = nom.into();
                }
                _ => continue,
            }
            r.push(v);
        }
    }
    Ok(r)
}

/// Solo el nombre, sin carpetas ni caracteres especiales: viene de dentro del PDF y no es de fiar.
fn nombre_limpio(t: &str) -> String {
    let t = t.rsplit(['/', '\\']).next().unwrap_or("");
    let t: String = t.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
    match t.trim_matches([' ', '.']) {
        "" => "archivo".into(),
        t => t.into(),
    }
}

fn localizar<'a>(d: &'a Document, id: &str) -> Result<(ObjectId, usize, &'a Dictionary)> {
    let no = || anyhow!("La anotación ya no existe");
    let (p, i) = id.split_once(':').ok_or_else(no)?;
    let pid = *d.get_pages().get(&p.parse()?).ok_or_else(no)?;
    let i: usize = i.parse()?;
    let lista = d.get_dictionary(pid)?.get(b"Annots").and_then(|o| d.dereference(o))?.1.as_array()?;
    Ok((pid, i, dic(d, lista.get(i).ok_or_else(no)?).ok_or_else(no)?))
}

fn contenido_adjunto(d: &Document, a: &Dictionary) -> Option<Vec<u8>> {
    let f = dic(d, a.get(b"FS").ok()?)?;
    let ef = dic(d, f.get(b"EF").ok()?)?;
    let st = campo(d, ef, b"F").or_else(|| campo(d, ef, b"UF"))?.as_stream().ok()?;
    if st.dict.has(b"Filter") { st.decompressed_content().ok() } else { Some(st.content.clone()) }
}

/// Nombre y contenido de un archivo incrustado.
pub fn adjunto(ruta: &Path, clave: Option<&str>, id: &str) -> Result<(String, Vec<u8>)> {
    let d = cargar(ruta, clave)?;
    let (_, _, a) = localizar(&d, id)?;
    let nom = nombre_limpio(&a.get(b"FS").map(|f| nombre_fs(&d, f)).unwrap_or_default());
    Ok((nom, contenido_adjunto(&d, a).context("El archivo adjunto está dañado")?))
}

// ---------- Taller: seguir editando ----------

/// Guarda los elementos dentro del PDF. Los audios y adjuntos no se repiten: ya van en su anotación.
pub fn guardar_elementos(d: &mut Document, els: &[Value]) -> Result<()> {
    let mut vistas: HashMap<String, usize> = HashMap::new();
    let mut imgs: Vec<Object> = Vec::new();
    let mut l = els.to_vec();
    for el in &mut l {
        if let Some(im) = el["imagen"].as_str().map(str::to_string) {
            let k = match vistas.get(&im) {
                Some(k) => *k,
                None => {
                    let b = match im.strip_prefix("data:").and_then(|r| r.split_once(',')) {
                        Some((_, b)) => base64::engine::general_purpose::STANDARD.decode(b.trim())?,
                        None => std::fs::read(&im)?,
                    };
                    imgs.push(d.add_object(Stream::new(Dictionary::new(), b).with_compression(false)).into());
                    vistas.insert(im, imgs.len() - 1);
                    imgs.len() - 1
                }
            };
            el["imagen"] = format!("#{k}").into();
        }
        if let Some(o) = el.as_object_mut() {
            o.remove("archivo");
        }
    }
    let e = d.add_object(Stream::new(Dictionary::new(), serde_json::to_vec(&json!({"v": 1, "paginas": d.get_pages().len(), "elementos": l}))?));
    d.catalog_mut()?.set(GUARDADO, dictionary! {"E" => e, "I" => imgs});
    Ok(())
}

/// Lo que quede de ediciones anteriores pasa a ser contenido normal, para no confundirlo con lo nuevo.
pub fn fijar(d: &mut Document) {
    if let Ok(c) = d.catalog_mut() {
        c.remove(GUARDADO);
    }
    for o in d.objects.values_mut() {
        match o {
            Object::Stream(s) => drop(s.dict.remove(CAPA)),
            Object::Dictionary(a) if a.get(b"NM").is_ok_and(|n| de_cadena(n).starts_with("lp-")) => drop(a.remove(b"NM")),
            _ => {}
        }
    }
}

/// Recupera los elementos guardados y deja la página como estaba antes de añadirlos.
/// Si otro programa ha cambiado el PDF y no cuadran, se quedan como contenido fijo.
/// `donde` es la carpeta del PDF: los enlaces a archivos se resuelven desde ella.
fn retirar(d: &mut Document, carpeta: &Path, donde: &Path) -> Result<Vec<Value>> {
    let Some((texto, imgs)) = (|| {
        let g = dic(d, d.catalog().ok()?.get(GUARDADO).ok()?)?;
        let e = campo(d, g, b"E")?.as_stream().ok()?;
        let t = if e.dict.has(b"Filter") { e.decompressed_content().ok()? } else { e.content.clone() };
        let im: Vec<Vec<u8>> = campo(d, g, b"I")?.as_array().ok()?.iter().filter_map(|o| d.dereference(o).ok()?.1.as_stream().ok().map(|s| s.content.clone())).collect();
        Some((t, im))
    })() else {
        return Ok(vec![]);
    };
    d.catalog_mut()?.remove(GUARDADO);
    let Ok(v) = serde_json::from_slice::<Value>(&texto) else { return Ok(vec![]) };
    let idx = d.get_pages();
    let mut els = v["elementos"].as_array().cloned().unwrap_or_default();
    let esperadas: BTreeSet<u32> = els.iter().filter(|e| !es_anotacion(s(e, "tipo"))).map(|e| e["pagina"].as_u64().unwrap_or(0) as u32).collect();
    let mut capas: HashMap<u32, (Vec<ObjectId>, Vec<u8>)> = HashMap::new();
    for (np, pid) in &idx {
        for c in d.get_page_contents(*pid) {
            if let Some(Object::Name(nom)) = d.get_object(c).ok().and_then(|o| o.as_stream().ok()).and_then(|s| s.dict.get(CAPA).ok()) {
                let x = capas.entry(*np).or_insert_with(|| (vec![], nom.clone()));
                x.0.push(c);
            }
        }
    }
    if v["paginas"].as_u64() != Some(idx.len() as u64) || esperadas != capas.keys().copied().collect() || capas.values().any(|c| c.0.len() != 2) {
        return Ok(vec![]);
    }
    for (np, (ids, nom)) in &capas {
        let pid = idx[np];
        let c: Vec<Object> = d.get_page_contents(pid).into_iter().filter(|c| !ids.contains(c)).map(Object::Reference).collect();
        d.get_dictionary_mut(pid)?.set("Contents", c);
        if let Ok(r) = sub_dic(d, pid, b"Resources") {
            let x = match r.get(b"XObject") {
                Ok(Object::Reference(id)) => Some(*id),
                _ => None,
            };
            let x = match x {
                Some(id) => d.get_dictionary_mut(id).ok(),
                None => sub_dic(d, pid, b"Resources")?.get_mut(b"XObject").ok().and_then(|o| o.as_dict_mut().ok()),
            };
            if let Some(x) = x {
                x.remove(nom);
            }
        }
    }
    // Los adjuntos salen a la carpeta de trabajo antes de quitar su anotación.
    let mut archivos: HashMap<String, PathBuf> = HashMap::new();
    let mut enlaces: HashMap<String, Value> = HashMap::new();
    for pid in idx.values() {
        let l = lista_anotaciones(d, *pid);
        let mut quedan = Vec::new();
        for o in &l {
            let nm = dic(d, o).map(|a| cad(d, a, b"NM")).unwrap_or_default();
            let Some(id) = nm.strip_prefix("lp-") else {
                quedan.push(o.clone());
                continue;
            };
            if let Some(e) = dic(d, o).and_then(|a| leer_enlace(d, a, &HashMap::new(), &HashMap::new(), donde)) {
                enlaces.insert(id.trim_end_matches("-e").to_string(), e);
            }
            if let Some(b) = dic(d, o).and_then(|a| contenido_adjunto(d, a)) {
                let nom = nombre_limpio(&dic(d, o).and_then(|a| a.get(b"FS").ok()).map(|f| nombre_fs(d, f)).unwrap_or_default());
                let dir = carpeta.join(format!("adjunto{}", archivos.len()));
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join(&nom), b)?;
                archivos.insert(id.to_string(), dir.join(nom));
            }
        }
        if quedan.len() != l.len() {
            d.get_dictionary_mut(*pid)?.set("Annots", quedan);
        }
    }
    // Las rutas e imágenes solo pueden salir de lo que hay dentro del propio PDF.
    els.retain_mut(|el| {
        let id = s(el, "id").to_string();
        let im = el["imagen"].as_str().map(str::to_string);
        let Some(o) = el.as_object_mut() else { return false };
        o.remove("archivo");
        // Si se movieron juntos el PDF y sus archivos, vale la ruta de ahora y no la de entonces.
        if o.get("enlace").is_some_and(|e| e["tipo"] == "archivo") {
            if let Some(e) = enlaces.get(&id) {
                o.insert("enlace".into(), e.clone());
            }
        }
        if let Some(im) = im {
            let Some(b) = im.strip_prefix('#').and_then(|k| imgs.get(k.parse::<usize>().ok()?)) else { return false };
            let t = if b.starts_with(&[0x89, b'P']) { "png" } else { "jpeg" };
            o.insert("imagen".into(), format!("data:image/{t};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)).into());
        }
        match s(el, "tipo") {
            "audio" | "adjunto" => archivos.get(&id).map(|r| el["archivo"] = json!(r)).is_some(),
            _ => true,
        }
    });
    Ok(els)
}

fn copia(d: &mut Document, carpeta: &Path) -> Result<PathBuf> {
    // Nombre nuevo en cada cambio: el visor guarda en memoria las páginas por nombre de archivo.
    let r = carpeta.join(format!("base-{:08x}.pdf", rand::random::<u32>()));
    guardar(d, &r)?;
    Ok(r)
}

/// Prepara una copia de trabajo: el PDF sin los elementos del editor, y los elementos aparte.
pub fn taller_abrir(ruta: &Path, clave: Option<&str>, carpeta: &Path) -> Result<Value> {
    let mut d = cargar(ruta, clave)?;
    let firmado = !crate::firma::validar(ruta).unwrap_or_default().is_empty();
    let propio = d.catalog()?.has(GUARDADO);
    let els = retirar(&mut d, carpeta, ruta.parent().unwrap_or(Path::new(".")))?;
    fijar(&mut d);
    let ind = leer_indice(&d);
    Ok(json!({"base": copia(&mut d, carpeta)?, "elementos": els, "indice": ind, "firmado": firmado, "propio": propio}))
}

/// Inserta una página detrás de `n` (0 = al principio) o la elimina.
pub fn taller_paginas(base: &Path, carpeta: &Path, accion: &str, np: u32, modelo: &str) -> Result<PathBuf> {
    let mut d = cargar(base, None)?;
    let idx = d.get_pages();
    if accion == "quitar" {
        if idx.len() < 2 {
            bail!("El documento tiene que conservar alguna página");
        }
        d.delete_pages(&[np]);
    } else {
        let vecina = *idx.get(&np.max(1)).context("Esa página no existe")?;
        let g = Geo::de(&d, vecina);
        let padre = d.get_dictionary(vecina)?.get(b"Parent")?.as_reference()?;
        let id = d.add_object(dictionary! {"Type" => "Page", "Parent" => padre, "MediaBox" => arr(&[0.0, 0.0, g.ancho(), g.alto()]), "CropBox" => arr(&[0.0, 0.0, g.ancho(), g.alto()]), "Rotate" => 0, "Resources" => Dictionary::new()});
        let hijos = match d.get_dictionary(padre)?.get(b"Kids")? {
            Object::Reference(r) => d.get_object_mut(*r)?.as_array_mut()?,
            _ => d.get_dictionary_mut(padre)?.get_mut(b"Kids")?.as_array_mut()?,
        };
        let k = hijos.iter().position(|o| o.as_reference().ok() == Some(vecina)).context("La estructura de páginas está dañada")?;
        hijos.insert(if np == 0 { k } else { k + 1 }, id.into());
        let mut p = Some(padre);
        let mut vueltas = 0;
        while let Some(x) = p.filter(|_| vueltas < 64) {
            vueltas += 1;
            let q = d.get_dictionary_mut(x)?;
            let c = q.get(b"Count").and_then(Object::as_i64).unwrap_or(0) + 1;
            q.set("Count", c);
            p = q.get(b"Parent").and_then(Object::as_reference).ok();
        }
        let mut pin = Pintor::default();
        let mut capa = Capa::nueva(Geo::de(&d, id));
        plantilla(&mut capa, modelo, [0.0, 0.0, g.ancho(), g.alto()], COLOR_PAUTA);
        capa.aplicar(&mut d, &mut pin, id, false)?;
    }
    copia(&mut d, carpeta)
}

/// Cambia el texto de una anotación que ya estaba en el PDF, o la elimina.
pub fn taller_anotacion(base: &Path, carpeta: &Path, id: &str, texto: Option<&str>) -> Result<PathBuf> {
    let mut d = cargar(base, None)?;
    let (pid, i, a) = localizar(&d, id)?;
    let mut a = a.clone();
    let mut l = lista_anotaciones(&d, pid);
    match texto {
        Some(t) => {
            a.set("Contents", cadena(t));
            a.remove(b"RC");
            match l[i].as_reference() {
                Ok(r) => d.set_object(r, a),
                Err(_) => l[i] = a.into(),
            }
        }
        None => {
            l.remove(i);
        }
    }
    d.get_dictionary_mut(pid)?.set("Annots", l);
    copia(&mut d, carpeta)
}

// ---------- Plantillas de página ----------

const COLOR_PAUTA: [f32; 3] = [0.72, 0.79, 0.88];

/// Dibuja una pauta dentro de `z` = [x, y, ancho, alto], con origen abajo a la izquierda.
pub fn plantilla(capa: &mut Capa, modelo: &str, z: [f32; 4], col: [f32; 3]) {
    let mm = 72.0 / 25.4;
    let [x, y, w, h] = z;
    let fuerte = col.map(|v| (v * 0.78).max(0.0));
    let horizontales = |capa: &mut Capa, y0: f32, y1: f32, x0: f32, x1: f32, paso: f32| {
        let mut v = y1 - paso;
        while v > y0 {
            capa.trazo(&[(x0, v), (x1, v)], col, 0.5);
            v -= paso;
        }
    };
    match modelo {
        "rayas" => {
            horizontales(capa, y + 12.0 * mm, y + h - 18.0 * mm, x, x + w, 8.0 * mm);
            if w > 120.0 * mm {
                capa.trazo(&[(x + 25.0 * mm, y), (x + 25.0 * mm, y + h)], [0.93, 0.66, 0.66], 0.6);
            }
        }
        "lineas" => horizontales(capa, y + 4.0 * mm, y + h - 4.0 * mm, x + 4.0 * mm, x + w - 4.0 * mm, 8.0 * mm),
        "cuadricula" | "milimetrada" => {
            let paso = if modelo == "cuadricula" { 5.0 * mm } else { mm };
            let gr = |i: i32| if modelo == "milimetrada" && i % 10 == 0 { (fuerte, 0.6) } else if modelo == "milimetrada" && i % 5 == 0 { (col, 0.5) } else { (col, if modelo == "cuadricula" { 0.4 } else { 0.18 }) };
            for i in 0..=(w / paso) as i32 {
                let (c, g) = gr(i);
                capa.trazo(&[(x + i as f32 * paso, y), (x + i as f32 * paso, y + h)], c, g);
            }
            for i in 0..=(h / paso) as i32 {
                let (c, g) = gr(i);
                capa.trazo(&[(x, y + h - i as f32 * paso), (x + w, y + h - i as f32 * paso)], c, g);
            }
        }
        "puntos" => {
            let paso = 5.0 * mm;
            for i in 1..(w / paso) as i32 + 1 {
                for j in 1..(h / paso) as i32 + 1 {
                    capa.rectangulo(x + i as f32 * paso - 0.5, y + h - j as f32 * paso - 0.5, 1.0, 1.0, Some(fuerte), None);
                }
            }
        }
        "cornell" => {
            // Título arriba, ideas clave a la izquierda, apuntes a la derecha y resumen abajo.
            let (arriba, abajo, izq) = (y + h - 25.0 * mm, y + 50.0 * mm, x + w * 0.3);
            horizontales(capa, abajo, arriba, izq + 3.0 * mm, x + w - 8.0 * mm, 8.0 * mm);
            for l in [[(x, arriba), (x + w, arriba)], [(x, abajo), (x + w, abajo)], [(izq, abajo), (izq, arriba)]] {
                capa.trazo(&l, fuerte, 1.0);
            }
        }
        "pentagrama" => {
            let mut v = y + h - 20.0 * mm;
            while v - 8.0 * mm > y + 10.0 * mm {
                for i in 0..5 {
                    capa.trazo(&[(x + 12.0 * mm, v - i as f32 * 2.0 * mm), (x + w - 12.0 * mm, v - i as f32 * 2.0 * mm)], fuerte, 0.5);
                }
                v -= 22.0 * mm;
            }
        }
        _ => {}
    }
}

/// Cuaderno nuevo con la pauta elegida.
pub fn cuaderno(c: &Ctx) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let (a, b) = match op.texto("tamano", "a4").as_str() {
        "a5" => (419.53, 595.28),
        "carta" => (612.0, 792.0),
        "pantalla" => (720.0, 405.0),
        _ => (595.28, 841.89),
    };
    let (w, h) = if op.texto("orientacion", "vertical") == "horizontal" && a < b { (b, a) } else { (a, b) };
    let mut d = documento();
    let mut p = Pintor::default();
    let titulo = op.texto("titulo", "");
    let col = color(&op.texto("color", "#b8c9e0"));
    for i in 0..(op.num("hojas", 20.0) as usize).clamp(1, 500) {
        let id = anadir_pagina(&mut d, w, h)?;
        let mut capa = Capa::nueva(Geo::de(&d, id));
        plantilla(&mut capa, &op.texto("plantilla", "rayas"), [0.0, 0.0, w, h], col);
        if i == 0 && !titulo.is_empty() {
            capa.texto(&mut d, &mut p, 30.0 * 72.0 / 25.4, h - 36.0, &Letra { archivo: "calibrib.ttf", tam: 18.0, color: [0.15; 3] }, &titulo)?;
        }
        capa.aplicar(&mut d, &mut p, id, false)?;
    }
    p.cerrar(&mut d)?;
    let s = c.destino_nombre(if titulo.is_empty() { "cuaderno" } else { &titulo }, "pdf")?;
    // Nace como documento del editor: al guardar apuntes se escriben en él, sin hacer copias.
    guardar_elementos(&mut d, &[])?;
    std::fs::write(&s, a_bytes_editable(&mut d)?)?;
    Ok(vec![s])
}

/// Agranda las páginas con un margen en blanco o pautado para escribir al lado.
pub fn margen_notas(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let t = op.num("ancho", 70.0).clamp(10.0, 300.0) * 72.0 / 25.4;
    let lado = op.texto("lado", "derecha");
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let mut p = Pintor::default();
        let idx = d.get_pages();
        for np in rangos(&op.texto("paginas", ""), idx.len() as u32)? {
            let id = idx[&np];
            let g = Geo::de(&d, id);
            let (w, h) = (g.ancho(), g.alto());
            // Caja nueva en el espacio visible de la página original.
            let (x0, y0, x1, y1) = match lado.as_str() {
                "izquierda" => (-t, 0.0, w, h),
                "abajo" => (0.0, -t, w, h),
                "arriba" => (0.0, 0.0, w, h + t),
                _ => (0.0, 0.0, w + t, h),
            };
            let (a, b) = (g.a_usuario(x0, y0), g.a_usuario(x1, y1));
            let caja = arr(&[a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
            let pd = d.get_dictionary_mut(id)?;
            for k in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
                pd.remove(k);
            }
            pd.set("MediaBox", caja.clone());
            pd.set("CropBox", caja);
            let mut capa = Capa::nueva(Geo::de(&d, id));
            let z = match lado.as_str() {
                "izquierda" => [0.0, 0.0, t, h],
                "abajo" => [0.0, 0.0, w, t],
                "arriba" => [0.0, h, w, t],
                _ => [w, 0.0, t, h],
            };
            // Primero en blanco: podría asomar contenido que la página ocultaba.
            capa.rectangulo(z[0], z[1], z[2], z[3], Some([1.0; 3]), None);
            plantilla(&mut capa, &op.texto("plantilla", "lineas"), z, COLOR_PAUTA);
            capa.aplicar(&mut d, &mut p, id, false)?;
        }
        let s = c.destino(ruta, "_con_margen", "pdf")?;
        guardar(&mut d, &s)?;
        r.push(s);
    }
    Ok(r)
}

/// Varias páginas en cada hoja, con líneas para apuntes si se quiere, o imposición en folleto.
pub fn varias_por_hoja(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let folleto = op.texto("modo", "varias") == "folleto";
    let lineas = !folleto && op.bool("lineas", false);
    let por = if folleto { 2 } else { op.num("por_hoja", 4.0) as usize };
    let (pw, ph) = match op.texto("tamano", "a4").as_str() {
        "a3" => (841.89, 1190.55),
        "carta" => (612.0, 792.0),
        _ => (595.28f32, 841.89f32),
    };
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        if d.get_pages().values().any(|p| !lista_anotaciones(&d, *p).is_empty()) {
            d = aplanar(&mut d)?;
        }
        // Cada página pasa a ser un dibujo reutilizable, ya girado como se ve.
        let mut piezas: Vec<Option<(ObjectId, f32, f32)>> = Vec::new();
        for id in d.get_pages().into_values().collect::<Vec<_>>() {
            let g = Geo::de(&d, id);
            let [x0, y0, x1, y1] = g.caja;
            let m = match g.giro {
                90 => [0.0, -1.0, 1.0, 0.0, -y0, x1],
                180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
                270 => [0.0, 1.0, -1.0, 0.0, y1, -x0],
                _ => [1.0, 0.0, 0.0, 1.0, -x0, -y0],
            };
            let res = heredado(&d, id, b"Resources").unwrap_or_else(|| Dictionary::new().into());
            let cont = d.get_page_content(id);
            let f = d.add_object(Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => arr(&g.caja), "Matrix" => arr(&m), "Resources" => res}, cont));
            piezas.push(Some((f, g.ancho(), g.alto())));
        }
        if folleto {
            while piezas.len() % 4 != 0 {
                piezas.push(None);
            }
            let t = piezas.len();
            piezas = (0..t / 2).flat_map(|k| if k % 2 == 0 { [t - 1 - k, k] } else { [k, t - 1 - k] }).map(|k| piezas[k]).collect();
        }
        let (aw, ah) = piezas.iter().flatten().next().map_or((1.0, 1.4), |p| (p.1, p.2));
        // Se elige la orientación y el reparto con los que las páginas quedan más grandes.
        let huecos = if lineas { (2, por) } else { (0, 0) };
        let mejor = if lineas {
            (pw, ph, huecos.0, huecos.1)
        } else {
            let mut m = (0.0, (pw, ph, 1, por));
            for (w, h) in [(pw, ph), (ph, pw)] {
                for cols in 1..=por {
                    if por % cols == 0 {
                        let f = por / cols;
                        let k = (w / cols as f32 / aw).min(h / f as f32 / ah);
                        if k > m.0 * 1.001 {
                            m = (k, (w, h, cols, f));
                        }
                    }
                }
            }
            if folleto { (ph, pw, 2, 1) } else { m.1 }
        };
        let (w, h, cols, filas) = mejor;
        let raiz = d.catalog()?.get(b"Pages")?.as_reference()?;
        d.set_object(raiz, dictionary! {"Type" => "Pages", "Kids" => Vec::<Object>::new(), "Count" => 0});
        let borde = op.bool("borde", !folleto);
        let (m, sep) = if folleto { (0.0, 0.0) } else { (24.0, 10.0) };
        let (cw, ch) = ((w - 2.0 * m) / cols as f32, (h - 2.0 * m) / filas as f32);
        let mut p = Pintor::default();
        for hoja in piezas.chunks(por) {
            let id = anadir_pagina(&mut d, w, h)?;
            let mut capa = Capa::nueva(Geo::de(&d, id));
            for (k, x) in hoja.iter().enumerate() {
                let Some((f, fw, fh)) = *x else { continue };
                let (col, fila) = if lineas { (0, k) } else { (k % cols, k / cols) };
                let s = ((cw - sep) / fw).min((ch - sep) / fh);
                let (x, y) = (m + cw * col as f32 + (cw - fw * s) / 2.0, h - m - ch * (fila + 1) as f32 + (ch - fh * s) / 2.0);
                capa.imagen(f, x, y, s, s);
                if borde {
                    capa.rectangulo(x, y, fw * s, fh * s, None, Some(([0.6; 3], 0.6)));
                }
                if lineas {
                    plantilla(&mut capa, "lineas", [m + cw, h - m - ch * (fila + 1) as f32, cw, ch], COLOR_PAUTA);
                }
            }
            capa.aplicar(&mut d, &mut p, id, false)?;
        }
        let cat = d.catalog_mut()?;
        for k in [&b"Outlines"[..], b"AcroForm", b"StructTreeRoot", b"MarkInfo", b"PageLabels", b"Names", b"Dests", b"OpenAction"] {
            cat.remove(k);
        }
        let s = c.destino(ruta, if folleto { "_folleto" } else { "_varias_por_hoja" }, "pdf")?;
        guardar(&mut d, &s)?;
        r.push(s);
    }
    if folleto {
        c.avisar("Imprímelo a doble cara, volteando por el borde corto, y dobla el taco por la mitad");
    }
    Ok(r)
}

// ---------- Sacar subrayados y notas ----------

fn nombre_color(hex: &str) -> &'static str {
    const L: [(&str, [f32; 3]); 8] = [("amarillo", [1.0, 0.88, 0.3]), ("verde", [0.5, 0.88, 0.5]), ("azul", [0.45, 0.7, 1.0]), ("rosa", [1.0, 0.6, 0.8]), ("naranja", [1.0, 0.65, 0.3]), ("rojo", [0.85, 0.2, 0.2]), ("morado", [0.7, 0.5, 0.95]), ("negro", [0.0; 3])];
    let c = color(hex);
    L.iter().min_by(|a, b| {
        let f = |x: &[f32; 3]| (0..3).map(|i| (x[i] - c[i]).powi(2)).sum::<f32>();
        f(&a.1).total_cmp(&f(&b.1))
    }).unwrap().0
}

/// Reúne en un documento lo subrayado, las notas y el texto añadido.
pub fn extraer_notas(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let por_color = op.texto("agrupar", "pagina") == "color";
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let mut notas = anotaciones_de(&d, ruta.parent().unwrap_or(Path::new(".")))?;
        let tmp = Temporal::nueva()?;
        if op.bool("texto", true) {
            notas.extend(retirar(&mut d.clone(), &tmp.0, ruta.parent().unwrap_or(Path::new(".")))?.into_iter().filter(|x| s(x, "tipo") == "texto" && !s(x, "texto").trim().is_empty()));
        }
        let b = a_bytes(&mut d)?;
        // (página, altura, grupo de color, líneas)
        let mut l: Vec<(u32, f32, &str, Vec<String>)> = Vec::new();
        let _g = vista::cerrojo();
        let doc = vista::abrir_bytes(b, None)?;
        let mut pal: HashMap<u32, Vec<vista::Palabra>> = HashMap::new();
        for x in &notas {
            let np = x["pagina"].as_u64().unwrap_or(1) as u32;
            let t = s(x, "texto").trim().to_string();
            let mut v = Vec::new();
            match s(x, "tipo") {
                "marcatexto" => {
                    if let std::collections::hash_map::Entry::Vacant(h) = pal.entry(np) {
                        h.insert(doc.pages().get((np as i32 - 1) as _).map(|p| vista::palabras(&p)).unwrap_or_default());
                    }
                    let zs = x["zonas"].as_array().cloned().unwrap_or_default();
                    let dentro = |w: &&vista::Palabra| zs.iter().any(|z| { let (px, py) = (w.x + w.w / 2.0, w.y + w.h / 2.0); px > n(z, "x") && px < n(z, "x") + n(z, "w") && py > n(z, "y") && py < n(z, "y") + n(z, "h") });
                    let m = pal[&np].iter().filter(dentro).map(|w| w.t.as_str()).collect::<Vec<_>>().join(" ");
                    if m.is_empty() && t.is_empty() {
                        continue;
                    }
                    v.push(if m.is_empty() { "(zona sin texto)".into() } else { m });
                    if !t.is_empty() {
                        v.push(format!("Nota: {t}"));
                    }
                }
                "nota" | "texto" if !t.is_empty() => v.push(format!("Nota: {t}")),
                "audio" => v.push(format!("Audio: {}", s(x, "nombre"))),
                "adjunto" => v.push(format!("Adjunto: {}", s(x, "nombre"))),
                _ => continue,
            }
            let col = if s(x, "tipo") == "marcatexto" { nombre_color(s(x, "color")) } else { "notas y adjuntos" };
            l.push((np, n(x, "y"), col, v));
        }
        drop(doc);
        if l.is_empty() {
            bail!("{}: no tiene subrayados ni notas. Puedes añadirlos con Editar PDF", nombre(ruta));
        }
        l.sort_by(|a, b| if por_color { (a.2, a.0).cmp(&(b.2, b.0)) } else { a.0.cmp(&b.0) }.then(a.1.total_cmp(&b.1)));
        let titulo = format!("Apuntes de {}", ruta.file_stem().unwrap_or_default().to_string_lossy());
        let mut grupo = String::new();
        let mut filas = vec![(titulo, 1u8)];
        for (np, _, col, v) in &l {
            let g = if por_color { let mut x = col.to_string(); x[..1].make_ascii_uppercase(); x } else { format!("Página {np}") };
            if g != grupo {
                filas.push((g.clone(), 2));
                grupo = g;
            }
            for (k, t) in v.iter().enumerate() {
                filas.push((if k == 0 { format!("• {t}{}", if por_color { format!(" (pág. {np})") } else { String::new() }) } else { format!("    {t}") }, 0));
            }
        }
        c.avisar(format!("{}: {} apuntes reunidos", nombre(ruta), l.len()));
        let pdf = op.texto("formato", "pdf") == "pdf";
        let s = c.destino(ruta, "_apuntes", if pdf { "pdf" } else { "md" })?;
        if pdf {
            std::fs::write(&s, texto_a_pdf(&filas)?)?;
        } else {
            let t: Vec<String> = filas.iter().map(|(t, n)| match n {
                0 => t.replace('\n', " ").replacen("• ", "- ", 1).replacen("    ", "  - ", 1),
                n => format!("\n{} {t}\n", "#".repeat(*n as usize)),
            }).collect();
            std::fs::write(&s, format!("{}\n", t.join("\n").trim_start()))?;
        }
        r.push(s);
    }
    Ok(r)
}

// ---------- Índice ----------

/// Marcadores del PDF como lista plana: título, página y nivel (1 = principal).
fn leer_indice(d: &Document) -> Vec<Value> {
    fn baja(m: &[Marcador], nivel: u8, pags: &HashMap<ObjectId, u32>, r: &mut Vec<Value>) {
        for x in m {
            if let Some(p) = x.pagina.and_then(|p| pags.get(&p)) {
                r.push(json!({"titulo": x.titulo, "pagina": p, "nivel": nivel}));
            }
            baja(&x.hijos, (nivel + 1).min(6), pags, r);
        }
    }
    let pags = d.get_pages().into_iter().map(|(a, b)| (b, a)).collect();
    let mut r = Vec::new();
    baja(&marcadores(d, &destinos(d)), 1, &pags, &mut r);
    r
}

pub fn indice_de(ruta: &Path, clave: Option<&str>) -> Result<Vec<Value>> {
    Ok(leer_indice(&cargar(ruta, clave)?))
}

/// Sustituye los marcadores por esta lista. Vacía, los elimina.
pub fn poner_indice(d: &mut Document, lista: &[Value]) -> Result<()> {
    fn arbol(l: &[Value], i: &mut usize, nivel: u64, idx: &std::collections::BTreeMap<u32, ObjectId>) -> Vec<Marcador> {
        let mut r = Vec::new();
        while *i < l.len() && l[*i]["nivel"].as_u64().unwrap_or(1) >= nivel {
            let x = &l[*i];
            *i += 1;
            let hijos = arbol(l, i, x["nivel"].as_u64().unwrap_or(1) + 1, idx);
            r.push(Marcador { titulo: s(x, "titulo").to_string(), pagina: idx.get(&(x["pagina"].as_u64().unwrap_or(0) as u32)).copied(), hijos });
        }
        r
    }
    d.catalog_mut()?.remove(b"Outlines");
    let a = arbol(lista, &mut 0, 0, &d.get_pages());
    escribir_marcadores(d, &a)?;
    if !a.is_empty() {
        d.catalog_mut()?.set("PageMode", "UseOutlines");
    }
    Ok(())
}

/// Títulos del documento según el tamaño de su letra.
pub fn detectar_titulos(ruta: &Path, clave: Option<&str>) -> Result<Vec<Value>> {
    titulos(a_bytes(&mut cargar(ruta, clave)?)?)
}

fn titulos(b: Vec<u8>) -> Result<Vec<Value>> {
    let mut r = Vec::new();
    for (i, p) in desde_pdf::con_bloques(b)?.iter().enumerate() {
        for x in p {
            if let Bloque::Titulo(niv, t) = x {
                let t: String = plano(t).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(140).collect();
                if t.chars().any(char::is_alphabetic) {
                    r.push(json!({"titulo": t, "pagina": i + 1, "nivel": niv}));
                }
            }
        }
    }
    Ok(r)
}

/// Crea los marcadores a partir de los títulos y, si se pide, una página de índice con enlaces.
pub fn indice(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let max = c.op.num("niveles", 3.0) as u64;
        let l: Vec<Value> = titulos(a_bytes(&mut d.clone())?)?.into_iter().filter(|x| x["nivel"].as_u64().unwrap_or(1) <= max).collect();
        if l.is_empty() {
            bail!("{}: no se distinguen títulos. Puedes crear el índice a mano en Editar PDF, o pasar antes OCR si es un escaneo", nombre(ruta));
        }
        poner_indice(&mut d, &l)?;
        if c.op.bool("pagina", true) {
            pagina_indice(&mut d, &l)?;
        }
        c.avisar(format!("{}: {} títulos en el índice", nombre(ruta), l.len()));
        let s = c.destino(ruta, "_indice", "pdf")?;
        guardar(&mut d, &s)?;
        r.push(s);
    }
    Ok(r)
}

fn pagina_indice(d: &mut Document, l: &[Value]) -> Result<()> {
    let idx = d.get_pages();
    let g = Geo::de(d, idx[&1]);
    let (w, h, m, paso) = (g.ancho(), g.alto(), 56.0f32, 20.0f32);
    let caben = (((h - 2.0 * m - 40.0) / paso) as usize).max(1);
    let hojas = l.len().div_ceil(caben);
    let mut p = Pintor::default();
    let raiz = d.catalog()?.get(b"Pages")?.as_reference()?;
    let mut nuevas: Vec<Object> = Vec::new();
    for trozo in l.chunks(caben) {
        let id = d.add_object(dictionary! {"Type" => "Page", "Parent" => raiz, "MediaBox" => arr(&[0.0, 0.0, w, h]), "CropBox" => arr(&[0.0, 0.0, w, h]), "Rotate" => 0, "Resources" => Dictionary::new()});
        let mut capa = Capa::nueva(Geo::de(d, id));
        if nuevas.is_empty() {
            capa.texto(d, &mut p, m, h - m - 8.0, &Letra { archivo: "calibrib.ttf", tam: 22.0, color: [0.1; 3] }, "Índice")?;
        }
        let mut anots: Vec<Object> = Vec::new();
        for (k, x) in trozo.iter().enumerate() {
            let y = h - m - 40.0 - paso * k as f32;
            let niv = x["nivel"].as_u64().unwrap_or(1).clamp(1, 5) as f32;
            let np = x["pagina"].as_u64().unwrap_or(1) as u32;
            let arch = if niv == 1.0 { "calibrib.ttf" } else { "calibri.ttf" };
            let letra = |tam| Letra { archivo: arch, tam, color: [0.1; 3] };
            let x0 = m + (niv - 1.0) * 16.0;
            let num = (np as usize + hojas).to_string();
            let aw = p.ancho(d, arch, 11.5, &num)?;
            let mut t = s(x, "titulo").to_string();
            while p.ancho(d, arch, 11.5, &t)? > w - m - x0 - aw - 20.0 && t.pop().is_some() {}
            let tw = capa.texto(d, &mut p, x0, y, &letra(11.5), &t)?;
            capa.texto(d, &mut p, w - m - aw, y, &letra(11.5), &num)?;
            let pt = p.ancho(d, arch, 11.5, ".")? * 2.0;
            let cuantos = ((w - m - aw - 6.0 - (x0 + tw + 6.0)) / pt).max(0.0) as usize;
            capa.texto(d, &mut p, w - m - aw - 6.0 - cuantos as f32 * pt, y, &Letra { archivo: arch, tam: 11.5, color: [0.6; 3] }, &". ".repeat(cuantos))?;
            anots.push(d.add_object(dictionary! {"Type" => "Annot", "Subtype" => "Link", "F" => 4, "Border" => arr(&[0.0; 3]), "Rect" => arr(&[x0, y - 5.0, w - m, y + 13.0]), "Dest" => vec![idx[&np].into(), "Fit".into()]}).into());
        }
        capa.aplicar(d, &mut p, id, false)?;
        d.get_dictionary_mut(id)?.set("Annots", anots);
        nuevas.push(id.into());
    }
    p.cerrar(d)?;
    let total = idx.len() + hojas;
    let q = d.get_dictionary(raiz)?;
    let viejos = campo(d, q, b"Kids").and_then(|o| o.as_array().ok()).context("La estructura de páginas está dañada")?.clone();
    nuevas.extend(viejos);
    let q = d.get_dictionary_mut(raiz)?;
    q.set("Kids", nuevas);
    q.set("Count", total as i64);
    Ok(())
}

// ---------- Fórmulas ----------

/// LaTeX → MathML, que la interfaz sabe dibujar.
pub fn formula(tex: &str) -> Result<String> {
    use math_core::{LatexToMathML, MathCoreConfig, MathDisplay};
    let c = LatexToMathML::new(MathCoreConfig::default(), vec![]).map_err(|_| anyhow!("No se puede preparar el conversor de fórmulas"))?;
    Ok(c.convert_with_local_state(tex, MathDisplay::Block).map_err(|e| anyhow!("No entiendo la fórmula: {e}"))?.mathml.to_string())
}

/// Dibuja una tabla del editor dentro de su caja, centrada en el origen.
pub fn tabla(capa: &mut Capa, d: &mut Document, p: &mut Pintor, el: &Value, w: f32, h: f32) -> Result<()> {
    let filas: Vec<Vec<String>> = el["filas"].as_array().into_iter().flatten().map(|f| f.as_array().into_iter().flatten().map(|x| x.as_str().unwrap_or("").to_string()).collect()).collect();
    let cols = filas.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return Ok(());
    }
    let op = Op(el);
    let tam = op.num("tam", 11.0).clamp(4.0, 100.0);
    let (col, cw) = (color(&op.texto("color", "#111111")), w / cols as f32);
    let altos: Vec<f32> = el["altos"].as_array().filter(|a| a.len() == filas.len()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_else(|| vec![h / filas.len() as f32; filas.len()]);
    let k = h / altos.iter().sum::<f32>().max(1.0);
    let mut y = h / 2.0;
    for (i, f) in filas.iter().enumerate() {
        let al = altos[i] * k;
        let cab = i == 0 && op.bool("cabecera", true);
        if cab {
            capa.rectangulo(-w / 2.0, y - al, w, al, Some([0.9, 0.92, 0.95]), None);
        }
        let arch = crate::dibujo::archivo_fuente(&op.texto("familia", "Arial"), cab, false);
        for j in 0..cols {
            let x = -w / 2.0 + cw * j as f32;
            for (l, t) in p.partir(d, arch, tam, f.get(j).map_or("", String::as_str), cw - 7.5)?.iter().enumerate() {
                capa.texto(d, p, x + 4.0, y - 3.0 - tam * (0.95 + 1.2 * l as f32), &Letra { archivo: arch, tam, color: col }, t)?;
            }
            capa.rectangulo(x, y - al, cw, al, None, Some(([0.45; 3], 0.7)));
        }
        y -= al;
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn direcciones() {
        assert_eq!(url_limpia("ejemplo.com/año nuevo").unwrap(), "https://ejemplo.com/a%C3%B1o%20nuevo");
        assert_eq!(url_limpia("ana@uni.es").unwrap(), "mailto:ana@uni.es");
        assert_eq!(url_limpia("localhost:8080/x").unwrap(), "https://localhost:8080/x");
        assert_eq!(url_limpia("HTTP://A.b").unwrap(), "HTTP://A.b");
        for m in ["javascript:alert(1)", "file:///c:/x.exe", "ms-settings:x", ""] {
            assert!(url_limpia(m).is_err(), "{m}");
        }
    }
    #[test]
    fn rutas_relativas() {
        let b = Path::new(r"C:\Users\a\Apuntes");
        assert_eq!(ruta_pdf(b, Path::new(r"C:\users\a\Apuntes\fotos\ñ.jpg")), "fotos/ñ.jpg");
        assert_eq!(ruta_pdf(b, Path::new(r"C:\Users\b\x.mp3")), "../../b/x.mp3");
        assert_eq!(ruta_pdf(b, Path::new(r"D:\x\y.docx")), "/D/x/y.docx");
        for r in [r"C:\Users\a\Apuntes\fotos\ñ.jpg", r"C:\Users\b\x.mp3", r"D:\x\y.docx"] {
            assert_eq!(ruta_de_pdf(b, &ruta_pdf(b, Path::new(r))), PathBuf::from(r));
        }
    }
    #[test]
    fn nombres_de_adjuntos() {
        assert_eq!(nombre_limpio(r"..\..\Windows\a?.mp3"), "a.mp3");
        assert_eq!(nombre_limpio("../.."), "archivo");
        assert_eq!(nombre_limpio(""), "archivo");
    }
}
