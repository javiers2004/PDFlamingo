//! Formularios: detectar huecos, crear campos, leerlos y rellenarlos.
use crate::comun::*;
use crate::dibujo::{Capa, Letra, Pintor};
use crate::seguridad::aplanar;
use crate::vista;
use anyhow::{bail, Result};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const MULTILINEA: i64 = 1 << 12;
const RADIO: i64 = 1 << 15;
const BOTON: i64 = 1 << 16;
const COMBO: i64 = 1 << 17;

#[derive(Clone, Debug)]
struct Campo {
    id: ObjectId,
    nombre: String,
    tipo: &'static str,
    marcas: i64,
    valor: String,
    opciones: Vec<(String, String)>,
    /// Anotaciones visibles del campo: (objeto, estado activo si es casilla u opción).
    partes: Vec<(ObjectId, Option<String>)>,
}

fn campos(d: &Document) -> Vec<Campo> {
    let mut r = Vec::new();
    let Ok(f) = d.catalog().and_then(|c| d.get_dict_in_dict(c, b"AcroForm")) else { return r };
    let Ok(raices) = f.get(b"Fields").and_then(|o| d.dereference(o)).and_then(|o| o.1.as_array()) else { return r };
    let mut cola: Vec<(ObjectId, String, Dictionary)> = raices.iter().rev().filter_map(|o| Some((o.as_reference().ok()?, String::new(), Dictionary::new()))).collect();
    let mut vistos = HashSet::new();
    while let Some((id, prefijo, hereda)) = cola.pop() {
        let Ok(x) = d.get_dictionary(id) else { continue };
        if !vistos.insert(id) {
            continue;
        }
        let nombre = match x.get(b"T") {
            Ok(t) if prefijo.is_empty() => de_cadena(t),
            Ok(t) => format!("{prefijo}.{}", de_cadena(t)),
            _ => prefijo,
        };
        let mut h = hereda;
        for k in [&b"FT"[..], b"Ff", b"V", b"Opt", b"DA"] {
            if let Ok((_, v)) = x.get(k).and_then(|v| d.dereference(v)) {
                h.set(k, v.clone());
            }
        }
        let hijos: Vec<ObjectId> = x.get(b"Kids").and_then(|o| d.dereference(o)).and_then(|o| o.1.as_array()).map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect()).unwrap_or_default();
        if hijos.iter().any(|k| d.get_dictionary(*k).is_ok_and(|k| k.has(b"T"))) {
            cola.extend(hijos.into_iter().rev().map(|k| (k, nombre.clone(), h.clone())));
            continue;
        }
        let marcas = h.get(b"Ff").and_then(Object::as_i64).unwrap_or(0);
        let tipo = match h.get(b"FT") {
            Ok(Object::Name(n)) => match &n[..] {
                b"Tx" => "texto",
                b"Btn" if marcas & BOTON != 0 => continue,
                b"Btn" if marcas & RADIO != 0 => "opciones",
                b"Btn" => "casilla",
                b"Ch" if marcas & COMBO != 0 => "desplegable",
                b"Ch" => "lista",
                _ => continue,
            },
            _ => continue,
        };
        let partes: Vec<(ObjectId, Option<String>)> = if hijos.is_empty() { vec![id] } else { hijos }
            .into_iter()
            .map(|k| {
                let on = d.get_dictionary(k).ok().and_then(|k| d.get_dict_in_dict(k, b"AP").ok()).and_then(|a| d.get_dict_in_dict(a, b"N").ok()).and_then(|n| n.iter().map(|e| e.0.clone()).find(|e| e != b"Off"));
                (k, on.filter(|_| tipo == "casilla" || tipo == "opciones").map(|n| String::from_utf8_lossy(&n).into_owned()))
            })
            .collect();
        let mut opciones: Vec<(String, String)> = h.get(b"Opt").and_then(Object::as_array).map(|a| a.iter().filter_map(|o| d.dereference(o).ok()).map(|(_, o)| match o {
            Object::Array(p) if p.len() == 2 => (de_cadena(&p[0]), de_cadena(&p[1])),
            o => (de_cadena(o), de_cadena(o)),
        }).collect()).unwrap_or_default();
        if tipo == "opciones" {
            // En los botones de opción, Opt da el texto y el estado suele ser el índice.
            opciones = partes.iter().enumerate().filter_map(|(i, p)| p.1.clone().map(|e| (e.clone(), opciones.get(i).map_or(e, |o| o.1.clone())))).collect();
        }
        let valor = match h.get(b"V") {
            Ok(Object::Array(a)) => a.first().map(de_cadena).unwrap_or_default(),
            Ok(v) => de_cadena(v),
            _ => String::new(),
        };
        r.push(Campo { id, nombre, tipo, marcas, valor, opciones, partes });
    }
    r
}

