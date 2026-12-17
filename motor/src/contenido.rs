//! Dividir un documento según lo que dicen sus páginas.
use crate::comun::*;
use crate::organizar::escribir_grupos;
use crate::vista;
use anyhow::{bail, Context, Result};
use regex::Regex;
use std::path::PathBuf;

/// Divide por un texto que abre cada documento, por un dato que cambia o por páginas en blanco.
pub fn dividir(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let mut r = Vec::new();
    for ruta in e {
        let mut d = c.cargar(ruta)?;
        let b = a_bytes(&mut d)?;
        let (textos, blancas): (Vec<String>, Vec<bool>) = {
            let _g = vista::cerrojo();
            let doc = vista::abrir_bytes(b, None)?;
            let v = doc.pages().iter().map(|p| -> Result<(String, bool)> {
                let t = vista::lineas(vista::palabras(&p), 1000.0).iter().map(|l| l.texto()).collect::<Vec<_>>().join("\n");
                let blanca = t.trim().is_empty() && vista::pintar(&p, 40.0)?.to_luma8().pixels().filter(|x| x[0] < 225).count() < 8;
                Ok((t, blanca))
            }).collect::<Result<Vec<_>>>()?;
            v.into_iter().unzip()
        };
        let n = textos.len();
        let mut cortes = vec![false; n];
        match op.texto("criterio", "texto").as_str() {
            "texto" => {
                let q = op.opcional("patron").context("Escribe el texto que aparece al principio de cada documento")?.to_lowercase();
                let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
                for (i, t) in textos.iter().enumerate() {
                    cortes[i] = t.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ").contains(&q);
                }
            }
            "dato" => {
                // «Factura nº»: se corta cuando cambia lo que viene detrás.
                let q = op.opcional("patron").context("Escribe la etiqueta del dato, por ejemplo «Factura nº»")?;
                let q = q.split_whitespace().map(regex::escape).collect::<Vec<_>>().join(r"\s+");
                let re = Regex::new(&format!(r"(?i){q}\s*[:#.\-]?\s*([\w/\-]+)"))?;
                let mut ant: Option<String> = None;
                for (i, t) in textos.iter().enumerate() {
                    if let Some(x) = re.captures(t).map(|m| m[1].to_lowercase()) {
                        cortes[i] = ant.as_ref() != Some(&x);
                        ant = Some(x);
                    }
                }
            }
            "blanco" => {
                for i in 1..n {
                    cortes[i] = blancas[i - 1];
                }
            }
            x => bail!("Criterio desconocido: {x}"),
        }
        let quita = op.texto("criterio", "texto") == "blanco";
        let mut gr: Vec<Vec<u32>> = vec![vec![]];
        for i in 0..n {
            if cortes[i] && !gr.last().unwrap().is_empty() {
                gr.push(vec![]);
            }
            if !(quita && blancas[i]) {
                gr.last_mut().unwrap().push(i as u32 + 1);
            }
        }
        gr.retain(|g| !g.is_empty());
        if gr.len() < 2 {
            bail!("{}: con ese criterio no hay ningún punto donde dividir", nombre(ruta));
        }
        c.avisar(format!("{}: dividido en {} documentos", nombre(ruta), gr.len()));
        r.extend(escribir_grupos(c, ruta, d, gr)?);
    }
    Ok(r)
}
