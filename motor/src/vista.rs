//! PDFium: renderizado y lectura de texto con posiciones.
use crate::comun::Geo;
use anyhow::{anyhow, Context, Result};
use image::DynamicImage;
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

static MOTOR: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();
static CERROJO: Mutex<()> = Mutex::new(());

/// PDFium no admite varios hilos: quien lo use debe conservar este cerrojo.
pub fn cerrojo() -> MutexGuard<'static, ()> {
    CERROJO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Nombre de PDFium en cada sistema.
const PDFIUM: &str = if cfg!(windows) {
    "pdfium.dll"
} else if cfg!(target_os = "ios") {
    "pdfium.framework/pdfium"
} else if cfg!(target_os = "macos") {
    "libpdfium.dylib"
} else {
    "libpdfium.so"
};

/// Busca PDFium junto al ejecutable, donde lo deja cada paquete o en la carpeta del proyecto.
fn biblioteca() -> Option<PathBuf> {
    // Android la carga por su nombre desde el propio paquete.
    if cfg!(target_os = "android") {
        return Some(PDFIUM.into());
    }
    let mut c = Vec::new();
    if let Some(d) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        c.extend(["", "recursos", "Frameworks", "../Frameworks", "../lib/pdflamingo"].map(|s| d.join(s).join(PDFIUM)));
    }
    // Solo al desarrollar: la ruta queda escrita dentro del ejecutable.
    #[cfg(debug_assertions)]
    c.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../recursos").join(PDFIUM));
    c.into_iter().find(|p| p.exists())
}

pub fn pdfium() -> Result<&'static Pdfium> {
    MOTOR
        .get_or_init(|| {
            let p = biblioteca().ok_or_else(|| format!("Falta {PDFIUM} junto al programa"))?;
            let b = Pdfium::bind_to_library(&p).map_err(|e| format!("No se puede cargar PDFium: {e}"))?;
            Ok(Pdfium::new(b))
        })
        .as_ref()
        .map_err(|e| anyhow!("{e}"))
}

pub fn abrir(ruta: &Path, clave: Option<&str>) -> Result<PdfDocument<'static>> {
    let datos = std::fs::read(ruta).with_context(|| format!("No se puede leer {}", ruta.display()))?;
    abrir_bytes(datos, clave)
}

pub fn abrir_bytes(datos: Vec<u8>, clave: Option<&str>) -> Result<PdfDocument<'static>> {
    pdfium()?.load_pdf_from_byte_vec(datos, clave).map_err(|e| {
        let t = format!("{e:?}");
        if t.contains("Password") {
            anyhow!("El PDF está protegido: escribe su contraseña correcta")
        } else {
            anyhow!("PDFium no puede abrir el PDF ({t})")
        }
    })
}

struct Abierto {
    ruta: PathBuf,
    fecha: Option<std::time::SystemTime>,
    clave: Option<String>,
    doc: PdfDocument<'static>,
}
static ABIERTOS: Mutex<Vec<Abierto>> = Mutex::new(Vec::new());

/// Usa un documento manteniendo abiertos los tres últimos: el visor pide muchas páginas seguidas.
pub fn con_documento<T>(ruta: &Path, clave: Option<&str>, f: impl FnOnce(&PdfDocument) -> Result<T>) -> Result<T> {
    let _g = cerrojo();
    let mut l = ABIERTOS.lock().unwrap_or_else(|e| e.into_inner());
    let fecha = std::fs::metadata(ruta).and_then(|m| m.modified()).ok();
    let i = match l.iter().position(|a| a.ruta == ruta && a.fecha == fecha && a.clave.as_deref() == clave) {
        Some(i) => i,
        None => {
            let doc = abrir(ruta, clave)?;
            l.retain(|a| a.ruta != ruta);
            if l.len() >= 3 {
                l.remove(0);
            }
            l.push(Abierto { ruta: ruta.to_path_buf(), fecha, clave: clave.map(str::to_string), doc });
            l.len() - 1
        }
    };
    f(&l[i].doc)
}

