//! Marca de agua, números de página y edición con elementos.
use crate::apuntes;
use crate::comun::*;
use crate::dibujo::{archivo_fuente, imagen, Capa, Letra, Pintor};
use anyhow::{bail, Context, Result};
use base64::Engine as _;
use image::DynamicImage;
use lopdf::{Document, ObjectId};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Abre una imagen respetando la orientación EXIF de los móviles.
pub fn abrir_imagen(datos: &[u8]) -> Result<DynamicImage> {
    use image::ImageDecoder;
    let l = image::ImageReader::new(std::io::Cursor::new(datos)).with_guessed_format()?;
    let mut d = l.into_decoder().context("El archivo no es una imagen compatible")?;
    let o = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut im = DynamicImage::from_decoder(d)?;
    im.apply_orientation(o);
    Ok(im)
}

/// Imagen desde una ruta o desde un `data:` en base64.
pub fn imagen_de(v: &str) -> Result<DynamicImage> {
    let datos = match v.strip_prefix("data:").and_then(|r| r.split_once(',')) {
        Some((_, b)) => base64::engine::general_purpose::STANDARD.decode(b.trim())?,
        None => std::fs::read(v).with_context(|| format!("No se puede leer la imagen {v}"))?,
    };
    abrir_imagen(&datos)
}

pub fn marca(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let con_imagen = op.texto("modo", "texto") == "imagen";
    let texto = op.texto("texto", "CONFIDENCIAL");
    let im = if con_imagen { Some(imagen_de(&op.opcional("imagen").context("Elige la imagen de la marca de agua")?)?) } else { None };
    let opac = (op.num("opacidad", 35.0) / 100.0).clamp(0.01, 1.0);
    let giro = op.num("giro", if con_imagen { 0.0 } else { 45.0 });
    let archivo = archivo_fuente(&op.texto("familia", "Arial"), op.bool("negrita", true), op.bool("cursiva", false));
    let tam = op.num("tam", 60.0).clamp(4.0, 600.0);
    let col = color(&op.texto("color", "#c8342c"));
    let (v, h) = posicion(&op.texto("posicion", "centro"));
    let debajo = op.texto("capa", "encima") == "debajo";
    let mut salidas = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let mut p = Pintor::default();
        let img = im.as_ref().map(|x| imagen(&mut d, x, None)).transpose()?;
        let idx = d.get_pages();
        for n in rangos(&op.texto("paginas", ""), idx.len() as u32)? {
            let geo = Geo::de(&d, idx[&n]);
            let mut capa = Capa::nueva(geo);
            let (w, al) = match &im {
                Some(x) => {
                    let w = geo.ancho() * op.num("escala", 40.0) / 100.0;
                    (w, w * x.height() as f32 / x.width() as f32)
                }
                None => (p.ancho(&mut d, archivo, tam, &texto)?, tam * 0.72),
            };
            // Caja que ocupa la marca una vez girada, para que no se salga de la página.
            let (s, k) = giro.to_radians().sin_cos();
            let (bw, bh) = (w * k.abs() + al * s.abs(), w * s.abs() + al * k.abs());
            let m = 24.0;
            let sitios: Vec<(f32, f32)> = if op.bool("mosaico", false) {
                (0..9).map(|i| (geo.ancho() * (2 * (i % 3) + 1) as f32 / 6.0, geo.alto() * (2 * (i / 3) + 1) as f32 / 6.0)).collect()
            } else {
                let x = [m + bw / 2.0, geo.ancho() / 2.0, geo.ancho() - m - bw / 2.0][h];
                let y = [geo.alto() - m - bh / 2.0, geo.alto() / 2.0, m + bh / 2.0][v];
                vec![(x, y)]
            };
            for (x, y) in sitios {
                capa.inicio(x, y, giro, opac);
                match img {
                    Some(id) => capa.imagen(id, -w / 2.0, -al / 2.0, w, al),
                    None => {
                        capa.texto(&mut d, &mut p, -w / 2.0, -al / 2.0, &Letra { archivo, tam, color: col }, &texto)?;
                    }
                }
                capa.fin();
            }
            capa.aplicar(&mut d, &mut p, idx[&n], debajo)?;
        }
        p.cerrar(&mut d)?;
        let s = c.destino(ruta, "_marca", "pdf")?;
        guardar(&mut d, &s)?;
        salidas.push(s);
    }
    Ok(salidas)
}

/// «arriba-izquierda», «centro», «abajo-derecha»... → (fila, columna).
fn posicion(t: &str) -> (usize, usize) {
    let v = if t.contains("arriba") { 0 } else if t.contains("abajo") { 2 } else { 1 };
    let h = if t.contains("izquierda") { 0 } else if t.contains("derecha") { 2 } else { 1 };
    (v, h)
}

