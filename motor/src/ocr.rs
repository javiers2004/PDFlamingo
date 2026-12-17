//! OCR con el reconocedor de cada sistema.
use crate::comun::*;
use crate::dibujo::{imagen, Capa, Pintor};
use crate::vista;
use anyhow::{bail, Result};
use image::{DynamicImage, Rgba, RgbaImage};
use lopdf::{dictionary, Dictionary, Document};
use std::path::{Path, PathBuf};

// Cada sistema trae su reconocedor; todos devuelven las palabras con su posición.
#[cfg(windows)]
#[path = "ocr_win.rs"]
mod sistema;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "ocr_apple.rs"]
mod sistema;
#[cfg(target_os = "linux")]
#[path = "ocr_tesseract.rs"]
mod sistema;
#[cfg(target_os = "android")]
#[path = "ocr_nada.rs"]
mod sistema;
pub use sistema::{disponible, idiomas};

/// Palabra reconocida, en píxeles de la imagen que se pasó.
#[derive(Clone, Debug)]
pub struct Leida {
    pub t: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Caja vertical del renglón: da una altura de letra uniforme.
    pub linea: (f32, f32),
}

/// Gira la imagen un ángulo pequeño sin cambiar su tamaño, con fondo blanco.
fn girar(im: &RgbaImage, grados: f32) -> RgbaImage {
    let (s, c) = grados.to_radians().sin_cos();
    let (w, h) = (im.width() as f32, im.height() as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    RgbaImage::from_fn(im.width(), im.height(), |x, y| {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let (sx, sy) = (c * dx - s * dy + cx, s * dx + c * dy + cy);
        if sx < 0.0 || sy < 0.0 || sx >= w - 1.0 || sy >= h - 1.0 {
            return Rgba([255, 255, 255, 255]);
        }
        let (ix, iy, fx, fy) = (sx as u32, sy as u32, sx.fract(), sy.fract());
        let p = |a, b| im.get_pixel(a, b).0.map(|v| v as f32);
        let (a, b, d, e) = (p(ix, iy), p(ix + 1, iy), p(ix, iy + 1), p(ix + 1, iy + 1));
        Rgba(std::array::from_fn(|i| ((a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (d[i] * (1.0 - fx) + e[i] * fx) * fy) as u8))
    })
}

fn letras(v: &[Leida]) -> usize {
    v.iter().map(|p| p.t.chars().filter(|c| c.is_alphabetic()).count()).sum()
}

/// Letras que forman palabras creíbles. Un texto girado da letras sueltas, signos y mayúsculas mezcladas.
fn creibles(v: &[Leida]) -> usize {
    v.iter()
        .map(|p| p.t.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|t| {
            let n = t.chars().count();
            let resto: String = t.chars().skip(1).collect();
            let vocales = t.to_lowercase().chars().filter(|c| "aeiouáéíóúàèìòùâêîôûäëïöüãõåæøy".contains(*c)).count();
            n >= 4 && t.chars().all(char::is_alphabetic) && (resto.chars().all(char::is_lowercase) || t.chars().all(char::is_uppercase)) && vocales * 5 >= n && vocales * 4 <= n * 3
        })
        .map(|t| t.chars().count())
        .sum()
}

pub struct Lectura {
    pub palabras: Vec<Leida>,
    /// Giro de 90 en 90 grados (horario) que pone la página derecha.
    pub cuartos: u32,
    pub torcido: f32,
    pub derecha: Option<RgbaImage>,
}

pub fn leer(im: &DynamicImage, idioma: &str, auto_giro: bool) -> Result<Lectura> {
    let m = sistema::Motor::nuevo(idioma)?;
    let mut base = im.clone();
    let mut cuartos = 0;
    let (mut v, mut ang) = m.reconocer(&base)?;
    // Los idiomas sin alfabeto latino no pasan el filtro: ahí se comparan todas las letras.
    if auto_giro && creibles(&v) * 2 < letras(&v).max(60) {
        let nota = |v: &[Leida]| creibles(v) * 4 + letras(v);
        for q in 1..4 {
            let g = match q {
                1 => im.rotate90(),
                2 => im.rotate180(),
                _ => im.rotate270(),
            };
            let (v2, a2) = m.reconocer(&g)?;
            if nota(&v2) > nota(&v) * 13 / 10 + 8 {
                (v, ang, cuartos, base) = (v2, a2, q, g);
            }
        }
    }
    let mut derecha = None;
    if ang.abs() > 0.15 && ang.abs() < 30.0 {
        // Las cajas vienen respecto a la imagen enderezada: se endereza y se repite.
        let g = girar(&base.to_rgba8(), ang);
        let (v2, _) = m.reconocer(&DynamicImage::ImageRgba8(g.clone()))?;
        if letras(&v2) * 10 >= letras(&v) * 9 {
            v = v2;
            derecha = Some(g);
        } else {
            ang = 0.0;
        }
    } else {
        ang = 0.0;
    }
    Ok(Lectura { palabras: v, cuartos, torcido: ang, derecha })
}

pub struct OpcionesOcr {
    pub idioma: String,
    pub forzar: bool,
    pub enderezar: bool,
    pub auto_giro: bool,
}

impl OpcionesOcr {
    pub fn de(op: Op) -> Self {
        OpcionesOcr { idioma: op.texto("idioma", "auto"), forzar: op.bool("forzar", false), enderezar: op.bool("enderezar", true), auto_giro: op.bool("auto_giro", true) }
    }
}

/// Añade la capa de texto. Devuelve el PDF y cuántas páginas se han leído.
pub fn aplicar(c: &Ctx, ruta: &Path, o: &OpcionesOcr) -> Result<(Vec<u8>, usize)> {
    let mut d = c.cargar(ruta)?;
    let bytes = a_bytes(&mut d)?;
    let mut d = Document::load_mem(&bytes)?;
    let idx = d.get_pages();
    let mut pin = Pintor::default();
    let mut hechas = 0;
    const PPP: f32 = 300.0;
    for (n, id) in &idx {
        c.progreso(*n as usize - 1, idx.len(), &format!("Leyendo la página {n} de {}", idx.len()));
        let im = {
            let _g = vista::cerrojo();
            let doc = vista::abrir_bytes(bytes.clone(), None)?;
            let p = doc.pages().get((*n as i32 - 1) as _).map_err(|e| anyhow::anyhow!("{e}"))?;
            if !o.forzar && vista::palabras(&p).len() > 5 {
                continue;
            }
            vista::pintar(&p, PPP)?
        };
        let l = leer(&im, &o.idioma, o.auto_giro)?;
        hechas += 1;
        if l.cuartos > 0 {
            let g = Geo::de(&d, *id).giro + 90 * l.cuartos as i64;
            d.get_dictionary_mut(*id)?.set("Rotate", g.rem_euclid(360));
        }
        let mut geo = Geo::de(&d, *id);
        let (w, h) = (geo.ancho(), geo.alto());
        let (iw, ih) = if l.cuartos % 2 == 1 { (im.height(), im.width()) } else { (im.width(), im.height()) };
        let (kx, ky) = (w / iw as f32, h / ih as f32);
        let sustituye = o.enderezar && l.derecha.is_some();
        let mut capa;
        if sustituye {
            // La página torcida se cambia por su versión recta.
            let padre = d.get_dictionary(*id)?.get(b"Parent")?.clone();
            let img = imagen(&mut d, &DynamicImage::ImageRgba8(l.derecha.clone().unwrap()).to_rgb8().into(), Some(80))?;
            d.set_object(*id, dictionary! {"Type" => "Page", "Parent" => padre, "MediaBox" => arr(&[0.0, 0.0, w, h]), "CropBox" => arr(&[0.0, 0.0, w, h]), "Rotate" => 0, "Resources" => Dictionary::new()});
            geo = Geo { caja: [0.0, 0.0, w, h], giro: 0 };
            capa = Capa::nueva(geo);
            capa.imagen(img, 0.0, 0.0, w, h);
        } else {
            capa = Capa::nueva(geo);
        }
        let (s, co) = l.torcido.to_radians().sin_cos();
        for p in &l.palabras {
            let alto = (p.linea.1 - p.linea.0) * ky;
            let tam = (alto * 0.95).max(2.0);
            let (mut x, mut y) = (p.x, p.linea.1 - (p.linea.1 - p.linea.0) * 0.22);
            let mut g = 0.0;
            if !sustituye && l.torcido != 0.0 {
                let (dx, dy) = (x - iw as f32 / 2.0, y - ih as f32 / 2.0);
                (x, y) = (co * dx - s * dy + iw as f32 / 2.0, s * dx + co * dy + ih as f32 / 2.0);
                g = -l.torcido;
            }
            capa.invisible(&mut d, &mut pin, x * kx, h - y * ky, tam, p.w * kx, g, &p.t)?;
        }
        capa.aplicar(&mut d, &mut pin, *id, false)?;
    }
    pin.cerrar(&mut d)?;
    Ok((a_bytes(&mut d)?, hechas))
}

pub fn ocr(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let o = OpcionesOcr::de(c.op);
    let mut r = Vec::new();
    for ruta in e {
        let (b, n) = aplicar(c, ruta, &o)?;
        if n == 0 {
            c.avisar(format!("{} ya tenía texto seleccionable: no se ha leído ninguna página. Marca «Volver a leer» para forzarlo", nombre(ruta)));
        } else {
            c.avisar(format!("{}: {n} páginas leídas", nombre(ruta)));
        }
        let s = c.destino(ruta, "_ocr", "pdf")?;
        std::fs::write(&s, b)?;
        r.push(s);
    }
    if r.is_empty() {
        bail!("No hay archivos que leer");
    }
    Ok(r)
}
