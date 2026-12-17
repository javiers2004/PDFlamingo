//! Reconocedor Tesseract, como programa aparte: el de la aplicación o el del sistema.
use super::Leida;
use crate::comun::Temporal;
use anyhow::{bail, Context, Result};
use image::DynamicImage;
use std::process::Command;

/// Nombre en pantalla de los idiomas más habituales. El resto se enseña con su código.
const NOMBRES: &[(&str, &str)] = &[
    ("spa", "Español"), ("cat", "Català"), ("eus", "Euskara"), ("glg", "Galego"), ("eng", "English"), ("fra", "Français"), ("por", "Português"), ("ita", "Italiano"), ("deu", "Deutsch"),
    ("nld", "Nederlands"), ("pol", "Polski"), ("ron", "Română"), ("ukr", "Українська"), ("rus", "Русский"), ("ell", "Ελληνικά"), ("lat", "Latín"),
];

pub struct Motor(String);

pub fn disponible() -> bool {
    !idiomas().unwrap_or_default().is_empty()
}

pub fn idiomas() -> Result<Vec<(String, String)>> {
    let s = Command::new("tesseract").arg("--list-langs").output().context("Tesseract no está instalado")?;
    let t = [s.stdout, s.stderr].concat();
    Ok(String::from_utf8_lossy(&t)
        .lines()
        .map(str::trim)
        // «osd» detecta la orientación: no es un idioma.
        .filter(|l| *l != "osd" && l.len() >= 3 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(|l| (l.to_string(), NOMBRES.iter().find(|n| n.0 == l).map_or(l, |n| n.1).to_string()))
        .collect())
}

impl Motor {
    pub fn nuevo(idioma: &str) -> Result<Motor> {
        let l = idiomas()?;
        let hay = |c: &str| l.iter().any(|x| x.0 == c);
        if !idioma.is_empty() && idioma != "auto" {
            if !hay(idioma) {
                bail!("El idioma de OCR «{idioma}» no está instalado");
            }
            return Ok(Motor(idioma.into()));
        }
        // Idioma del sistema y, como apoyo, inglés.
        let sis = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|x| x.len() >= 2)).unwrap_or_default();
        let propio = [("es", "spa"), ("ca", "cat"), ("eu", "eus"), ("gl", "glg"), ("en", "eng"), ("fr", "fra"), ("pt", "por"), ("it", "ita"), ("de", "deu")].iter().find(|x| sis.starts_with(x.0)).map_or("spa", |x| x.1);
        let v: Vec<&str> = [propio, "spa", "eng"].into_iter().enumerate().filter(|(i, c)| hay(c) && ![propio, "spa", "eng"][..*i].contains(c)).map(|x| x.1).collect();
        match v.is_empty() {
            false => Ok(Motor(v.join("+"))),
            true => Ok(Motor(l.first().context("Tesseract no tiene ningún idioma instalado")?.0.clone())),
        }
    }

    pub fn reconocer(&self, im: &DynamicImage) -> Result<(Vec<Leida>, f32)> {
        let t = Temporal::nueva()?;
        let f = t.0.join("pagina.png");
        im.to_luma8().save(&f)?;
        let s = Command::new("tesseract").arg(&f).args(["stdout", "-l", &self.0, "--dpi", "300", "--psm", "3", "tsv"]).env("OMP_THREAD_LIMIT", "2").output().context("No se puede iniciar Tesseract")?;
        if !s.status.success() {
            bail!("Tesseract no ha podido leer la página: {}", String::from_utf8_lossy(&s.stderr).lines().last().unwrap_or(""));
        }
        Ok(leer_tsv(&String::from_utf8_lossy(&s.stdout)))
    }
}

/// Columnas: nivel, página, bloque, párrafo, línea, palabra, x, y, ancho, alto, confianza, texto.
fn leer_tsv(t: &str) -> (Vec<Leida>, f32) {
    let mut v: Vec<Leida> = Vec::new();
    let mut giros = Vec::new();
    let mut clave = String::new();
    let mut ini = 0;
    let cerrar = |v: &mut [Leida], giros: &mut Vec<f32>| {
        let (Some(a), Some(b)) = (v.first(), v.last()) else { return };
        // El renglón torcido se nota en que sus extremos no están a la misma altura.
        if b.x - a.x > 8.0 * a.h {
            giros.push((((b.y + b.h / 2.0) - (a.y + a.h / 2.0)) / ((b.x + b.w / 2.0) - (a.x + a.w / 2.0))).atan().to_degrees());
        }
        let y0 = v.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let y1 = v.iter().map(|p| p.y + p.h).fold(0.0, f32::max);
        v.iter_mut().for_each(|p| p.linea = (y0, y1));
    };
    for l in t.lines().skip(1) {
        let c: Vec<&str> = l.splitn(12, '\t').collect();
        if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() || c[10].parse::<f32>().unwrap_or(-1.0) < 20.0 {
            continue;
        }
        let k = c[1..5].join("-");
        if k != clave {
            cerrar(&mut v[ini..], &mut giros);
            (ini, clave) = (v.len(), k);
        }
        let n = |i: usize| c[i].parse::<f32>().unwrap_or(0.0);
        v.push(Leida { t: c[11].trim().into(), x: n(6), y: n(7), w: n(8), h: n(9), linea: (0.0, 0.0) });
    }
    cerrar(&mut v[ini..], &mut giros);
    giros.sort_by(f32::total_cmp);
    // Por debajo de medio grado es ruido de las propias letras.
    let g = if giros.len() >= 3 { giros[giros.len() / 2] } else { 0.0 };
    (v, if g.abs() > 0.5 { g } else { 0.0 })
}