fn pagina_de(d: &Document) -> HashMap<ObjectId, (u32, ObjectId)> {
    let mut r = HashMap::new();
    for (n, p) in d.get_pages() {
        if let Ok(a) = d.get_dictionary(p).and_then(|x| x.get(b"Annots")).and_then(|o| d.dereference(o)).and_then(|o| o.1.as_array()) {
            for x in a.iter().filter_map(|o| o.as_reference().ok()) {
                r.insert(x, (n, p));
            }
        }
    }
    r
}

/// Campos existentes, con su posición visible, para mostrarlos en la interfaz.
pub fn leer(ruta: &Path, clave: Option<&str>) -> Result<Vec<Value>> {
    let d = cargar(ruta, clave)?;
    let pag = pagina_de(&d);
    let mut r = Vec::new();
    for c in campos(&d) {
        let mut zonas = Vec::new();
        for (id, estado) in &c.partes {
            let Some((n, p)) = pag.get(id) else { continue };
            let Some(q) = d.get_dictionary(*id)?.get(b"Rect").ok().and_then(|o| rect(&d, o)) else { continue };
            let g = Geo::de(&d, *p);
            let (a, b) = g.a_visual(q[0], q[1]);
            let (e, f) = g.a_visual(q[2], q[3]);
            zonas.push(json!({"pagina": n, "x": a.min(e), "y": g.alto() - b.max(f), "w": (a - e).abs(), "h": (b - f).abs(), "estado": estado}));
        }
        r.push(json!({
            "nombre": c.nombre, "tipo": c.tipo, "valor": if c.tipo == "casilla" { json!(!c.valor.is_empty() && c.valor != "Off") } else { json!(c.valor) },
            "opciones": c.opciones.iter().map(|o| json!({"valor": o.0, "texto": o.1})).collect::<Vec<_>>(),
            "multilinea": c.tipo == "texto" && c.marcas & MULTILINEA != 0, "obligatorio": c.marcas & 2 != 0, "bloqueado": c.marcas & 1 != 0, "zonas": zonas,
        }));
    }
    Ok(r)
}

fn apariencia_texto(d: &mut Document, p: &mut Pintor, w: f32, h: f32, texto: &str, multi: bool, borde: bool, giro: [f32; 6]) -> Result<ObjectId> {
    let mut capa = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
    if borde {
        capa.rectangulo(0.5, 0.5, w - 1.0, h - 1.0, None, Some(([0.45; 3], 0.8)));
    }
    let l = |tam| Letra { archivo: "arial.ttf", tam, color: [0.0, 0.0, 0.2] };
    if multi {
        let tam = 10.0f32.min(h * 0.7);
        for (i, r) in p.partir(d, "arial.ttf", tam, texto, w - 6.0)?.iter().enumerate() {
            capa.texto(d, p, 3.0, h - 3.0 - tam * (0.9 + 1.2 * i as f32), &l(tam), r)?;
        }
    } else {
        let mut tam = (h * 0.68).clamp(4.0, 12.0);
        let an = p.ancho(d, "arial.ttf", tam, texto)?;
        if an > w - 5.0 {
            tam = (tam * (w - 5.0) / an).max(4.0);
        }
        capa.texto(d, p, 2.5, (h - tam * 0.72) / 2.0, &l(tam), texto)?;
    }
    Ok(capa.objeto(d, p, giro))
}

