//! Firma digital PAdES y validación. La criptografía la pone Windows o, en los demás sistemas, el propio programa.
use crate::comun::*;
use crate::dibujo::Pintor;
use crate::editar;
use anyhow::{bail, Context, Result};
use lopdf::{dictionary, Document, IncrementalDocument, Object, ObjectId, StringFormat};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[cfg(windows)]
#[path = "cripto_win.rs"]
mod cripto;
#[cfg(not(windows))]
#[path = "cripto_puro.rs"]
mod cripto;
pub use cripto::certificados;
use cripto::{con_identidad, verificar, Identidad};

/// Hueco reservado para la firma, en bytes. Da de sobra para la cadena y el sello de tiempo.
const HUECO: usize = 24_576;
const MARCA: &[u8] = b"1111111111 2222222222 3333333333";

/// Resultado de comprobar una firma correcta.
pub struct Verificada {
    pub firmante: String,
    pub emisor: String,
    pub confianza: bool,
    pub detalle: &'static str,
}

pub(crate) fn der(etiqueta: u8, c: &[u8]) -> Vec<u8> {
    let mut v = vec![etiqueta];
    match c.len() {
        n if n < 128 => v.push(n as u8),
        n if n < 256 => v.extend([0x81, n as u8]),
        n if n < 65_536 => v.extend([0x82, (n >> 8) as u8, n as u8]),
        n => v.extend([0x83, (n >> 16) as u8, (n >> 8) as u8, n as u8]),
    }
    v.extend(c);
    v
}

pub(crate) fn largo_der(b: &[u8]) -> Option<usize> {
    let n = *b.get(1)? as usize;
    if n < 128 {
        return Some(n + 2);
    }
    let k = n & 0x7F;
    if k == 0 || k > 4 {
        return None;
    }
    Some(b.get(2..2 + k)?.iter().fold(0usize, |a, x| (a << 8) | *x as usize) + 2 + k)
}

fn fecha_pdf(f: chrono::DateTime<chrono::Local>) -> String {
    let z = f.format("%z").to_string();
    format!("D:{}{}'{}'", f.format("%Y%m%d%H%M%S"), &z[..3], &z[3..])
}

