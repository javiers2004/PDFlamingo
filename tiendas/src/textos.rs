//! Fichas de las tiendas y textos legales.
use crate::{escribir, raiz, salida, Datos};
use anyhow::Result;
use std::fs;

pub fn descripcion(d: &Datos, tienda: &str) -> String {
    [d.ficha(tienda, "antes"), d.ficha("", "comun"), d.ficha(tienda, "despues")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// (archivo, texto, límite de caracteres)
fn campos(d: &Datos, t: &str) -> Vec<(&'static str, String, usize)> {
    let f = |k: &str| d.ficha(t, k);
    match t {
        "microsoft" => {
            let lista = |k: &str| d.fichas.get(t).and_then(|x| x.get(k)).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).collect::<Vec<_>>().join("\n");
            vec![("descripcion", descripcion(d, t), 10_000), ("descripcion-corta", f("corta"), 270), ("caracteristicas", lista("funciones"), 20 * 201), ("terminos-de-busqueda", lista("terminos"), 7 * 41), ("justificacion-runFullTrust", f("fulltrust"), 2000), ("notas-para-la-certificacion", f("pruebas"), 2000)]
        }
        "google" => vec![("titulo", f("titulo"), 30), ("descripcion-corta", f("corta"), 80), ("descripcion", descripcion(d, t), 4000)],
        "apple" => vec![("nombre", f("titulo"), 30), ("subtitulo", f("subtitulo"), 30), ("texto-promocional", f("promocion"), 170), ("descripcion", descripcion(d, t), 4000), ("palabras-clave", f("claves"), 100), ("notas-para-la-revision", f("revision"), 4000)],
        "snap" => vec![("resumen", d.ficha("", "resumen"), 79), ("descripcion", descripcion(d, t), 4096)],
        _ => vec![],
    }
}

pub fn fuera_de_limite(d: &Datos, t: &str) -> Vec<String> {
    let mut m: Vec<String> = campos(d, t)
        .iter()
        .filter_map(|(n, x, max)| {
            // Apple mide las palabras clave en bytes.
            let l = if *n == "palabras-clave" { x.len() } else { x.chars().count() };
            (l > *max || l == 0).then(|| format!("{n} tiene {l} de {max}"))
        })
        .collect();
    if t == "microsoft" {
        for (k, n, max) in [("funciones", 20, 200), ("terminos", 7, 40)] {
            let l = d.fichas[t][k].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>()).unwrap_or_default();
            if l.len() > n || l.iter().any(|x| x.chars().count() > max) {
                m.push(format!("{k}: como mucho {n}, de {max} caracteres cada uno"));
            }
        }
    }
    m
}

fn html(t: &str, idioma: &str) -> String {
    let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (mut c, mut lista, mut titulo) = (String::new(), false, String::new());
    for l in t.lines() {
        let punto = l.strip_prefix("- ");
        if lista != punto.is_some() {
            c += if lista { "</ul>\n" } else { "<ul>\n" };
            lista = !lista;
        }
        c += &match (punto, l.strip_prefix("## "), l.strip_prefix("# ")) {
            (Some(p), ..) => format!("<li>{}</li>\n", e(p)),
            (_, Some(h), _) => format!("<h2>{}</h2>\n", e(h)),
            (_, _, Some(h)) => {
                titulo = e(h);
                format!("<h1>{titulo}</h1>\n")
            }
            _ if l.is_empty() => String::new(),
            _ => format!("<p>{}</p>\n", e(l)),
        };
    }
    if lista {
        c += "</ul>\n";
    }
    format!("<!doctype html>\n<html lang=\"{idioma}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{titulo}</title>\n<style>:root {{ color-scheme: light dark; }} body {{ font: 17px/1.6 system-ui, sans-serif; max-width: 42rem; margin: 0 auto; padding: 2rem 1.25rem; }} h1 {{ line-height: 1.25; }} h2 {{ margin-top: 2rem; }} li {{ margin: .5rem 0; }}</style>\n</head>\n<body>\n{c}</body>\n</html>\n")
}

pub fn todo(d: &Datos) -> Result<()> {
    for t in ["microsoft", "google", "apple", "snap"] {
        for (n, x, _) in campos(d, t) {
            escribir(&salida(&format!("fichas/{t}/{n}.txt")), x + "\n")?;
        }
        for m in fuera_de_limite(d, t) {
            println!("AVISO  {t}: {m}");
        }
    }
    let p = d.poner(&fs::read_to_string(raiz().join("tiendas/privacidad.txt"))?);
    escribir(&salida("web/privacidad.html"), html(&p, "es"))?;
    let llano: Vec<String> = p.lines().map(|l| l.trim_start_matches("# ").trim_start_matches("## ").to_string()).collect();
    escribir(&raiz().join("app/ui/legal/privacidad.txt"), llano.join("\n") + "\n")
}