/// `valores`: {nombre del campo: texto | true/false | opción}
pub fn rellenar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let Some(valores) = c.op.0["valores"].as_object() else { bail!("No hay datos con los que rellenar el formulario") };
    let mut salidas = Vec::new();
    for ruta in e {
        let mut d = c.cargar(ruta)?;
        let cs = campos(&d);
        if cs.is_empty() {
            bail!("{} no tiene campos de formulario. Créalos antes con Crear formulario", nombre(ruta));
        }
        let pag = pagina_de(&d);
        let mut p = Pintor::default();
        let mut usados = HashSet::new();
        for campo in &cs {
            let Some(v) = valores.get(&campo.nombre) else { continue };
            usados.insert(campo.nombre.clone());
            match campo.tipo {
                "casilla" | "opciones" => {
                    let quiere = match v {
                        Value::Bool(true) => campo.partes.iter().find_map(|x| x.1.clone()),
                        Value::String(s) if !s.is_empty() && s != "Off" => match campo.opciones.iter().find(|o| o.0 == *s || o.1 == *s) {
                            Some(o) => Some(o.0.clone()),
                            None if campo.tipo == "casilla" => campo.partes.iter().find_map(|x| x.1.clone()),
                            None => bail!("«{s}» no es una opción de «{}»", campo.nombre),
                        },
                        _ => None,
                    };
                    let est = |s: &str| Object::Name(s.as_bytes().to_vec());
                    let estado = quiere.clone().unwrap_or_else(|| "Off".into());
                    d.get_dictionary_mut(campo.id)?.set("V", est(&estado));
                    for (id, on) in &campo.partes {
                        let activo = on.is_some() && *on == quiere;
                        d.get_dictionary_mut(*id)?.set("AS", est(if activo { &estado } else { "Off" }));
                    }
                }
                _ => {
                    let mut t = match v {
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        o => o.to_string(),
                    };
                    let mut visible = t.clone();
                    if let Some(o) = campo.opciones.iter().find(|o| o.0 == t || o.1 == t) {
                        (t, visible) = o.clone();
                    } else if campo.tipo != "texto" && !t.is_empty() && campo.marcas & (1 << 18) == 0 {
                        bail!("«{t}» no es una opción de «{}»", campo.nombre);
                    }
                    d.get_dictionary_mut(campo.id)?.set("V", cadena(&t));
                    d.get_dictionary_mut(campo.id)?.remove(b"RV");
                    for (id, _) in &campo.partes {
                        let Some(q) = d.get_dictionary(*id)?.get(b"Rect").ok().and_then(|o| rect(&d, o)) else { continue };
                        let g = pag.get(id).map_or(Geo { caja: q, giro: 0 }, |x| Geo::de(&d, x.1));
                        let (mut w, mut h) = (q[2] - q[0], q[3] - q[1]);
                        if g.giro % 180 != 0 {
                            (w, h) = (h, w);
                        }
                        let borde = d.get_dictionary(*id)?.get(b"MK").ok().and_then(|o| d.dereference(o).ok()).is_some_and(|o| o.1.as_dict().is_ok_and(|m| m.has(b"BC")));
                        let m = g.matriz();
                        let ap = apariencia_texto(&mut d, &mut p, w, h, &visible, campo.marcas & MULTILINEA != 0 && campo.tipo == "texto", borde, [m[0], m[1], m[2], m[3], 0.0, 0.0])?;
                        d.get_dictionary_mut(*id)?.set("AP", dictionary! {"N" => ap});
                    }
                }
            }
        }
        let faltan: Vec<&str> = valores.keys().filter(|k| !usados.contains(*k)).map(String::as_str).collect();
        if !faltan.is_empty() {
            c.avisar(format!("{}: no existen los campos {}", nombre(ruta), faltan.join(", ")));
        }
        p.cerrar(&mut d)?;
        let cat = d.trailer.get(b"Root")?.as_reference()?;
        sub_dic(&mut d, cat, b"AcroForm")?.remove(b"NeedAppearances");
        if c.op.bool("aplanar", false) {
            d = aplanar(&mut d)?;
        }
        let s = c.destino(ruta, "_relleno", "pdf")?;
        guardar(&mut d, &s)?;
        salidas.push(s);
    }
    Ok(salidas)
}