fn firmar_bytes(datos: Vec<u8>, op: Op, c: &Identidad) -> Result<Vec<u8>> {
    let d = cargar_bytes(&datos, None)?;
    if d.was_encrypted() {
        bail!("Quita antes la protección del PDF con Desbloquear PDF");
    }
    let idx = d.get_pages();
    let cat_id = d.trailer.get(b"Root")?.as_reference()?;
    let previas = d.objects.values().filter(|o| matches!(o, Object::Dictionary(x) if matches!(x.get(b"FT"), Ok(Object::Name(n)) if n == b"Sig"))).count();
    let zona = op.0["zona"].clone();
    let visible = zona.is_object();
    let pag = if visible { zona["pagina"].as_u64().unwrap_or(1) as u32 } else { 1 };
    let pid = *idx.get(&pag).with_context(|| format!("La página {pag} no existe"))?;
    let geo = Geo::de(&d, pid);
    let mut form = d.catalog()?.get(b"AcroForm").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_dict().ok().cloned()).unwrap_or_default();
    let form_id = d.catalog()?.get(b"AcroForm").ok().and_then(|o| o.as_reference().ok());
    let mut campos = form.get(b"Fields").ok().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default();
    let anots = d.get_dictionary(pid)?.get(b"Annots").ok().cloned();
    let mut lista = anots.as_ref().and_then(|o| d.dereference(o).ok()).and_then(|o| o.1.as_array().ok().cloned()).unwrap_or_default();

    let mut inc = IncrementalDocument::create_from(datos, d);
    inc.opt_clone_object_to_new_document(cat_id)?;
    inc.opt_clone_object_to_new_document(pid)?;
    let n = &mut inc.new_document;
    // Word genera tablas híbridas: este puntero es de la revisión anterior y aquí no vale.
    n.trailer.remove(b"XRefStm");
    let ahora = chrono::Local::now();
    let quien = c.nombre();
    let mut sig = dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "ETSI.CAdES.detached",
        "ByteRange" => vec![0.into(), 1_111_111_111i64.into(), 2_222_222_222i64.into(), 3_333_333_333i64.into()],
        "Contents" => Object::String(vec![0; HUECO], StringFormat::Hexadecimal),
        "M" => Object::string_literal(fecha_pdf(ahora)), "Name" => cadena(&quien),
    };
    for (k, o) in [("Reason", "motivo"), ("Location", "lugar"), ("ContactInfo", "contacto")] {
        if let Some(v) = op.opcional(o) {
            sig.set(k, cadena(&v));
        }
    }
    let sig = n.add_object(sig);
    let mut widget = dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => cadena(&format!("Firma{}", previas + 1)), "V" => sig, "F" => 132, "P" => pid,
        "Rect" => arr(&[0.0; 4]),
    };
    if visible {
        let z = |k: &str| zona[k].as_f64().unwrap_or(0.0) as f32;
        let (w, h) = (z("w").max(20.0), z("h").max(12.0));
        widget.set("Rect", arr(&geo.rect_usuario(z("x"), z("y"), w, h)));
        let mut els = Vec::new();
        let mut x = 0.0;
        if let Some(im) = op.opcional("imagen") {
            let i = editar::imagen_de(&im)?;
            let k = (w * 0.45 / i.width() as f32).min(h / i.height() as f32);
            let (iw, ih) = (i.width() as f32 * k, i.height() as f32 * k);
            els.push(json!({"tipo": "imagen", "imagen": im, "x": (w * 0.45 - iw) / 2.0, "y": (h - ih) / 2.0, "w": iw, "h": ih}));
            x = w * 0.47;
        }
        let mut t = format!("Firmado digitalmente por\n{quien}\n{}", ahora.format("%d/%m/%Y %H:%M:%S"));
        for (k, e) in [("motivo", "Motivo"), ("lugar", "Lugar")] {
            if let Some(v) = op.opcional(k) {
                t.push_str(&format!("\n{e}: {v}"));
            }
        }
        // El texto se reduce hasta caber en la caja.
        let mut p = Pintor::default();
        let mut tam = 11.0f32;
        while tam > 3.0 && p.partir(n, "arial.ttf", tam, &t, w - x)?.len() as f32 * tam * 1.2 > h {
            tam -= 0.5;
        }
        els.push(json!({"tipo": "texto", "texto": t, "x": x, "y": 0.0, "w": w - x, "h": h, "tam": tam}));
        let m = geo.matriz();
        let ap = editar::apariencia(n, &mut p, w, h, &els, [m[0], m[1], m[2], m[3], 0.0, 0.0])?;
        p.cerrar(n)?;
        widget.set("AP", dictionary! {"N" => ap});
    }
    let widget: Object = n.add_object(widget).into();
    lista.push(widget.clone());
    campos.push(widget);
    match anots {
        Some(Object::Reference(id)) => n.set_object(id, lista),
        _ => n.get_dictionary_mut(pid)?.set("Annots", lista),
    }
    form.set("Fields", campos);
    form.set("SigFlags", 3);
    form.remove(b"NeedAppearances");
    match form_id {
        Some(id) => n.set_object(id, form),
        None => n.get_dictionary_mut(cat_id)?.set("AcroForm", form),
    }
    let mut b = Vec::new();
    inc.save_to(&mut b)?;

    let ini = inc.get_prev_documents_bytes().len();
    let m = buscar(&b, MARCA, ini).context("No se encuentra el hueco de la firma")?;
    let ceros = vec![b'0'; HUECO * 2];
    let h = buscar(&b, &ceros, ini).context("No se encuentra el hueco de la firma")? - 1;
    let fin = h + HUECO * 2 + 2;
    let total = b.len();
    let br = format!("{h} {fin} {}", total - fin);
    b[m..m + MARCA.len()].copy_from_slice(format!("{br:<0$}", MARCA.len()).as_bytes());
    let tsa = op.opcional("tsa");
    let f = c.cms([&b[..h], &b[fin..]], tsa.as_deref())?;
    if f.len() > HUECO {
        bail!("La firma ocupa más de lo previsto");
    }
    for (i, x) in f.iter().enumerate() {
        b[h + 1 + i * 2..h + 3 + i * 2].copy_from_slice(format!("{x:02X}").as_bytes());
    }
    Ok(b)
}

