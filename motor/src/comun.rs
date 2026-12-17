//! Utilidades compartidas: carga y guardado, rangos de páginas, geometría y opciones.
use anyhow::{anyhow, bail, Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, SaveOptions};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Todo lo que una herramienta necesita para trabajar.
pub struct Ctx<'a> {
    pub salida: PathBuf,
    pub op: Op<'a>,
    pub progreso: &'a (dyn Fn(f32, &str) + Sync),
    pub avisos: Mutex<Vec<String>>,
}

impl Ctx<'_> {
    pub fn avisar(&self, texto: impl Into<String>) {
        let texto = texto.into();
        let mut a = self.avisos.lock().unwrap();
        if !a.contains(&texto) {
            a.push(texto);
        }
    }
    pub fn progreso(&self, hecho: usize, total: usize, texto: &str) {
        (self.progreso)(hecho as f32 / total.max(1) as f32, texto);
    }
    /// Ruta de salida que nunca pisa un archivo existente.
    pub fn destino(&self, origen: &Path, sufijo: &str, ext: &str) -> Result<PathBuf> {
        let base = origen.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "documento".into());
        self.destino_nombre(&format!("{base}{sufijo}"), ext)
    }
    pub fn destino_nombre(&self, nombre: &str, ext: &str) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.salida).with_context(|| format!("No se puede crear la carpeta {}", self.salida.display()))?;
        let limpio: String = nombre.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(120).collect();
        let limpio = limpio.trim().trim_end_matches('.').to_string();
        let limpio = if limpio.is_empty() { "documento".to_string() } else { limpio };
        Ok(libre(&self.salida, &format!("{limpio}.{ext}")))
    }
    pub fn clave(&self) -> Option<String> {
        self.op.opcional("clave")
    }
    pub fn cargar(&self, ruta: &Path) -> Result<Document> {
        cargar(ruta, self.clave().as_deref())
    }
}

/// Opciones en JSON con valores por defecto.
#[derive(Clone, Copy)]
pub struct Op<'a>(pub &'a Value);

