//! Unir, dividir, extraer, eliminar, organizar, rotar y recortar.
use crate::comun::*;
use crate::dibujo::{anadir_pagina, documento};
use anyhow::{anyhow, bail, Result};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

/// Pieza del documento resultante.
#[derive(Clone, Debug)]
pub enum Pieza {
    Pagina { doc: usize, pagina: u32, giro: i64 },
    Blanco,
}

#[derive(Clone, Debug)]
pub struct Marcador {
    pub titulo: String,
    pub pagina: Option<ObjectId>,
    pub hijos: Vec<Marcador>,
}

/// Destinos con nombre de un documento (Dests antiguo y árbol Names).
pub fn destinos(doc: &Document) -> HashMap<Vec<u8>, Object> {
    let mut r = HashMap::new();
    let Ok(cat) = doc.catalog() else { return r };
    if let Ok(d) = doc.get_dict_in_dict(cat, b"Dests") {
        for (k, v) in d.iter() {
            r.insert(k.clone(), v.clone());
        }
    }
    if let Ok(n) = doc.get_dict_in_dict(cat, b"Names") {
        let mut cola: Vec<Object> = n.get(b"Dests").cloned().into_iter().collect();
        let mut vistos = 0;
        while let Some(o) = cola.pop() {
            vistos += 1;
            if vistos > 100_000 {
                break;
            }
            let Ok((_, Object::Dictionary(d))) = doc.dereference(&o) else { continue };
            if let Ok(a) = d.get(b"Names").and_then(|x| doc.dereference(x)).and_then(|x| x.1.as_array()) {
                for p in a.chunks(2) {
                    if let [Object::String(k, _), v] = p {
                        r.insert(k.clone(), v.clone());
                    }
                }
            }
            if let Ok(a) = d.get(b"Kids").and_then(|x| doc.dereference(x)).and_then(|x| x.1.as_array()) {
                cola.extend(a.iter().cloned());
            }
        }
    }
    r
}

pub fn destino_explicito(doc: &Document, nombres: &HashMap<Vec<u8>, Object>, o: &Object) -> Option<Vec<Object>> {
    let o = doc.dereference(o).ok()?.1;
    match o {
        Object::Array(a) => Some(a.clone()),
        Object::String(k, _) | Object::Name(k) => match doc.dereference(nombres.get(k)?).ok()?.1 {
            Object::Array(a) => Some(a.clone()),
            Object::Dictionary(d) => doc.dereference(d.get(b"D").ok()?).ok()?.1.as_array().ok().cloned(),
            _ => None,
        },
        _ => None,
    }
}

pub fn marcadores(doc: &Document, nombres: &HashMap<Vec<u8>, Object>) -> Vec<Marcador> {
    fn nivel(doc: &Document, nombres: &HashMap<Vec<u8>, Object>, primero: Option<ObjectId>, vistos: &mut HashSet<ObjectId>, prof: usize) -> Vec<Marcador> {
        let mut r = Vec::new();
        let mut sig = primero;
        while let Some(id) = sig {
            if prof > 20 || !vistos.insert(id) {
                break;
            }
            let Ok(d) = doc.get_dictionary(id) else { break };
            let titulo = d.get(b"Title").and_then(|t| doc.dereference(t)).map(|t| de_cadena(t.1)).unwrap_or_default();
            let dest = d.get(b"Dest").ok().cloned().or_else(|| {
                let a = doc.get_dict_in_dict(d, b"A").ok()?;
                a.get(b"D").ok().cloned()
            });
            let pagina = dest.and_then(|o| destino_explicito(doc, nombres, &o)).and_then(|a| a.first()?.as_reference().ok());
            let hijos = nivel(doc, nombres, d.get(b"First").and_then(Object::as_reference).ok(), vistos, prof + 1);
            r.push(Marcador { titulo, pagina, hijos });
            sig = d.get(b"Next").and_then(Object::as_reference).ok();
        }
        r
    }
    let Ok(cat) = doc.catalog() else { return vec![] };
    let Ok(o) = doc.get_dict_in_dict(cat, b"Outlines") else { return vec![] };
    nivel(doc, nombres, o.get(b"First").and_then(Object::as_reference).ok(), &mut HashSet::new(), 0)
}