/// `campos`: [{tipo, pagina, x, y, w, h, nombre, opciones, valor, obligatorio, multilinea, borde}]
pub fn crear(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let ruta = &e[0];
    let mut pedidos = c.op.lista("campos");
    if pedidos.is_empty() && c.op.bool("detectar", true) {
        pedidos = detectar(ruta, c.clave().as_deref())?;
        if pedidos.is_empty() {
            bail!("No se han encontrado huecos que rellenar. Añade los campos a mano en el editor");
        }
        c.avisar(format!("{} campos detectados automáticamente", pedidos.len()));
    }
    if pedidos.is_empty() {
        bail!("Añade al menos un campo");
    }
    let mut d = c.cargar(ruta)?;
    let idx = d.get_pages();
    let mut p = Pintor::default();
    let mut nombres: HashSet<String> = campos(&d).into_iter().map(|c| c.nombre).collect();
    let mut nuevos: Vec<Object> = Vec::new();
    for (i, v) in pedidos.iter().enumerate() {
        let op = Op(v);
        let n = v["pagina"].as_u64().unwrap_or(1) as u32;
        let Some(&pid) = idx.get(&n) else { bail!("La página {n} no existe") };
        let g = Geo::de(&d, pid);
        let (x, y, w, h) = (op.num("x", 0.0), op.num("y", 0.0), op.num("w", 120.0).max(6.0), op.num("h", 18.0).max(6.0));
        let base = op.texto("nombre", &format!("campo{}", i + 1)).replace('.', " ").trim().to_string();
        let mut nom = base.clone();
        let mut k = 2;
        while !nombres.insert(nom.clone()) {
            nom = format!("{base} {k}");
            k += 1;
        }
        let borde = op.bool("borde", true);
        let obl = if op.bool("obligatorio", false) { 2 } else { 0 };
        let m = g.matriz();
        let gm = [m[0], m[1], m[2], m[3], 0.0, 0.0];
        let opciones: Vec<String> = op.lista("opciones").iter().filter_map(|o| o.as_str().map(str::to_string)).filter(|o| !o.trim().is_empty()).collect();
        let mk = |b: bool| if b { dictionary! {"BC" => arr(&[0.45])} } else { Dictionary::new() };
        let base_w = |r: [f32; 4]| dictionary! {"Type" => "Annot", "Subtype" => "Widget", "F" => 4, "P" => pid, "Rect" => arr(&r), "MK" => mk(borde)};
        let tipo = op.texto("tipo", "texto");
        let mut anots = Vec::new();
        match tipo.as_str() {
            "texto" | "desplegable" | "lista" => {
                let multi = tipo == "texto" && op.bool("multilinea", false);
                let valor = op.texto("valor", "");
                let visible = if tipo == "lista" { opciones.join("\n") } else { valor.clone() };
                let ap = apariencia_texto(&mut d, &mut p, w, h, &visible, multi || tipo == "lista", borde, gm)?;
                let mut a = base_w(g.rect_usuario(x, y, w, h));
                a.set("T", cadena(&nom));
                a.set("DA", Object::string_literal("/Helv 0 Tf 0 0 0.2 rg"));
                a.set("AP", dictionary! {"N" => ap});
                if tipo == "texto" {
                    a.set("FT", "Tx");
                    a.set("Ff", obl | if multi { MULTILINEA } else { 0 });
                } else {
                    if opciones.is_empty() {
                        bail!("El campo «{nom}» necesita opciones");
                    }
                    a.set("FT", "Ch");
                    a.set("Ff", obl | if tipo == "desplegable" { COMBO } else { 0 });
                    a.set("Opt", opciones.iter().map(|o| cadena(o)).collect::<Vec<_>>());
                }
                if !valor.is_empty() {
                    a.set("V", cadena(&valor));
                }
                anots.push(d.add_object(a));
                nuevos.push(anots[0].into());
            }
            "casilla" => {
                let on = v["valor"].as_bool().unwrap_or(false);
                let mut a = base_w(g.rect_usuario(x, y, w, h));
                let ap = marcas(&mut d, &p, w, h, false, borde, gm, "Si");
                for (k, o) in [("T", cadena(&nom)), ("FT", "Btn".into()), ("Ff", obl.into()), ("AP", ap), ("AS", if on { "Si" } else { "Off" }.into()), ("V", if on { "Si" } else { "Off" }.into())] {
                    a.set(k, o);
                }
                anots.push(d.add_object(a));
                nuevos.push(anots[0].into());
            }
            "opciones" => {
                if opciones.len() < 2 {
                    bail!("El campo «{nom}» necesita al menos dos opciones");
                }
                let padre = d.new_object_id();
                // Una opción debajo de otra, con su texto al lado.
                let alto = h / opciones.len() as f32;
                let lado = (alto * 0.75).min(14.0);
                let mut capa = Capa::nueva(g);
                for (j, o) in opciones.iter().enumerate() {
                    let yy = y + alto * j as f32 + (alto - lado) / 2.0;
                    let mut a = base_w(g.rect_usuario(x, yy, lado, lado));
                    let est = j.to_string();
                    a.set("Parent", padre);
                    a.set("AP", marcas(&mut d, &p, lado, lado, true, true, gm, &est));
                    a.set("AS", "Off");
                    anots.push(d.add_object(a));
                    capa.texto(&mut d, &mut p, x + lado + 5.0, g.alto() - yy - lado * 0.78, &Letra { archivo: "arial.ttf", tam: (lado * 0.85).max(6.0), color: [0.0; 3] }, o)?;
                }
                capa.aplicar(&mut d, &mut p, pid, false)?;
                d.set_object(padre, dictionary! {
                    "FT" => "Btn", "Ff" => RADIO | (1 << 14) | obl, "T" => cadena(&nom), "V" => "Off",
                    "Opt" => opciones.iter().map(|o| cadena(o)).collect::<Vec<_>>(), "Kids" => anots.iter().map(|a| Object::Reference(*a)).collect::<Vec<_>>(),
                });
                nuevos.push(padre.into());
            }
            t => bail!("Tipo de campo desconocido: «{t}»"),
        }
        let lista = d.get_dictionary(pid)?.get(b"Annots").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default();
        let lista: Vec<Object> = lista.into_iter().chain(anots.into_iter().map(Object::Reference)).collect();
        d.get_dictionary_mut(pid)?.set("Annots", lista);
    }
    p.cerrar(&mut d)?;
    let helv = d.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding"});
    let cat = d.trailer.get(b"Root")?.as_reference()?;
    let viejos = d.catalog()?.get(b"AcroForm").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok()).and_then(|f| f.get(b"Fields").ok()).and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default();
    let f = sub_dic(&mut d, cat, b"AcroForm")?;
    f.set("Fields", viejos.into_iter().chain(nuevos).collect::<Vec<_>>());
    if !f.has(b"DR") {
        f.set("DR", dictionary! {"Font" => dictionary!{"Helv" => helv}});
        f.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
    }
    let s = c.destino(ruta, "_formulario", "pdf")?;
    guardar(&mut d, &s)?;
    Ok(vec![s])
}