pub fn geo(p: &PdfPage) -> Geo {
    let r = |b: std::result::Result<PdfPageBoundaryBox, PdfiumError>| {
        b.ok().map(|b| [b.bounds.left().value, b.bounds.bottom().value, b.bounds.right().value, b.bounds.top().value])
    };
    let giro = match p.rotation() {
        Ok(PdfPageRenderRotation::Degrees90) => 90,
        Ok(PdfPageRenderRotation::Degrees180) => 180,
        Ok(PdfPageRenderRotation::Degrees270) => 270,
        _ => 0,
    };
    let (w, h) = (p.width().value, p.height().value);
    let def = if giro % 180 == 0 { [0.0, 0.0, w, h] } else { [0.0, 0.0, h, w] };
    let m = r(p.boundaries().media()).unwrap_or(def);
    let c = r(p.boundaries().crop()).unwrap_or(m);
    let mut caja = [c[0].max(m[0]), c[1].max(m[1]), c[2].min(m[2]), c[3].min(m[3])];
    if caja[2] - caja[0] < 1.0 || caja[3] - caja[1] < 1.0 {
        caja = m;
    }
    Geo { caja, giro }
}

pub fn pintar(p: &PdfPage, ppp: f32) -> Result<DynamicImage> {
    // Límite para páginas enormes (planos): 12.000 px de lado.
    let mayor = p.width().value.max(p.height().value);
    let ppp = ppp.min(12000.0 * 72.0 / mayor);
    let ancho = (p.width().value * ppp / 72.0).round().max(1.0) as i32;
    let cfg = PdfRenderConfig::new().set_target_width(ancho).render_form_data(true).render_annotations(true);
    let b = p.render_with_config(&cfg).map_err(|e| anyhow!("No se puede dibujar la página: {e}"))?;
    b.as_image().map_err(|e| anyhow!("{e}"))
}

/// Palabra con su caja en espacio visual y origen arriba a la izquierda.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Palabra {
    pub t: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tam: f32,
    pub base: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub fuente: String,
    pub color: [u8; 3],
}

pub fn palabras(p: &PdfPage) -> Vec<Palabra> {
    let g = geo(p);
    let alto = g.alto();
    let Ok(texto) = p.text() else { return vec![] };
    let mut v: Vec<Palabra> = Vec::new();
    let mut act: Option<Palabra> = None;
    for c in texto.chars().iter() {
        let Some(ch) = c.unicode_char() else { continue };
        // Viñetas de las fuentes Symbol y Wingdings, que usan códigos privados.
        let ch = match ch {
            '\u{F0B7}' | '\u{F06C}' => '•',
            '\u{F0A7}' | '\u{F06E}' => '▪',
            '\u{F0D8}' => '➢',
            '\u{F0FC}' => '✓',
            '\u{F0A8}' | '\u{F06F}' => '□',
            otro => otro,
        };
        if ch.is_whitespace() || matches!(ch, '\u{0}' | '\u{FFFE}' | '\u{FFFF}') {
            v.extend(act.take());
            continue;
        }
        if ch.is_control() {
            continue;
        }
        let (Ok(l), Ok(o)) = (c.loose_bounds().or_else(|_| c.tight_bounds()), c.origin()) else { continue };
        let (a, b) = g.a_visual(l.left().value, l.bottom().value);
        let (d, e) = g.a_visual(l.right().value, l.top().value);
        let (x0, x1) = (a.min(d), a.max(d));
        let (y0, y1) = (alto - b.max(e), alto - b.min(e));
        let base = alto - g.a_visual(o.0.value, o.1.value).1;
        let tam = c.scaled_font_size().value.abs();
        let tam = if tam > 0.5 { tam } else { y1 - y0 };
        let sigue = act.as_ref().is_some_and(|p| {
            let hueco = x0 - (p.x + p.w);
            (p.base - base).abs() < tam * 0.35 && hueco < tam * 0.28 && hueco > -tam * 1.2 && (p.tam - tam).abs() < tam * 0.4
        });
        if !sigue {
            v.extend(act.take());
            let fuente = c.font_name();
            let n = fuente.to_lowercase();
            let negrita = ["bold", "black", "heavy"].iter().any(|k| n.contains(k)) || c.font_is_bold_reenforced();
            let cursiva = n.contains("italic") || n.contains("oblique") || c.font_is_italic();
            let color = c.fill_color().map(|k| [k.red(), k.green(), k.blue()]).unwrap_or([0, 0, 0]);
            act = Some(Palabra { t: String::new(), x: x0, y: y0, w: 0.0, h: y1 - y0, tam, base, negrita, cursiva, fuente, color });
        }
        let p = act.as_mut().unwrap();
        p.t.push(ch);
        let der = (p.x + p.w).max(x1);
        let abajo = (p.y + p.h).max(y1);
        p.x = p.x.min(x0);
        p.y = p.y.min(y0);
        p.w = der - p.x;
        p.h = abajo - p.y;
    }
    v.extend(act.take());
    v
}