/// Copia objetos entre documentos arrastrando solo lo que se usa.
struct Copiador<'a> {
    src: &'a Document,
    mapa: HashMap<ObjectId, ObjectId>,
    paginas: HashMap<ObjectId, Option<ObjectId>>,
    nombres: HashMap<Vec<u8>, Object>,
    cola: VecDeque<(ObjectId, ObjectId)>,
}

impl<'a> Copiador<'a> {
    fn nuevo(src: &'a Document) -> Self {
        let paginas = src.get_pages().into_values().map(|p| (p, None)).collect();
        Copiador { src, mapa: HashMap::new(), paginas, nombres: destinos(src), cola: VecDeque::new() }
    }
    fn obj(&mut self, dst: &mut Document, o: &Object) -> Object {
        match o {
            Object::Reference(id) => {
                if let Some(p) = self.paginas.get(id) {
                    return p.map(Object::Reference).unwrap_or(Object::Null);
                }
                if let Some(n) = self.mapa.get(id) {
                    return (*n).into();
                }
                if !self.src.has_object(*id) {
                    return Object::Null;
                }
                let n = dst.new_object_id();
                self.mapa.insert(*id, n);
                self.cola.push_back((*id, n));
                n.into()
            }
            Object::Array(a) => Object::Array(a.iter().map(|x| self.obj(dst, x)).collect()),
            Object::Dictionary(d) => Object::Dictionary(self.dic(dst, d)),
            Object::Stream(s) => {
                let mut n = s.clone();
                n.dict = self.dic(dst, &s.dict);
                Object::Stream(n)
            }
            otro => otro.clone(),
        }
    }
    fn dic(&mut self, dst: &mut Document, d: &Dictionary) -> Dictionary {
        let mut n = Dictionary::new();
        // Los destinos con nombre dejarían de existir: se convierten en explícitos.
        let es_goto = matches!(d.get(b"S"), Ok(Object::Name(s)) if s == b"GoTo");
        for (k, v) in d.iter() {
            let v = if k == b"Dest" || k == b"D" && es_goto {
                destino_explicito(self.src, &self.nombres, v).map(Object::Array).unwrap_or_else(|| v.clone())
            } else {
                v.clone()
            };
            n.set(k.clone(), self.obj(dst, &v));
        }
        n
    }
    fn vaciar(&mut self, dst: &mut Document) {
        while let Some((viejo, nuevo)) = self.cola.pop_front() {
            if let Ok(o) = self.src.get_object(viejo) {
                let c = self.obj(dst, &o.clone());
                dst.set_object(nuevo, c);
            }
        }
    }
}