/// Apariencias «marcada» y «sin marcar» de una casilla o de un botón de opción.
fn marcas(d: &mut Document, p: &Pintor, w: f32, h: f32, redonda: bool, borde: bool, m: [f32; 6], estado: &str) -> Object {
    let mut n = Dictionary::new();
    for on in [true, false] {
        let mut c = Capa::nueva(Geo { caja: [0.0, 0.0, w, h], giro: 0 });
        let b = borde.then_some(([0.35; 3], 0.8));
        if redonda {
            c.elipse(0.6, 0.6, w - 1.2, h - 1.2, None, b);
            if on {
                c.elipse(w * 0.27, h * 0.27, w * 0.46, h * 0.46, Some([0.0, 0.0, 0.2]), None);
            }
        } else {
            c.rectangulo(0.5, 0.5, w - 1.0, h - 1.0, None, b);
            if on {
                c.trazo(&[(w * 0.22, h * 0.5), (w * 0.42, h * 0.27), (w * 0.78, h * 0.76)], [0.0, 0.0, 0.2], w.min(h) * 0.12);
            }
        }
        n.set(if on { estado } else { "Off" }, c.objeto(d, p, m));
    }
    Object::Dictionary(dictionary! {"N" => n})
}

/// Busca huecos para rellenar: subrayados, líneas, recuadros vacíos y casillas.
pub fn detectar(ruta: &Path, clave: Option<&str>) -> Result<Vec<Value>> {
    let _g = vista::cerrojo();
    let doc = vista::abrir(ruta, clave)?;
    let mut r: Vec<Value> = Vec::new();
    for (i, pag) in doc.pages().iter().enumerate() {
        let g = vista::geo(&pag);
        let pal = vista::palabras(&pag);
        let ls = vista::lineas(pal.clone(), 1000.0);
        let mut z: Vec<(&str, [f32; 4])> = Vec::new();
        for w in &pal {
            let n = w.t.chars().filter(|c| *c == '_').count();
            if n >= 4 {
                // «Nombre:______»: el hueco es solo la parte subrayada.
                let total = w.t.chars().count();
                let antes = w.t.chars().take_while(|c| *c != '_').count();
                let x = w.x + w.w * antes as f32 / total as f32;
                z.push(("texto", [x, w.base - w.tam, w.x + w.w - x, w.tam * 1.25]));
            } else if w.t.starts_with(['☐', '□', '❏', '❑']) {
                z.push(("casilla", [w.x, w.y, w.h.min(w.tam), w.h.min(w.tam)]));
            }
        }
        // Segmentos y recuadros dibujados.
        let (mut hor, mut ver, mut caj) = (Vec::new(), Vec::new(), Vec::new());
        for o in pag.objects().iter() {
            if o.as_path_object().is_none() {
                continue;
            }
            let Ok(b) = o.bounds() else { continue };
            let (a, c) = g.a_visual(b.left().value, b.bottom().value);
            let (e, f) = g.a_visual(b.right().value, b.top().value);
            let q = [a.min(e), g.alto() - c.max(f), (a - e).abs(), (c - f).abs()];
            if q[3] < 2.0 && q[2] > 35.0 {
                hor.push(q);
            } else if q[2] < 2.0 && q[3] > 6.0 {
                ver.push(q);
            } else if q[2] < g.ancho() * 0.95 {
                caj.push(q);
            }
        }
        let dentro = |q: &[f32; 4]| pal.iter().any(|w| w.x + w.w / 2.0 > q[0] && w.x + w.w / 2.0 < q[0] + q[2] && w.y + w.h / 2.0 > q[1] && w.y + w.h / 2.0 < q[1] + q[3]);
        for q in &caj {
            if dentro(q) {
                continue;
            }
            if (6.0..=22.0).contains(&q[2]) && (q[2] - q[3]).abs() < 3.0 {
                z.push(("casilla", *q));
            } else if q[2] > 40.0 && (11.0..=160.0).contains(&q[3]) {
                z.push(("texto", [q[0] + 1.0, q[1] + 1.0, q[2] - 2.0, q[3] - 2.0]));
            }
        }
        for q in &hor {
            // Las líneas de una tabla tocan líneas verticales; los subrayados de texto tienen palabras encima.
            let tabla = ver.iter().any(|v| v[0] > q[0] - 3.0 && v[0] < q[0] + q[2] + 3.0 && v[1] < q[1] + 3.0 && v[1] + v[3] > q[1] - 3.0);
            let hueco = [q[0], q[1] - 14.0, q[2], 14.0];
            let solapa = caj.iter().any(|c| q[0] >= c[0] - 2.0 && q[0] + q[2] <= c[0] + c[2] + 2.0 && q[1] >= c[1] - 2.0 && q[1] <= c[1] + c[3] + 2.0);
            if !tabla && !solapa && !dentro(&hueco) && q[2] < g.ancho() * 0.85 && q[1] > 40.0 {
                z.push(("texto", hueco));
            }
        }
        z.sort_by(|a, b| (a.1[1] / 6.0).round().total_cmp(&(b.1[1] / 6.0).round()).then(a.1[0].total_cmp(&b.1[0])));
        let mut puestas: Vec<[f32; 4]> = Vec::new();
        for (tipo, q) in z {
            if puestas.iter().any(|p| (p[0] - q[0]).abs() < 5.0 && (p[1] - q[1]).abs() < 8.0) {
                continue;
            }
            puestas.push(q);
            let n = etiqueta(&ls, tipo, &q).unwrap_or_else(|| format!("{tipo}{}", r.len() + 1));
            r.push(json!({"tipo": tipo, "pagina": i + 1, "x": q[0], "y": q[1], "w": q[2], "h": q[3], "nombre": n, "borde": false, "multilinea": q[3] > 34.0}));
        }
    }
    Ok(r)
}