/// Línea visual: palabras de la misma altura sin huecos grandes entre ellas.
#[derive(Clone, Debug)]
pub struct Linea {
    pub palabras: Vec<Palabra>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub tam: f32,
    pub base: f32,
}

impl Linea {
    fn de(p: Vec<Palabra>) -> Linea {
        let x = p.iter().map(|a| a.x).fold(f32::MAX, f32::min);
        let y = p.iter().map(|a| a.y).fold(f32::MAX, f32::min);
        let x1 = p.iter().map(|a| a.x + a.w).fold(0.0, f32::max);
        let y1 = p.iter().map(|a| a.y + a.h).fold(0.0, f32::max);
        let tam = p.iter().map(|a| a.tam).fold(0.0, f32::max);
        let base = p[0].base;
        Linea { palabras: p, x, y, w: x1 - x, h: y1 - y, tam, base }
    }
    pub fn texto(&self) -> String {
        self.palabras.iter().map(|p| p.t.as_str()).collect::<Vec<_>>().join(" ")
    }
    pub fn negrita(&self) -> bool {
        self.palabras.iter().all(|p| p.negrita)
    }
}

/// Agrupa en líneas. `hueco` es la separación máxima entre palabras, en tamaños de letra.
pub fn lineas(mut p: Vec<Palabra>, hueco: f32) -> Vec<Linea> {
    p.sort_by(|a, b| a.base.total_cmp(&b.base).then(a.x.total_cmp(&b.x)));
    let mut filas: Vec<Vec<Palabra>> = Vec::new();
    for w in p {
        match filas.last_mut() {
            Some(f) if (f[0].base - w.base).abs() < f[0].tam.max(w.tam) * 0.35 => f.push(w),
            _ => filas.push(vec![w]),
        }
    }
    let mut r = Vec::new();
    for mut f in filas {
        f.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut act: Vec<Palabra> = Vec::new();
        for w in f {
            if act.last().is_some_and(|u: &Palabra| w.x - (u.x + u.w) > hueco * u.tam.max(w.tam)) {
                r.push(Linea::de(std::mem::take(&mut act)));
            }
            act.push(w);
        }
        if !act.is_empty() {
            r.push(Linea::de(act));
        }
    }
    r
}

/// Une renglones seguidos del mismo bloque: misma sangría, tamaño y separación normal.
pub fn cajas(ls: Vec<Linea>) -> Vec<Vec<Linea>> {
    let mut r: Vec<Vec<Linea>> = Vec::new();
    for l in ls {
        let sitio = r.iter_mut().rev().take(12).find(|k| {
            let u = k.last().unwrap();
            let s = l.base - u.base;
            (u.x - l.x).abs() < l.tam && (u.tam - l.tam).abs() < 0.6 && s > 0.0 && s < l.tam * 1.7 && u.negrita() == l.negrita()
        });
        match sitio {
            Some(k) => k.push(l),
            None => r.push(vec![l]),
        }
    }
    r
}