/// Monta un documento nuevo con las piezas pedidas. `titulos` crea un marcador por archivo.
pub fn montar(docs: &[Document], piezas: &[Pieza], titulos: Option<&[String]>) -> Result<Document> {
    let mut dst = documento();
    let mut copias: Vec<Copiador> = docs.iter().map(Copiador::nuevo).collect();
    let indices: Vec<_> = docs.iter().map(|d| d.get_pages()).collect();
    let mut tam = (595.28, 841.89);
    let mut plan = Vec::new();
    // Primero se reservan las páginas, para que los enlaces entre ellas funcionen.
    for p in piezas {
        match p {
            Pieza::Blanco => {
                anadir_pagina(&mut dst, tam.0, tam.1)?;
            }
            Pieza::Pagina { doc, pagina, giro } => {
                let viejo = *indices.get(*doc).and_then(|i| i.get(pagina)).ok_or_else(|| anyhow!("La página {pagina} no existe"))?;
                let g = Geo::de(&docs[*doc], viejo);
                tam = (g.ancho(), g.alto());
                let nuevo = anadir_pagina(&mut dst, tam.0, tam.1)?;
                copias[*doc].paginas.entry(viejo).and_modify(|x| {
                    x.get_or_insert(nuevo);
                });
                plan.push((*doc, viejo, nuevo, *giro));
            }
        }
    }
    let padre = dst.catalog()?.get(b"Pages")?.clone();
    for (i, viejo, nuevo, giro) in plan {
        let mut d = docs[i].get_dictionary(viejo)?.clone();
        for k in [&b"Parent"[..], b"B", b"StructParents", b"Thumb", b"PieceInfo"] {
            d.remove(k);
        }
        for k in [&b"MediaBox"[..], b"CropBox", b"Rotate", b"Resources"] {
            if let Some(v) = heredado(&docs[i], viejo, k) {
                d.set(k, v);
            }
        }
        let g = Geo::de(&docs[i], viejo);
        if giro != 0 || g.giro != 0 {
            d.set("Rotate", (g.giro + giro).rem_euclid(360));
        }
        let mut n = copias[i].dic(&mut dst, &d);
        n.set("Parent", padre.clone());
        dst.set_object(nuevo, n);
        copias[i].vaciar(&mut dst);
    }
    unir_formularios(docs, &mut copias, &mut dst)?;
    for (c, d) in copias.iter_mut().zip(docs) {
        if let Ok(oc) = d.catalog().and_then(|c| c.get(b"OCProperties")) {
            let o = c.obj(&mut dst, &oc.clone());
            c.vaciar(&mut dst);
            dst.catalog_mut()?.set("OCProperties", o);
            break;
        }
    }
    let mut arbol = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        let m = traducir(&marcadores(d, &copias[i].nombres), &copias[i].paginas);
        match titulos {
            Some(t) => {
                let primera = d.get_pages().values().find_map(|p| copias[i].paginas[p]);
                arbol.push(Marcador { titulo: t[i].clone(), pagina: primera, hijos: m });
            }
            None => arbol.extend(m),
        }
    }
    escribir_marcadores(&mut dst, &arbol)?;
    if docs.len() == 1 {
        if let Ok(info) = docs[0].trailer.get(b"Info").and_then(|o| docs[0].dereference(o)).and_then(|o| o.1.as_dict()) {
            let mut n = Dictionary::new();
            for k in [&b"Title"[..], b"Author", b"Subject", b"Keywords"] {
                if let Ok(v) = info.get(k).and_then(|v| docs[0].dereference(v)) {
                    n.set(k, v.1.clone());
                }
            }
            let id = dst.add_object(n);
            dst.trailer.set("Info", id);
        }
    }
    Ok(dst)
}

fn traducir(m: &[Marcador], pags: &HashMap<ObjectId, Option<ObjectId>>) -> Vec<Marcador> {
    let mut r = Vec::new();
    for x in m {
        let hijos = traducir(&x.hijos, pags);
        let pagina = x.pagina.and_then(|p| pags.get(&p).copied().flatten());
        if pagina.is_some() {
            r.push(Marcador { titulo: x.titulo.clone(), pagina, hijos });
        } else {
            r.extend(hijos);
        }
    }
    r
}

pub fn escribir_marcadores(doc: &mut Document, arbol: &[Marcador]) -> Result<()> {
    fn nivel(doc: &mut Document, m: &[Marcador], padre: ObjectId) -> (Option<ObjectId>, Option<ObjectId>, i64) {
        let ids: Vec<ObjectId> = m.iter().map(|_| doc.new_object_id()).collect();
        let mut total = 0;
        for (i, x) in m.iter().enumerate() {
            let mut d = dictionary! {"Title" => cadena(&x.titulo), "Parent" => padre};
            if let Some(p) = x.pagina {
                d.set("Dest", vec![p.into(), "Fit".into()]);
            }
            if i > 0 {
                d.set("Prev", ids[i - 1]);
            }
            if i + 1 < ids.len() {
                d.set("Next", ids[i + 1]);
            }
            let (a, b, n) = nivel(doc, &x.hijos, ids[i]);
            if let (Some(a), Some(b)) = (a, b) {
                d.set("First", a);
                d.set("Last", b);
                d.set("Count", -n);
            }
            doc.set_object(ids[i], d);
            total += 1;
        }
        (ids.first().copied(), ids.last().copied(), total)
    }
    if arbol.is_empty() {
        return Ok(());
    }
    let raiz = doc.new_object_id();
    let (a, b, n) = nivel(doc, arbol, raiz);
    doc.set_object(raiz, dictionary! {"Type" => "Outlines", "First" => a.unwrap(), "Last" => b.unwrap(), "Count" => n});
    doc.catalog_mut()?.set("Outlines", raiz);
    Ok(())
}