/// Texto más cercano: a la izquierda en un campo, a la derecha en una casilla, o justo encima.
fn etiqueta(ls: &[vista::Linea], tipo: &str, q: &[f32; 4]) -> Option<String> {
    let cy = q[1] + q[3] / 2.0;
    let limpio = |v: Vec<&str>| {
        let t = v.join(" ").replace('_', "").trim_matches([' ', ':', '.', '☐', '□', '(', ')']).chars().take(50).collect::<String>();
        (t.chars().filter(|c| c.is_alphabetic()).count() >= 2).then_some(t)
    };
    for l in ls.iter().filter(|l| l.y - 3.0 < cy && l.y + l.h + 3.0 > cy) {
        let v: Vec<&vista::Palabra> = if tipo == "casilla" {
            l.palabras.iter().filter(|w| w.x >= q[0] + q[2] - 2.0).collect()
        } else {
            let mut v: Vec<_> = l.palabras.iter().filter(|w| w.x < q[0] - 1.0).collect();
            // Solo lo que hay tras el hueco anterior: «Nombre ____ Apellidos ____».
            if let Some(k) = v.iter().rposition(|w| w.t.contains("____")) {
                v.drain(..=k);
            }
            v
        };
        let mut sel: Vec<&str> = Vec::new();
        let mut ant: Option<&vista::Palabra> = None;
        let orden: Vec<_> = if tipo == "casilla" { v } else { v.into_iter().rev().collect() };
        for w in orden {
            let salto = ant.map_or(0.0, |a| if tipo == "casilla" { w.x - a.x - a.w } else { a.x - w.x - w.w });
            if salto > w.tam * 1.6 {
                break;
            }
            sel.push(&w.t);
            ant = Some(w);
        }
        if tipo != "casilla" {
            sel.reverse();
        }
        if let Some(t) = limpio(sel) {
            return Some(t);
        }
    }
    ls.iter().rev().find(|l| l.y + l.h <= q[1] + 3.0 && q[1] - l.y - l.h < 14.0 && l.x < q[0] + q[2] && l.x + l.w > q[0]).and_then(|l| limpio(vec![&l.texto()]))
}