pub fn numerar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let formato = op.texto("formato", "{n}");
    let archivo = archivo_fuente(&op.texto("familia", "Arial"), op.bool("negrita", false), op.bool("cursiva", false));
    let tam = op.num("tam", 11.0).clamp(4.0, 200.0);
    let col = color(&op.texto("color", "#000000"));
    let (v, h) = posicion(&op.texto("posicion", "abajo-centro"));
    let margen = op.num("margen", 10.0) * 72.0 / 25.4;
    let inicio = op.num("inicio", 1.0) as i64;
    let mut salidas = Vec::new();
    for (i, ruta) in e.iter().enumerate() {
        c.progreso(i, e.len(), &nombre(ruta));
        let mut d = c.cargar(ruta)?;
        let mut p = Pintor::default();
        let idx = d.get_pages();
        let mut pags = rangos(&op.texto("paginas", ""), idx.len() as u32)?;
        if op.bool("portada", false) {
            pags.retain(|n| *n != 1);
        }
        let ultimo = inicio + pags.len() as i64 - 1;
        for (k, n) in pags.iter().enumerate() {
            let geo = Geo::de(&d, idx[n]);
            let t = formato.replace("{n}", &(inicio + k as i64).to_string()).replace("{p}", &ultimo.to_string());
            let w = p.ancho(&mut d, archivo, tam, &t)?;
            let h = if op.bool("enfrentadas", false) && n % 2 == 0 { 2 - h } else { h };
            let x = [margen, (geo.ancho() - w) / 2.0, geo.ancho() - margen - w][h];
            let y = if v == 0 { geo.alto() - margen - tam * 0.72 } else { margen };
            let mut capa = Capa::nueva(geo);
            capa.texto(&mut d, &mut p, x, y, &Letra { archivo, tam, color: col }, &t)?;
            capa.aplicar(&mut d, &mut p, idx[n], false)?;
        }
        p.cerrar(&mut d)?;
        let s = c.destino(ruta, "_numerado", "pdf")?;
        guardar(&mut d, &s)?;
        salidas.push(s);
    }
    Ok(salidas)
}

/// Coloca una lista de elementos del editor visual. Coordenadas en puntos, origen arriba a la izquierda.
/// `editable` deja la capa marcada para poder retirarla y seguir editando otro día.
pub fn colocar(d: &mut Document, elementos: &[Value], editable: bool) -> Result<()> {
    let idx = d.get_pages();
    let mut por: BTreeMap<u32, Vec<&Value>> = BTreeMap::new();
    for el in elementos {
        let n = el["pagina"].as_u64().unwrap_or(1) as u32;
        if !idx.contains_key(&n) {
            bail!("La página {n} no existe");
        }
        if !apuntes::es_anotacion(el["tipo"].as_str().unwrap_or("")) {
            por.entry(n).or_default().push(el);
        }
    }
    let mut p = Pintor::default();
    for (n, els) in por {
        let mut capa = capa_de(d, &mut p, Geo::de(d, idx[&n]), &els)?;
        capa.editable = editable;
        capa.aplicar(d, &mut p, idx[&n], false)?;
    }
    p.cerrar(d)
}

fn capa_de(d: &mut Document, p: &mut Pintor, geo: Geo, els: &[&Value]) -> Result<Capa> {
    let mut capa = Capa::nueva(geo);
    let alto = geo.alto();
    for el in els {
        let op = Op(el);
        let (x, y, w, h) = (op.num("x", 0.0), op.num("y", 0.0), op.num("w", 0.0), op.num("h", 0.0));
        let opac = (op.num("opacidad", 100.0) / 100.0).clamp(0.01, 1.0);
        let col = color(&op.texto("color", "#000000"));
        let relleno = op.opcional("relleno").map(|r| color(&r));
        let grosor = op.num("grosor", 1.5);
        let borde = (grosor > 0.0).then_some((col, grosor));
        // Todo se dibuja alrededor del centro de la caja, para girar sobre él. El giro es horario.
        let (cx, cy) = (x + w / 2.0, alto - y - h / 2.0);
        capa.inicio(cx, cy, -op.num("giro", 0.0), opac);
        let local = |px: f32, py: f32| (px - cx, alto - py - cy);
        match op.texto("tipo", "").as_str() {
            "texto" => {
                let tam = op.num("tam", 14.0).clamp(1.0, 800.0);
                let archivo = archivo_fuente(&op.texto("familia", "Arial"), op.bool("negrita", false), op.bool("cursiva", false));
                if let Some(r) = relleno {
                    capa.rectangulo(-w / 2.0, -h / 2.0, w, h, Some(r), None);
                }
                let l = Letra { archivo, tam, color: col };
                let m = op.num("margen", 0.0);
                let ancho = if w > 1.0 { w - 2.0 * m + 0.5 } else { f32::MAX };
                for (i, t) in p.partir(d, archivo, tam, &op.texto("texto", ""), ancho)?.iter().enumerate() {
                    let aw = p.ancho(d, archivo, tam, t)?;
                    let dx = match op.texto("alinear", "izquierda").as_str() {
                        "centro" => (w - aw) / 2.0,
                        "derecha" => w - aw - m,
                        _ => m,
                    };
                    let y = h / 2.0 - m - tam * (0.95 + 1.2 * i as f32);
                    capa.texto(d, p, -w / 2.0 + dx, y, &l, t)?;
                    if op.bool("subrayado", false) {
                        capa.trazo(&[(-w / 2.0 + dx, y - tam * 0.12), (-w / 2.0 + dx + aw, y - tam * 0.12)], col, tam * 0.06);
                    }
                }
            }
            "imagen" => {
                let im = imagen_de(&op.opcional("imagen").context("Falta la imagen")?)?;
                let id = imagen(d, &im, if im.color().has_alpha() || (im.width() * im.height()) < 250_000 { None } else { Some(88) })?;
                capa.imagen(id, -w / 2.0, -h / 2.0, w, h);
            }
            "rectangulo" => capa.rectangulo(-w / 2.0, -h / 2.0, w, h, relleno, borde),
            "elipse" => capa.elipse(-w / 2.0, -h / 2.0, w, h, relleno, borde),
            "tabla" => apuntes::tabla(&mut capa, d, p, el, w, h)?,
            "resaltado" => {
                capa.multiplicar();
                capa.rectangulo(-w / 2.0, -h / 2.0, w, h, Some(col), None);
            }
            "linea" | "trazo" | "flecha" => {
                if op.bool("rotulador", false) {
                    capa.multiplicar();
                }
                let pts: Vec<(f32, f32)> = op.lista("puntos").iter().map(|q| local(q[0].as_f64().unwrap_or(0.0) as f32, q[1].as_f64().unwrap_or(0.0) as f32)).collect();
                capa.trazo(&pts, col, grosor.max(0.2));
                if op.texto("tipo", "") == "flecha" && pts.len() >= 2 {
                    let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
                    let ang = (b.1 - a.1).atan2(b.0 - a.0);
                    let l = 6.0 + grosor * 3.0;
                    let pt = |k: f32| (b.0 - l * (ang + k).cos(), b.1 - l * (ang + k).sin());
                    capa.trazo(&[pt(0.45), b, pt(-0.45)], col, grosor);
                }
            }
            t => bail!("Elemento desconocido: «{t}»"),
        }
        capa.fin();
    }
    Ok(capa)
}