fn unir_formularios(docs: &[Document], copias: &mut [Copiador], dst: &mut Document) -> Result<()> {
    let mut campos: Vec<Object> = Vec::new();
    let mut nombres: HashSet<String> = HashSet::new();
    let mut dr = Dictionary::new();
    let mut da = None;
    for (d, c) in docs.iter().zip(copias) {
        let Ok(f) = d.catalog().and_then(|x| d.get_dict_in_dict(x, b"AcroForm")) else { continue };
        let f = f.clone();
        let Ok(raices) = f.get(b"Fields").and_then(|x| d.dereference(x)).and_then(|x| x.1.as_array()) else { continue };
        for r in raices {
            let Some(n) = r.as_reference().ok().and_then(|id| c.mapa.get(&id).copied()) else { continue };
            let campo = dst.get_dictionary_mut(n)?;
            let base = campo.get(b"T").map(de_cadena).unwrap_or_default();
            let mut t = base.clone();
            let mut k = 2;
            while !nombres.insert(t.clone()) {
                t = format!("{base}_{k}");
                k += 1;
            }
            if t != base {
                campo.set("T", cadena(&t));
            }
            campos.push(n.into());
        }
        if let Ok(r) = d.get_dict_in_dict(&f, b"DR") {
            for (k, v) in r.clone().iter() {
                let Ok((_, Object::Dictionary(sub))) = d.dereference(v) else { continue };
                let nuevo = c.dic(dst, &sub.clone());
                if !dr.has(k) {
                    dr.set(k.clone(), Dictionary::new());
                }
                let junto = dr.get_mut(k)?.as_dict_mut()?;
                for (a, b) in nuevo.iter() {
                    if !junto.has(a) {
                        junto.set(a.clone(), b.clone());
                    }
                }
            }
        }
        da = da.or_else(|| f.get(b"DA").ok().cloned());
        c.vaciar(dst);
    }
    if !campos.is_empty() {
        let mut f = dictionary! {"Fields" => campos, "DR" => dr};
        if let Some(x) = da {
            f.set("DA", x);
        }
        let id = dst.add_object(f);
        dst.catalog_mut()?.set("AcroForm", id);
    }
    Ok(())
}

fn todas(doc: usize, pags: &[u32]) -> Vec<Pieza> {
    pags.iter().map(|p| Pieza::Pagina { doc, pagina: *p, giro: 0 }).collect()
}

pub fn unir(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if e.len() < 2 {
        bail!("Añade al menos dos PDF para unirlos");
    }
    let mut docs = Vec::new();
    let mut piezas = Vec::new();
    for (i, r) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(r));
        let d = c.cargar(r)?;
        piezas.extend(todas(i, &d.get_pages().into_keys().collect::<Vec<_>>()));
        docs.push(d);
    }
    let titulos: Vec<String> = e.iter().map(|r| r.file_stem().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let mut d = montar(&docs, &piezas, c.op.bool("marcadores", true).then_some(&titulos[..]))?;
    let s = c.destino_nombre(&c.op.texto("nombre", "unido"), "pdf")?;
    guardar(&mut d, &s)?;
    Ok(vec![s])
}