fn buscar(b: &[u8], q: &[u8], desde: usize) -> Option<usize> {
    let mut i = desde;
    while i + q.len() <= b.len() {
        // Salta hasta el siguiente candidato; comparar ventana a ventana sería lentísimo con hueco grande.
        if b[i] == q[0] && b[i..].starts_with(q) {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub fn firmar(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    con_identidad(c.op, |cert| {
        let (ini, fin) = cert.fechas();
        let ahora = chrono::Utc::now();
        if ahora < ini || ahora > fin {
            bail!("El certificado de {} caducó o aún no es válido ({} – {})", cert.nombre(), ini.format("%d/%m/%Y"), fin.format("%d/%m/%Y"));
        }
        let mut r = Vec::new();
        for (i, ruta) in e.iter().enumerate() {
            c.progreso(i, e.len(), &format!("Firmando {}", nombre(ruta)));
            let b = firmar_bytes(std::fs::read(ruta)?, c.op, cert).with_context(|| nombre(ruta))?;
            let v = validar_bytes(&b)?;
            if v.last().is_none_or(|x| x["integra"] != true) {
                bail!("La firma generada no supera la comprobación: no se ha guardado nada");
            }
            let s = c.destino(ruta, "_firmado", "pdf")?;
            std::fs::write(&s, b)?;
            r.push(s);
        }
        c.avisar(format!("Firmado con el certificado de {}", cert.nombre()));
        Ok(r)
    })
}

/// Comprueba todas las firmas de un PDF.
pub fn validar(ruta: &Path) -> Result<Vec<Value>> {
    validar_bytes(&std::fs::read(ruta)?)
}

fn validar_bytes(b: &[u8]) -> Result<Vec<Value>> {
    let d = cargar_bytes(b, None)?;
    let mut r: Vec<(i64, Value)> = Vec::new();
    for o in d.objects.values() {
        let Object::Dictionary(s) = o else { continue };
        let (Ok(br), Ok(Object::String(cont, _))) = (s.get(b"ByteRange").and_then(|x| d.dereference(x)).and_then(|x| x.1.as_array()), s.get(b"Contents")) else { continue };
        let br: Vec<i64> = br.iter().filter_map(|x| x.as_i64().ok()).collect();
        let t = |k: &[u8]| s.get(k).map(de_cadena).unwrap_or_default();
        let mut v = json!({"firmante": t(b"Name"), "fecha": fecha_legible(&t(b"M")), "motivo": t(b"Reason"), "lugar": t(b"Location"), "integra": false, "confianza": false, "completa": false, "detalle": ""});
        let [a0, a1, b0, b1] = br[..] else { continue };
        let tramo = |x: i64, y: i64| b.get(usize::try_from(x).ok()?..usize::try_from(x.checked_add(y)?).ok()?);
        let (Some(p1), Some(p2)) = (tramo(a0, a1), tramo(b0, b1)) else {
            v["detalle"] = "El rango firmado no es válido".into();
            r.push((0, v));
            continue;
        };
        // Lo único que puede quedar fuera de la firma es la propia firma.
        let hueco_ok = a0 == 0 && b.get((a0 + a1) as usize) == Some(&b'<') && b.get(b0 as usize - 1) == Some(&b'>') && b[(a1 + 1) as usize..b0 as usize - 1].iter().all(u8::is_ascii_hexdigit);
        v["completa"] = (b0 + b1 == b.len() as i64).into();
        let firma = &cont[..largo_der(cont).unwrap_or(cont.len()).min(cont.len())];
        match verificar(firma, [p1, p2]) {
            Some(x) => {
                v["integra"] = hueco_ok.into();
                v["confianza"] = x.confianza.into();
                v["firmante"] = x.firmante.into();
                v["emisor"] = x.emisor.into();
                v["detalle"] = if hueco_ok { x.detalle } else { "La firma deja partes del archivo sin proteger" }.into();
            }
            None => v["detalle"] = "El documento se ha modificado después de firmarlo, o la firma está dañada".into(),
        }
        r.push((b0 + b1, v));
    }
    r.sort_by_key(|x| x.0);
    Ok(r.into_iter().map(|x| x.1).collect())
}

fn fecha_legible(f: &str) -> String {
    let d: String = f.trim_start_matches("D:").chars().take(14).collect();
    chrono::NaiveDateTime::parse_from_str(&d, "%Y%m%d%H%M%S").map(|x| x.format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default()
}

/// Informe en PDF con el resultado de validar las firmas.
pub fn informe(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut t = vec![("Informe de validación de firmas".to_string(), 1)];
    for ruta in e {
        t.push((nombre(ruta), 2));
        t.push((format!("SHA-256: {}", resumen(&std::fs::read(ruta)?)), 0));
        let v = validar(ruta)?;
        if v.is_empty() {
            t.push(("No contiene firmas digitales.".into(), 0));
            c.avisar(format!("{}: sin firmas digitales", nombre(ruta)));
        }
        for x in v {
            let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
            let estado = if x["integra"] != true { "NO VÁLIDA" } else if x["confianza"] == true { "VÁLIDA" } else { "ÍNTEGRA, EMISOR NO RECONOCIDO" };
            t.push((format!("{estado}: {} · {}", s("firmante"), s("fecha")), 3));
            t.push((format!("{}. {}", s("detalle"), if x["completa"] == true { "La firma cubre todo el documento." } else { "Hay contenido añadido después de esta firma (por ejemplo, otra firma)." }), 0));
            c.avisar(format!("{}: {} — {estado}", nombre(ruta), s("firmante")));
        }
    }
    let s = c.destino_nombre("validacion_firmas", "pdf")?;
    std::fs::write(&s, texto_a_pdf(&t)?)?;
    Ok(vec![s])
}

pub fn resumen(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// PDF sencillo a partir de líneas con nivel: 0 = texto, 1–4 = título.
pub fn texto_a_pdf(lineas: &[(String, u8)]) -> Result<Vec<u8>> {
    use crate::dibujo::{anadir_pagina, documento, Capa, Letra};
    let mut d: Document = documento();
    let mut p = Pintor::default();
    let (w, h, m) = (595.28, 841.89, 56.0);
    let mut pid: ObjectId = anadir_pagina(&mut d, w, h)?;
    let mut capa = Capa::nueva(Geo::de(&d, pid));
    let mut y = h - m;
    for (t, n) in lineas {
        let (tam, arch, col) = match n {
            1 => (20.0, "arialbd.ttf", [0.6, 0.12, 0.1]),
            2 => (14.0, "arialbd.ttf", [0.1, 0.1, 0.1]),
            3 | 4 => (11.5, "arialbd.ttf", [0.1, 0.1, 0.1]),
            _ => (11.0, "arial.ttf", [0.0; 3]),
        };
        if *n > 0 {
            y -= tam * 0.5;
        }
        for r in p.partir(&mut d, arch, tam, t, w - 2.0 * m)? {
            if y - tam < m {
                capa.aplicar(&mut d, &mut p, pid, false)?;
                pid = anadir_pagina(&mut d, w, h)?;
                capa = Capa::nueva(Geo::de(&d, pid));
                y = h - m;
            }
            y -= tam;
            capa.texto(&mut d, &mut p, m, y, &Letra { archivo: arch, tam, color: col }, &r)?;
            y -= tam * 0.4;
        }
        y -= 4.0;
    }
    capa.aplicar(&mut d, &mut p, pid, false)?;
    p.cerrar(&mut d)?;
    a_bytes(&mut d)
}

/// Primera variable de entorno con valor.
fn entorno(l: &[&str]) -> String {
    l.iter().find_map(|v| std::env::var(v).ok()).unwrap_or_else(|| "no disponible".into())
}

/// Firma simple: coloca los elementos (firma, iniciales, nombre, fecha, sello...) y, si se pide,
/// añade un registro con las huellas del documento antes y después de firmar.
pub fn firma_simple(c: &Ctx, e: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let els = c.op.lista("elementos");
    if els.is_empty() {
        bail!("Coloca al menos una firma en el documento");
    }
    let antes = std::fs::read(&e[0])?;
    if !validar_bytes(&antes).unwrap_or_default().is_empty() {
        bail!("Este PDF ya lleva una firma digital y modificarlo la invalidaría. Añade la tuya con un certificado");
    }
    let mut d = c.cargar(&e[0])?;
    editar::colocar(&mut d, &els, false)?;
    let s = c.destino(&e[0], "_firmado", "pdf")?;
    guardar(&mut d, &s)?;
    let mut r = vec![s.clone()];
    if c.op.bool("registro", false) {
        let ahora = chrono::Local::now();
        let mut t = vec![
            ("Registro de firma".to_string(), 1),
            (format!("Documento: {}", nombre(&e[0])), 0),
            (format!("Fecha de la firma: {}", ahora.format("%d/%m/%Y %H:%M:%S %:z")), 0),
            (format!("Equipo: {} · Usuario: {}", entorno(&["COMPUTERNAME", "HOSTNAME"]), entorno(&["USERNAME", "USER"])), 0),
            (format!("Identificador: {:032x}", rand::random::<u128>()), 0),
            ("Huellas SHA-256".into(), 2),
            (format!("Original: {}", resumen(&antes)), 0),
            (format!("Firmado: {}", resumen(&std::fs::read(&s)?)), 0),
            ("Firmantes".into(), 2),
        ];
        let f = c.op.lista("firmantes");
        for x in &f {
            t.push((format!("{} {}", x["nombre"].as_str().unwrap_or("Sin nombre"), x["correo"].as_str().map(|m| format!("<{m}>")).unwrap_or_default()), 0));
        }
        if f.is_empty() {
            t.push((c.op.texto("nombre_firmante", "No indicado"), 0));
        }
        t.push(("Este registro se ha generado en el propio equipo. Es una firma electrónica simple: acredita la integridad del archivo, no la identidad de quien firma.".into(), 0));
        let q = c.destino(&e[0], "_registro_firma", "pdf")?;
        std::fs::write(&q, texto_a_pdf(&t)?)?;
        r.push(q);
    }
    Ok(r)
}

// La firma propia y la de Windows se contrastan entre sí: cada una debe aceptar lo que firma la otra.
#[cfg(all(test, windows))]
#[path = "cripto_puro.rs"]
#[allow(dead_code)]
mod puro;

#[cfg(all(test, windows))]
mod pruebas {
    use super::*;

    #[test]
    fn firma_propia_y_de_windows_se_entienden() {
        // Certificados de prueba: «cargo test» los lee de la carpeta indicada; sin ella no hay nada que contrastar.
        let Ok(dir) = std::env::var("LP_CERTIFICADOS") else { return };
        let partes: [&[u8]; 2] = [b"primera parte del PDF", b"y la segunda"];
        let mut vistos = 0;
        for f in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pfx" || x == "p12")) {
            let o = json!({"certificado": f, "clave_certificado": "prueba"});
            let propia = puro::con_identidad(Op(&o), |i| Ok((i.cms(partes, None)?, i.nombre(), i.fechas()))).unwrap_or_else(|e| panic!("{}: {e:#}", f.display()));
            let suya = con_identidad(Op(&o), |i| Ok((i.cms(partes, None)?, i.nombre(), i.fechas()))).unwrap();
            assert_eq!((&propia.1, propia.2), (&suya.1, suya.2), "{}", f.display());
            for (b, quien) in [(&propia.0, "propia"), (&suya.0, "de Windows")] {
                for (v, lector) in [(verificar(b, partes), "Windows"), (puro::verificar(b, partes), "propio")] {
                    let v = v.unwrap_or_else(|| panic!("{}: firma {quien}, lector {lector}", f.display()));
                    assert_eq!(v.firmante, propia.1);
                }
                assert!(puro::verificar(b, [b"otra cosa", b""]).is_none() && verificar(b, [b"otra cosa", b""]).is_none());
                let mut roto = b.clone();
                let n = roto.len() - 20;
                roto[n] ^= 1;
                assert!(puro::verificar(&roto, partes).is_none(), "{}: firma {quien} dañada", f.display());
            }
            vistos += 1;
        }
        assert!(vistos > 0);
    }
}