/// Apariencia suelta de un grupo de elementos: la usa la firma digital visible.
pub fn apariencia(d: &mut Document, p: &mut Pintor, w: f32, h: f32, els: &[Value], matriz: [f32; 6]) -> Result<ObjectId> {
    let capa = capa_de(d, p, Geo { caja: [0.0, 0.0, w, h], giro: 0 }, &els.iter().collect::<Vec<_>>())?;
    Ok(capa.objeto(d, p, matriz))
}

/// `origen`: el PDF que abrió el usuario, cuando `e[0]` es la copia de trabajo del editor.
pub fn editar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let op = c.op;
    let els = op.lista("elementos");
    let origen = op.opcional("origen").map(PathBuf::from);
    if els.is_empty() && origen.is_none() {
        bail!("No has añadido nada al documento");
    }
    let taller = origen.is_some();
    let origen = origen.unwrap_or_else(|| e[0].clone());
    let sobrescribir = op.bool("sobrescribir", false);
    let firmado = !crate::firma::validar(&origen).unwrap_or_default().is_empty();
    if sobrescribir && (firmado || cargar(&origen, None).is_err()) {
        bail!("{} está firmado o protegido con contraseña, y reemplazarlo le quitaría esa protección. Guarda una copia", nombre(&origen));
    }
    let mut d = if taller { cargar(&e[0], None)? } else { c.cargar(&e[0])? };
    apuntes::fijar(&mut d);
    let s = if sobrescribir {
        origen.clone()
    } else {
        // Al volver a editar una copia no se acumulan los sufijos.
        let ya = origen.file_stem().is_some_and(|x| x.to_string_lossy().ends_with("_editado"));
        c.destino(&origen, if ya { "" } else { "_editado" }, "pdf")?
    };
    c.progreso(0, 2, "Colocando los elementos");
    colocar(&mut d, &els, true)?;
    apuntes::anotar(&mut d, &els, s.parent().unwrap_or(Path::new(".")))?;
    if op.0["indice"].is_array() {
        apuntes::poner_indice(&mut d, &op.lista("indice"))?;
    }
    apuntes::guardar_elementos(&mut d, &els)?;
    c.progreso(1, 2, "Guardando");
    let b = a_bytes_editable(&mut d)?;
    if sobrescribir {
        // Se escribe aparte y se cambia al final: un corte a medias no estropea el original.
        let t = s.with_extension("pdf.tmp");
        std::fs::write(&t, b).and_then(|_| std::fs::rename(&t, &s)).map_err(|x| {
            let _ = std::fs::remove_file(&t);
            anyhow::anyhow!("No se puede reemplazar {}: ciérralo en otros programas ({x})", nombre(&s))
        })?;
    } else {
        std::fs::write(&s, b)?;
    }
    if firmado {
        c.avisar("El original llevaba una firma digital. La copia editada ya no la conserva como válida");
    }
    Ok(vec![s])
}