pub fn dividir(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for ruta in e {
        let d = c.cargar(ruta)?;
        let total = d.get_pages().len() as u32;
        let todas_p: Vec<u32> = (1..=total).collect();
        let gr: Vec<Vec<u32>> = match c.op.texto("modo", "rangos").as_str() {
            "rangos" => grupos(&c.op.texto("rangos", ""), total)?,
            "fijo" => todas_p.chunks((c.op.num("cada", 1.0) as usize).max(1)).map(<[u32]>::to_vec).collect(),
            "paginas" => todas_p.chunks(1).map(<[u32]>::to_vec).collect(),
            "tamano" => por_tamano(&d, &todas_p, (c.op.num("mb", 5.0) * 1_048_576.0) as usize, c)?,
            "marcadores" => {
                let idx: HashMap<ObjectId, u32> = d.get_pages().into_iter().map(|(n, i)| (i, n)).collect();
                let mut ini: Vec<u32> = marcadores(&d, &destinos(&d)).iter().filter_map(|m| idx.get(&m.pagina?).copied()).collect();
                if ini.is_empty() {
                    bail!("El documento no tiene marcadores");
                }
                ini.push(1);
                ini.sort();
                ini.dedup();
                ini.iter().enumerate().map(|(i, a)| (*a..ini.get(i + 1).copied().unwrap_or(total + 1)).collect()).collect()
            }
            m => bail!("Modo de división desconocido: {m}"),
        };
        r.extend(escribir_grupos(c, ruta, d, gr)?);
    }
    Ok(r)
}

pub fn escribir_grupos(c: &Ctx, ruta: &PathBuf, d: Document, gr: Vec<Vec<u32>>) -> Result<Vec<PathBuf>> {
    let docs = [d];
    if c.op.bool("unir", false) {
        let j: Vec<u32> = gr.concat();
        let mut n = montar(&docs, &todas(0, &j), None)?;
        let s = c.destino(ruta, "_rangos", "pdf")?;
        guardar(&mut n, &s)?;
        return Ok(vec![s]);
    }
    let mut r = Vec::new();
    for (i, g) in gr.iter().enumerate() {
        c.progreso(i, gr.len(), &format!("Parte {} de {}", i + 1, gr.len()));
        let mut n = montar(&docs, &todas(0, g), None)?;
        let (a, b) = (g[0], g[g.len() - 1]);
        let s = c.destino(ruta, &if a == b { format!("_p{a}") } else { format!("_p{a}-{b}") }, "pdf")?;
        guardar(&mut n, &s)?;
        r.push(s);
    }
    Ok(r)
}

fn por_tamano(d: &Document, pags: &[u32], max: usize, c: &Ctx) -> Result<Vec<Vec<u32>>> {
    let docs = std::slice::from_ref(d);
    let mide = |g: &[u32]| -> Result<usize> { Ok(a_bytes(&mut montar(docs, &todas(0, g), None)?)?.len()) };
    let mut r = Vec::new();
    let mut i = 0;
    while i < pags.len() {
        c.progreso(i, pags.len(), "Calculando tamaños");
        // Búsqueda binaria del mayor tramo que cabe.
        let (mut a, mut b) = (1, pags.len() - i);
        while a < b {
            let m = (a + b).div_ceil(2);
            if mide(&pags[i..i + m])? <= max { a = m } else { b = m - 1 }
        }
        if a == 1 && mide(&pags[i..i + 1])? > max {
            c.avisar(format!("La página {} supera por sí sola el tamaño pedido", pags[i]));
        }
        r.push(pags[i..i + a].to_vec());
        i += a;
    }
    Ok(r)
}

pub fn extraer(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    seleccion(c, e, "_extraidas", |p, t| rangos(p, t))
}

pub fn eliminar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if c.op.opcional("paginas").is_none() {
        bail!("Indica qué páginas quieres eliminar");
    }
    seleccion(c, e, "_sin_paginas", |p, t| {
        let q = rangos(p, t)?;
        let r: Vec<u32> = (1..=t).filter(|x| !q.contains(x)).collect();
        if r.is_empty() {
            bail!("No se pueden eliminar todas las páginas");
        }
        Ok(r)
    })
}

fn seleccion(c: &Ctx, e: &[PathBuf], suf: &str, f: impl Fn(&str, u32) -> Result<Vec<u32>>) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let d = c.cargar(ruta)?;
        let p = f(&c.op.texto("paginas", ""), d.get_pages().len() as u32)?;
        let mut n = montar(&[d], &todas(0, &p), None)?;
        let s = c.destino(ruta, suf, "pdf")?;
        guardar(&mut n, &s)?;
        r.push(s);
    }
    Ok(r)
}

