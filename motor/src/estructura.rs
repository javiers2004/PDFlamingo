//! Reconstruye la estructura de un PDF (títulos, párrafos, listas y tablas) a partir de las posiciones del texto.
use crate::comun::Geo;
use crate::vista::{self, Linea, Palabra};
use pdfium_render::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Tramo {
    pub t: String,
    pub negrita: bool,
    pub cursiva: bool,
    pub enlace: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Bloque {
    Titulo(u8, Vec<Tramo>),
    Parrafo(Vec<Tramo>),
    Lista { marca: Option<String>, tramos: Vec<Tramo> },
    Tabla(Vec<Vec<String>>),
}

type Fila = Vec<Linea>;

pub struct Pagina {
    pub lineas: Vec<Linea>,
    enlaces: Vec<([f32; 4], String)>,
}

pub fn leer(doc: &PdfDocument) -> Vec<Pagina> {
    doc.pages()
        .iter()
        .map(|p| {
            let g: Geo = vista::geo(&p);
            let mut enlaces = Vec::new();
            for l in p.links().iter() {
                let uri = l.action().and_then(|a| a.as_uri_action().and_then(|u| u.uri().ok()));
                if let (Some(u), Ok(r)) = (uri, l.rect()) {
                    let (a, b) = g.a_visual(r.left().value, r.bottom().value);
                    let (c, d) = g.a_visual(r.right().value, r.top().value);
                    enlaces.push(([a.min(c), g.alto() - b.max(d), a.max(c), g.alto() - b.min(d)], u));
                }
            }
            Pagina { lineas: vista::lineas(vista::palabras(&p), 1.3), enlaces }
        })
        .collect()
}

pub fn bloques(pags: &[Pagina]) -> Vec<Vec<Bloque>> {
    // Tamaño del texto normal: el que más letras tiene.
    let mut pesos: std::collections::BTreeMap<i32, usize> = Default::default();
    for l in pags.iter().flat_map(|p| &p.lineas) {
        *pesos.entry((l.tam * 2.0).round() as i32).or_default() += l.texto().chars().count();
    }
    let cuerpo = pesos.iter().max_by_key(|x| x.1).map_or(11.0, |x| *x.0 as f32 / 2.0);
    let mut grandes: Vec<i32> = Vec::new();
    for t in pesos.keys().rev().copied().filter(|t| *t as f32 / 2.0 > cuerpo * 1.12) {
        if grandes.last().is_none_or(|u| (*u - t) as f32 > *u as f32 * 0.06) {
            grandes.push(t);
        }
    }
    let nivel = |l: &Linea| -> Option<u8> {
        let t = (l.tam * 2.0).round() as i32;
        if l.tam > cuerpo * 1.12 && l.texto().chars().count() < 200 {
            let i = grandes.iter().position(|g| (*g - t).abs() as f32 <= *g as f32 * 0.06).unwrap_or(grandes.len());
            return Some((i as u8 + 1).min(5));
        }
        let x = l.texto();
        (l.negrita() && x.chars().count() < 90 && x.chars().any(char::is_alphabetic) && !x.ends_with(['.', ',', ';', ':']) && l.tam >= cuerpo * 0.98).then_some((grandes.len() as u8 + 1).clamp(2, 6))
    };
    pags.iter().map(|p| pagina(p, &nivel)).collect()
}

fn filas(ls: &[Linea]) -> Vec<Fila> {
    let mut r: Vec<Fila> = Vec::new();
    for l in ls {
        match r.last_mut() {
            Some(f) if (f[0].base - l.base).abs() < f[0].tam.max(l.tam) * 0.35 => f.push(l.clone()),
            _ => r.push(vec![l.clone()]),
        }
    }
    r
}

/// Columnas: intervalos horizontales que no se solapan.
fn columnas(fs: &[Fila]) -> Vec<(f32, f32)> {
    let mut v: Vec<(f32, f32)> = fs.iter().flatten().map(|l| (l.x, l.x + l.w)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut r: Vec<(f32, f32)> = Vec::new();
    for (a, b) in v {
        match r.last_mut() {
            Some(u) if a <= u.1 + 1.0 => u.1 = u.1.max(b),
            _ => r.push((a, b)),
        }
    }
    r
}

fn es_vineta(t: &str) -> bool {
    matches!(t, "•" | "◦" | "▪" | "‣" | "●" | "○" | "■" | "□" | "–" | "—" | "-" | "*" | "·" | "\u{F0B7}" | "\u{F0A7}" | "\u{F076}" | "➢" | "✓" | "o")
}

fn es_lista(f: &Fila) -> bool {
    let p = &f[0].palabras[0].t;
    let varias = f[0].palabras.len() > 1 || f.len() > 1;
    varias && (es_vineta(p) || es_numero(p))
}

fn es_numero(t: &str) -> bool {
    let n = t.trim_end_matches(['.', ')']);
    n.len() < t.len() && !n.is_empty() && n.len() <= 3 && (n.chars().all(|c| c.is_ascii_digit()) || n.len() == 1 && n.chars().all(|c| c.is_ascii_lowercase()))
}

fn pagina(p: &Pagina, nivel: &dyn Fn(&Linea) -> Option<u8>) -> Vec<Bloque> {
    let fs = filas(&p.lineas);
    let mut r = Vec::new();
    let mut sueltas: Vec<Fila> = Vec::new();
    let mut i = 0;
    while i < fs.len() {
        if fs[i].len() < 2 || es_lista(&fs[i]) {
            sueltas.push(fs[i].clone());
            i += 1;
            continue;
        }
        // Tramo de filas seguidas con varias celdas; se admiten filas de una celda como continuación.
        let mut j = i + 1;
        while j < fs.len() {
            let salto = fs[j][0].base - fs[j - 1][0].base;
            if salto > fs[j][0].tam.max(fs[j - 1][0].tam) * 3.4 {
                break;
            }
            let continua = fs[j].len() == 1 && salto < fs[j][0].tam * 1.6 && fs[j][0].x > fs[i][0].x + 5.0 && fs.get(j + 1).is_some_and(|f| f.len() > 1);
            if fs[j].len() < 2 && !continua {
                break;
            }
            j += 1;
        }
        let t = &fs[i..j];
        let cols = columnas(t);
        let celdas = t.iter().flatten().count() as f32;
        let largo = t.iter().flatten().map(|l| l.palabras.len()).sum::<usize>() as f32 / celdas;
        if t.len() >= 2 && cols.len() >= 2 && !(largo > 5.0 && cols.len() <= 3) {
            vaciar(p, &mut sueltas, nivel, &mut r);
            r.push(Bloque::Tabla(tabla(t, &cols)));
        } else if t.len() >= 3 && cols.len() >= 2 {
            // Texto en columnas: primero la izquierda entera y después la derecha.
            vaciar(p, &mut sueltas, nivel, &mut r);
            for (a, b) in &cols {
                let mut s: Vec<Fila> = t.iter().flatten().filter(|l| l.x >= a - 1.0 && l.x <= b + 1.0).map(|l| vec![l.clone()]).collect();
                vaciar(p, &mut s, nivel, &mut r);
            }
        } else {
            sueltas.extend(t.iter().cloned());
        }
        i = j;
    }
    vaciar(p, &mut sueltas, nivel, &mut r);
    r
}

fn tabla(t: &[Fila], cols: &[(f32, f32)]) -> Vec<Vec<String>> {
    let mut r: Vec<Vec<String>> = Vec::new();
    for f in t {
        let mut fila = vec![String::new(); cols.len()];
        for l in f {
            let k = cols.iter().position(|c| l.x >= c.0 - 1.0 && l.x <= c.1 + 1.0).unwrap_or(0);
            if !fila[k].is_empty() {
                fila[k].push(' ');
            }
            fila[k].push_str(&l.texto());
        }
        match r.last_mut() {
            Some(u) if f.len() == 1 && fila[0].is_empty() => {
                for (a, b) in u.iter_mut().zip(fila) {
                    if !b.is_empty() {
                        a.push(' ');
                        a.push_str(&b);
                    }
                }
            }
            _ => r.push(fila),
        }
    }
    r
}

fn vaciar(p: &Pagina, fs: &mut Vec<Fila>, nivel: &dyn Fn(&Linea) -> Option<u8>, r: &mut Vec<Bloque>) {
    let derecha = fs.iter().flatten().map(|l| l.x + l.w).fold(0.0, f32::max);
    let mut ant: Option<Fila> = None;
    for f in fs.drain(..) {
        let todas: Vec<&Palabra> = f.iter().flat_map(|l| &l.palabras).collect();
        let salto = ant.as_ref().map_or(f32::MAX, |a| f[0].base - a[0].base);
        let mismo = ant.as_ref().is_some_and(|a| (a[0].tam - f[0].tam).abs() < 0.6);
        // Una línea que acaba pronto y en punto cierra el párrafo.
        let cerrada = ant.as_ref().is_some_and(|a| {
            let u = a.last().unwrap();
            u.x + u.w < derecha - (derecha - a[0].x) * 0.12 && u.texto().ends_with(['.', ':', '!', '?'])
        });
        let seguido = mismo && salto > 0.0 && salto < f[0].tam * 1.75;
        if es_lista(&f) {
            let m = &todas[0].t;
            r.push(Bloque::Lista { marca: es_numero(m).then(|| m.clone()), tramos: tramos(p, &todas[1..]) });
        } else if let (1, Some(n)) = (f.len(), nivel(&f[0])) {
            let t = tramos(p, &todas).into_iter().map(|x| Tramo { negrita: false, cursiva: false, ..x }).collect();
            match r.last_mut() {
                Some(Bloque::Titulo(m, v)) if *m == n && seguido => pegar(v, t),
                _ => r.push(Bloque::Titulo(n, t)),
            }
        } else {
            let t = tramos(p, &todas);
            match r.last_mut() {
                Some(Bloque::Parrafo(v)) if seguido && !cerrada => pegar(v, t),
                Some(Bloque::Lista { tramos: v, .. }) if seguido && ant.as_ref().is_some_and(|a| f[0].x > a[0].x + 2.0 || !es_lista(a)) => pegar(v, t),
                _ => r.push(Bloque::Parrafo(t)),
            }
        }
        ant = Some(f);
    }
}

/// Une dos renglones; recompone las palabras partidas con guion.
fn pegar(v: &mut Vec<Tramo>, mut n: Vec<Tramo>) {
    if let (Some(u), Some(p)) = (v.last_mut(), n.first()) {
        let parte = u.t.ends_with('-') && u.t.chars().rev().nth(1).is_some_and(char::is_lowercase) && p.t.chars().next().is_some_and(char::is_lowercase);
        if parte {
            u.t.pop();
        } else {
            u.t.push(' ');
        }
        if u.negrita == p.negrita && u.cursiva == p.cursiva && u.enlace == p.enlace {
            u.t.push_str(&n.remove(0).t);
        }
    }
    v.extend(n);
}

fn tramos(p: &Pagina, ps: &[&Palabra]) -> Vec<Tramo> {
    let mut r: Vec<Tramo> = Vec::new();
    for w in ps {
        let (cx, cy) = (w.x + w.w / 2.0, w.y + w.h / 2.0);
        let enlace = p.enlaces.iter().find(|e| cx >= e.0[0] && cx <= e.0[2] && cy >= e.0[1] && cy <= e.0[3]).map(|e| e.1.clone());
        let t = w.t.replace('\u{AD}', "");
        match r.last_mut() {
            Some(u) if u.negrita == w.negrita && u.cursiva == w.cursiva && u.enlace == enlace => {
                u.t.push(' ');
                u.t.push_str(&t);
            }
            Some(u) => {
                u.t.push(' ');
                r.push(Tramo { t, negrita: w.negrita, cursiva: w.cursiva, enlace });
            }
            None => r.push(Tramo { t, negrita: w.negrita, cursiva: w.cursiva, enlace }),
        }
    }
    r
}

pub fn plano(t: &[Tramo]) -> String {
    t.iter().map(|x| x.t.as_str()).collect::<String>().trim().to_string()
}