impl Op<'_> {
    pub fn opcional(&self, k: &str) -> Option<String> {
        match &self.0[k] {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    pub fn texto(&self, k: &str, def: &str) -> String {
        self.opcional(k).unwrap_or_else(|| def.to_string())
    }
    pub fn num(&self, k: &str, def: f32) -> f32 {
        match &self.0[k] {
            Value::Number(n) => n.as_f64().unwrap_or(def as f64) as f32,
            Value::String(s) => s.trim().replace(',', ".").parse().unwrap_or(def),
            _ => def,
        }
    }
    pub fn bool(&self, k: &str, def: bool) -> bool {
        match &self.0[k] {
            Value::Bool(b) => *b,
            Value::String(s) => s == "true" || s == "si",
            _ => def,
        }
    }
    pub fn lista(&self, k: &str) -> Vec<Value> {
        self.0[k].as_array().cloned().unwrap_or_default()
    }
}

pub fn cargar(ruta: &Path, clave: Option<&str>) -> Result<Document> {
    let datos = std::fs::read(ruta).with_context(|| format!("No se puede leer {}", ruta.display()))?;
    cargar_bytes(&datos, clave).with_context(|| nombre(ruta))
}

pub fn cargar_bytes(datos: &[u8], clave: Option<&str>) -> Result<Document> {
    let primero = match clave {
        Some(c) => Document::load_mem_with_options(datos, lopdf::LoadOptions::with_password(c)).or_else(|_| Document::load_mem(datos)),
        None => Document::load_mem(datos),
    };
    let doc = match primero {
        Ok(d) => d,
        Err(e) => {
            let t = e.to_string().to_lowercase();
            if t.contains("password") || t.contains("decrypt") {
                bail!("El PDF está protegido: escribe su contraseña correcta");
            }
            bail!("El PDF está dañado o no es un PDF válido ({e}). Prueba la herramienta Reparar PDF")
        }
    };
    if doc.is_encrypted() {
        bail!("El PDF está protegido: escribe su contraseña correcta");
    }
    if doc.get_pages().is_empty() {
        bail!("El PDF no contiene páginas legibles. Prueba la herramienta Reparar PDF");
    }
    Ok(doc)
}

/// Ruta que todavía no existe: añade «(2)», «(3)»... si hace falta.
pub fn libre(dir: &Path, archivo: &str) -> PathBuf {
    let (base, ext) = archivo.rsplit_once('.').unwrap_or((archivo, ""));
    let punto = if ext.is_empty() { "" } else { "." };
    (1..).map(|n| dir.join(if n == 1 { archivo.to_string() } else { format!("{base} ({n}){punto}{ext}") })).find(|p| !p.exists()).expect("siempre hay un nombre libre")
}

pub fn nombre(r: &Path) -> String {
    r.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn guardar(doc: &mut Document, ruta: &Path) -> Result<()> {
    let b = a_bytes(doc)?;
    std::fs::write(ruta, b).with_context(|| format!("No se puede escribir {}", ruta.display()))
}

fn preparar(doc: &mut Document, editable: bool) {
    // Los elementos del editor solo se conservan al editar: en otro caso ya no cuadrarían con la
    // página, o guardarían una copia de algo que se quería quitar.
    if !editable {
        if let Ok(c) = doc.catalog_mut() {
            c.remove(crate::apuntes::GUARDADO);
        }
    }
    for k in [&b"Prev"[..], b"XRefStm", b"Type", b"W", b"Index", b"Filter", b"DecodeParms", b"Length"] {
        doc.trailer.remove(k);
    }
    doc.prune_objects();
    doc.compress();
}

pub fn a_bytes(doc: &mut Document) -> Result<Vec<u8>> {
    bytes(doc, false)
}

/// Como `a_bytes`, pero con los elementos del editor dentro para poder seguir otro día.
pub fn a_bytes_editable(doc: &mut Document) -> Result<Vec<u8>> {
    bytes(doc, true)
}

fn bytes(doc: &mut Document, editable: bool) -> Result<Vec<u8>> {
    preparar(doc, editable);
    let mut b = Vec::new();
    doc.save_to(&mut b)?;
    Ok(b)
}

/// Guardado compacto con flujos de objetos (PDF 1.5).
pub fn a_bytes_compacto(doc: &mut Document) -> Result<Vec<u8>> {
    preparar(doc, false);
    if doc.version.as_str() < "1.5" {
        doc.version = "1.5".into();
    }
    let mut b = Vec::new();
    let o = SaveOptions::builder().use_object_streams(true).use_xref_streams(true).compression_level(9).build();
    doc.save_with_options(&mut b, o)?;
    Ok(b)
}

/// Interpreta «1-3, 5, 8-fin, impares, pares, todas, ultima». Devuelve páginas desde 1.
pub fn rangos(texto: &str, total: u32) -> Result<Vec<u32>> {
    let mut v = Vec::new();
    for g in grupos(texto, total)? {
        for p in g {
            if !v.contains(&p) {
                v.push(p);
            }
        }
    }
    Ok(v)
}

/// Igual que `rangos`, pero conserva cada tramo separado por comas.
pub fn grupos(texto: &str, total: u32) -> Result<Vec<Vec<u32>>> {
    let t = texto.trim().to_lowercase();
    if t.is_empty() || t == "todas" || t == "all" {
        return Ok(vec![(1..=total).collect()]);
    }
    let un = |s: &str| -> Result<u32> {
        let s = s.trim();
        if ["fin", "end", "ultima", "última"].contains(&s) {
            return Ok(total);
        }
        let n: u32 = s.parse().map_err(|_| anyhow!("Rango de páginas no válido: «{s}»"))?;
        if n == 0 {
            bail!("Las páginas empiezan en 1");
        }
        Ok(n)
    };
    let mut r = Vec::new();
    for parte in t.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        match parte {
            "impares" => r.push((1..=total).step_by(2).collect()),
            "pares" => r.push((2..=total).step_by(2).collect()),
            _ => {
                let (a, b) = match parte.split_once('-') {
                    Some((a, b)) => (un(a)?, un(b)?),
                    None => {
                        let n = un(parte)?;
                        (n, n)
                    }
                };
                if a > total {
                    bail!("La página {a} no existe: el documento tiene {total}");
                }
                let b = b.min(total);
                r.push(if a <= b { (a..=b).collect() } else { (b..=a).rev().collect() });
            }
        }
    }
    r.retain(|g: &Vec<u32>| !g.is_empty());
    if r.is_empty() {
        bail!("No se ha indicado ninguna página");
    }
    Ok(r)
}

/// Valor de una clave que las páginas pueden heredar de su padre.
pub fn heredado(doc: &Document, pagina: ObjectId, clave: &[u8]) -> Option<Object> {
    let mut id = pagina;
    for _ in 0..64 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(v) = d.get(clave) {
            return doc.dereference(v).ok().map(|x| x.1.clone());
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

pub fn numero(doc: &Document, o: &Object) -> Option<f32> {
    match doc.dereference(o).ok()?.1 {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

pub fn rect(doc: &Document, o: &Object) -> Option<[f32; 4]> {
    let a = doc.dereference(o).ok()?.1.as_array().ok()?;
    let v: Vec<f32> = a.iter().filter_map(|x| numero(doc, x)).collect();
    if v.len() != 4 {
        return None;
    }
    Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

/// Geometría visible de una página. El espacio «visual» es lo que se ve en pantalla,
/// con origen abajo a la izquierda y con el giro de la página ya aplicado.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub caja: [f32; 4],
    pub giro: i64,
}

impl Geo {
    pub fn de(doc: &Document, pagina: ObjectId) -> Geo {
        let media = heredado(doc, pagina, b"MediaBox").and_then(|o| rect(doc, &o)).unwrap_or([0.0, 0.0, 595.28, 841.89]);
        let crop = heredado(doc, pagina, b"CropBox").and_then(|o| rect(doc, &o)).unwrap_or(media);
        let mut c = [crop[0].max(media[0]), crop[1].max(media[1]), crop[2].min(media[2]), crop[3].min(media[3])];
        if c[2] - c[0] < 1.0 || c[3] - c[1] < 1.0 {
            c = media;
        }
        let g = heredado(doc, pagina, b"Rotate").and_then(|o| numero(doc, &o)).unwrap_or(0.0) as i64;
        Geo { caja: c, giro: g.rem_euclid(360) / 90 * 90 }
    }
    pub fn ancho(&self) -> f32 {
        if self.giro % 180 == 0 { self.caja[2] - self.caja[0] } else { self.caja[3] - self.caja[1] }
    }
    pub fn alto(&self) -> f32 {
        if self.giro % 180 == 0 { self.caja[3] - self.caja[1] } else { self.caja[2] - self.caja[0] }
    }
    /// Matriz de visual a espacio de usuario.
    pub fn matriz(&self) -> [f32; 6] {
        let [x0, y0, x1, y1] = self.caja;
        match self.giro {
            90 => [0.0, 1.0, -1.0, 0.0, x1, y0],
            180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            270 => [0.0, -1.0, 1.0, 0.0, x0, y1],
            _ => [1.0, 0.0, 0.0, 1.0, x0, y0],
        }
    }
    pub fn a_usuario(&self, u: f32, v: f32) -> (f32, f32) {
        let m = self.matriz();
        (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5])
    }
    pub fn a_visual(&self, x: f32, y: f32) -> (f32, f32) {
        let [x0, y0, x1, y1] = self.caja;
        match self.giro {
            90 => (y - y0, x1 - x),
            180 => (x1 - x, y1 - y),
            270 => (y1 - y, x - x0),
            _ => (x - x0, y - y0),
        }
    }
    /// Rectángulo visual con origen arriba a la izquierda → rectángulo PDF.
    pub fn rect_usuario(&self, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
        let (a, b) = self.a_usuario(x, self.alto() - y);
        let (c, d) = self.a_usuario(x + w, self.alto() - y - h);
        [a.min(c), b.min(d), a.max(c), b.max(d)]
    }
}

/// Número real redondeado a 4 decimales, para no escribir colas de precisión.
pub fn real(x: f32) -> Object {
    Object::Real((x as f64 * 10_000.0).round() / 10_000.0)
}

pub fn arr(v: &[f32]) -> Object {
    Object::Array(v.iter().map(|x| real(*x)).collect())
}

pub fn color(hex: &str) -> [f32; 3] {
    let h = hex.trim().trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f32 / 255.0;
    [p(0), p(2), p(4)]
}

/// Cadena de texto PDF: ASCII directo o UTF-16 con marca.
pub fn cadena(t: &str) -> Object {
    if t.is_ascii() {
        Object::string_literal(t)
    } else {
        let mut b = vec![0xFE, 0xFF];
        b.extend(t.encode_utf16().flat_map(u16::to_be_bytes));
        Object::String(b, lopdf::StringFormat::Hexadecimal)
    }
}

pub fn de_cadena(o: &Object) -> String {
    match o {
        Object::String(b, _) => {
            if b.starts_with(&[0xFE, 0xFF]) {
                let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            } else if let Ok(s) = std::str::from_utf8(b) {
                s.to_string()
            } else {
                b.iter().map(|&c| c as char).collect()
            }
        }
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

/// Diccionario mutable dentro de otro, siguiendo referencias y creándolo si falta.
pub fn sub_dic<'a>(doc: &'a mut Document, padre: ObjectId, clave: &[u8]) -> Result<&'a mut Dictionary> {
    let d = doc.get_dictionary_mut(padre)?;
    if !d.has(clave) {
        d.set(clave, Dictionary::new());
    }
    match d.get(clave)?.as_reference() {
        Ok(id) => Ok(doc.get_dictionary_mut(id)?),
        Err(_) => Ok(doc.get_dictionary_mut(padre)?.get_mut(clave)?.as_dict_mut()?),
    }
}

/// Carpeta temporal que se borra sola.
pub struct Temporal(pub PathBuf);
impl Temporal {
    pub fn nueva() -> Result<Temporal> {
        let p = std::env::temp_dir().join(format!("pdflamingo-{}-{:016x}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir_all(&p)?;
        Ok(Temporal(p))
    }
}
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn interpreta_rangos() {
        assert_eq!(rangos("1-3, 5", 10).unwrap(), vec![1, 2, 3, 5]);
        assert_eq!(rangos("8-fin", 10).unwrap(), vec![8, 9, 10]);
        assert_eq!(rangos("3-1", 10).unwrap(), vec![3, 2, 1]);
        assert_eq!(rangos("pares", 5).unwrap(), vec![2, 4]);
        assert_eq!(rangos("", 2).unwrap(), vec![1, 2]);
        assert_eq!(grupos("1-2,3-9", 4).unwrap(), vec![vec![1, 2], vec![3, 4]]);
        assert!(rangos("0", 3).is_err());
        assert!(rangos("7", 3).is_err());
        assert!(rangos("a-b", 3).is_err());
    }
    #[test]
    fn geometria_ida_y_vuelta() {
        for giro in [0, 90, 180, 270] {
            let g = Geo { caja: [10.0, 20.0, 110.0, 320.0], giro };
            for (u, v) in [(0.0, 0.0), (5.0, 7.0), (40.0, 90.0)] {
                let (x, y) = g.a_usuario(u, v);
                let (a, b) = g.a_visual(x, y);
                assert!((a - u).abs() < 1e-3 && (b - v).abs() < 1e-3, "giro {giro}");
            }
        }
    }
}