/// `secuencia`: [{archivo, pagina, giro} | {blanco: true}]
pub fn organizar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let docs = e.iter().map(|r| c.cargar(r)).collect::<Result<Vec<_>>>()?;
    let mut piezas = Vec::new();
    for p in c.op.lista("secuencia") {
        if p["blanco"].as_bool() == Some(true) {
            piezas.push(Pieza::Blanco);
        } else {
            piezas.push(Pieza::Pagina { doc: p["archivo"].as_u64().unwrap_or(0) as usize, pagina: p["pagina"].as_u64().unwrap_or(0) as u32, giro: p["giro"].as_i64().unwrap_or(0) });
        }
    }
    if piezas.is_empty() {
        // Sin editor visual: orden escrito a mano, p. ej. «3,1,2».
        for (i, d) in docs.iter().enumerate() {
            let orden = rangos(&c.op.texto("orden", ""), d.get_pages().len() as u32)?;
            piezas.extend(todas(i, &orden));
        }
    }
    if piezas.iter().all(|p| matches!(p, Pieza::Blanco)) {
        bail!("El documento tiene que conservar alguna página");
    }
    let mut n = montar(&docs, &piezas, None)?;
    let s = c.destino(&e[0], "_organizado", "pdf")?;
    guardar(&mut n, &s)?;
    Ok(vec![s])
}

pub fn rotar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let g = c.op.num("grados", 90.0) as i64;
    if g % 90 != 0 {
        bail!("El giro debe ser 90, 180 o 270 grados");
    }
    let solo = c.op.texto("orientacion", "todas");
    por_pagina(c, e, "_rotado", |d, id| {
        let geo = Geo::de(d, id);
        let vertical = geo.alto() >= geo.ancho();
        if solo == "verticales" && !vertical || solo == "horizontales" && vertical {
            return Ok(());
        }
        d.get_dictionary_mut(id)?.set("Rotate", (geo.giro + g).rem_euclid(360));
        Ok(())
    })
}

/// Recorta por rectángulo visible (x, y, w, h en puntos) o por márgenes en milímetros.
pub fn recortar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mm = 72.0 / 25.4;
    let zona = c.op.0["zona"].clone();
    let r = por_pagina(c, e, "_recortado", |d, id| {
        let g = Geo::de(d, id);
        let n = |k: &str| zona[k].as_f64().unwrap_or(0.0) as f32;
        let (x, y, w, h) = if zona.is_object() {
            (n("x"), n("y"), n("w"), n("h"))
        } else {
            let m = |k: &str| c.op.num(k, 0.0) * mm;
            (m("izquierda"), m("arriba"), g.ancho() - m("izquierda") - m("derecha"), g.alto() - m("arriba") - m("abajo"))
        };
        let (x, y) = (x.max(0.0), y.max(0.0));
        let (w, h) = (w.min(g.ancho() - x), h.min(g.alto() - y));
        if w < 5.0 || h < 5.0 {
            bail!("El recorte deja la página vacía");
        }
        let caja = arr(&g.rect_usuario(x, y, w, h));
        let p = d.get_dictionary_mut(id)?;
        for k in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
            p.remove(k);
        }
        p.set("MediaBox", caja.clone());
        p.set("CropBox", caja);
        Ok(())
    })?;
    c.avisar("El recorte oculta lo que queda fuera, pero no lo borra. Para eliminar datos usa Censurar PDF");
    Ok(r)
}

/// Aplica un cambio a las páginas elegidas de cada archivo.
pub fn por_pagina(c: &Ctx, e: &[PathBuf], suf: &str, f: impl Fn(&mut Document, ObjectId) -> Result<()>) -> Result<Vec<PathBuf>> {
    let mut r = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let idx = d.get_pages();
        for p in rangos(&c.op.texto("paginas", ""), idx.len() as u32)? {
            f(&mut d, idx[&p])?;
        }
        let s = c.destino(ruta, suf, "pdf")?;
        guardar(&mut d, &s)?;
        r.push(s);
    }
    Ok(r)
}
