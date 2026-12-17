//! Motor de PDFlamingo: cada herramienta recibe archivos y opciones en JSON y deja el resultado en una carpeta.
pub mod a_pdf;
pub mod apuntes;
pub mod comun;
pub mod contenido;
pub mod desde_pdf;
pub mod dibujo;
pub mod editar;
pub mod estructura;
pub mod firma;
pub mod formularios;
pub mod movil;
pub mod ocr;
pub mod optimizar;
pub mod organizar;
pub mod pdfa;
pub mod seguridad;
pub mod sistema;
pub mod vista;

/// Nombre público. Lo escribe `tiendas aplicar`.
pub const NOMBRE: &str = include_str!("nombre.txt");

use anyhow::{bail, Result};
use comun::{Ctx, Op};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug)]
pub struct Resultado {
    pub archivos: Vec<PathBuf>,
    pub avisos: Vec<String>,
}

pub fn ejecutar(id: &str, entradas: &[PathBuf], opciones: &Value, salida: &Path, progreso: &(dyn Fn(f32, &str) + Sync)) -> Result<Resultado> {
    let c = Ctx { salida: salida.to_path_buf(), op: Op(opciones), progreso, avisos: Default::default() };
    let sin_archivos = id == "cuaderno" || id == "html_pdf" && c.op.opcional("url").is_some();
    if entradas.is_empty() && !sin_archivos {
        bail!("Añade al menos un archivo");
    }
    let archivos = match id {
        "unir" => organizar::unir(&c, entradas),
        "dividir" => organizar::dividir(&c, entradas),
        "extraer" => organizar::extraer(&c, entradas),
        "eliminar" => organizar::eliminar(&c, entradas),
        "organizar" => organizar::organizar(&c, entradas),
        "rotar" => organizar::rotar(&c, entradas),
        "recortar" => organizar::recortar(&c, entradas),
        "comprimir" => optimizar::comprimir(&c, entradas),
        "reparar" => optimizar::reparar(&c, entradas),
        "marca" => editar::marca(&c, entradas),
        "numerar" => editar::numerar(&c, entradas),
        "editar" => editar::editar(&c, entradas),
        "proteger" => seguridad::proteger(&c, entradas),
        "desbloquear" => seguridad::desbloquear(&c, entradas),
        "censurar" => seguridad::censurar(&c, entradas),
        "comparar" => seguridad::comparar(&c, entradas),
        "ocr" => ocr::ocr(&c, entradas),
        "imagen_pdf" => a_pdf::imagenes(&c, entradas),
        "office_pdf" => a_pdf::de_office(&c, entradas),
        "html_pdf" => a_pdf::de_html(&c, entradas),
        "pdf_imagen" => desde_pdf::a_imagenes(&c, entradas),
        "pdf_word" => desde_pdf::a_word(&c, entradas),
        "pdf_powerpoint" => desde_pdf::a_powerpoint(&c, entradas),
        "pdf_excel" => desde_pdf::a_excel(&c, entradas),
        "pdf_markdown" => desde_pdf::a_markdown(&c, entradas),
        "pdf_texto" => desde_pdf::a_texto(&c, entradas),
        "pdfa" => pdfa::convertir(&c, entradas),
        "validar_pdfa" => pdfa::validar(&c, entradas),
        "firma_simple" => firma::firma_simple(&c, entradas),
        "firma_digital" => firma::firmar(&c, entradas),
        "validar_firmas" => firma::informe(&c, entradas),
        "form_crear" => formularios::crear(&c, entradas),
        "form_rellenar" => formularios::rellenar(&c, entradas),
        "dividir_contenido" => contenido::dividir(&c, entradas),
        "cuaderno" => apuntes::cuaderno(&c),
        "margen_notas" => apuntes::margen_notas(&c, entradas),
        "varias_por_hoja" => apuntes::varias_por_hoja(&c, entradas),
        "extraer_notas" => apuntes::extraer_notas(&c, entradas),
        "indice" => apuntes::indice(&c, entradas),
        _ => bail!("Herramienta desconocida: {id}"),
    }?;
    (progreso)(1.0, "Listo");
    Ok(Resultado { archivos, avisos: c.avisos.into_inner().unwrap() })
}

/// Encadena herramientas: la salida de cada paso es la entrada del siguiente.
/// `pasos`: [{"id": "ocr", "opciones": {...}}, ...]
pub fn ejecutar_flujo(pasos: &[Value], entradas: &[PathBuf], salida: &Path, progreso: &(dyn Fn(f32, &str) + Sync)) -> Result<Resultado> {
    if pasos.is_empty() {
        bail!("El flujo no tiene ningún paso");
    }
    let n = pasos.len();
    let mut actual = entradas.to_vec();
    let mut avisos = Vec::new();
    let mut temporales = Vec::new();
    for (i, p) in pasos.iter().enumerate() {
        let id = p["id"].as_str().unwrap_or("");
        let carpeta = if i + 1 == n {
            salida.to_path_buf()
        } else {
            let t = comun::Temporal::nueva()?;
            let r = t.0.clone();
            temporales.push(t);
            r
        };
        let avance = |f: f32, t: &str| progreso((i as f32 + f) / n as f32, &format!("Paso {} de {n}: {t}", i + 1));
        let r = ejecutar(id, &actual, &p["opciones"], &carpeta, &avance).map_err(|e| e.context(format!("Paso {} ({id})", i + 1)))?;
        actual = r.archivos;
        avisos.extend(r.avisos);
    }
    Ok(Resultado { archivos: actual, avisos })
}

pub fn a_jpeg(im: &image::DynamicImage, calidad: u8) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, calidad).encode_image(&im.to_rgb8())?;
    Ok(b)
}

/// Imagen del disco como `data:`, reducida a `max` píxeles de lado y con transparencia.
pub fn imagen_data(ruta: &Path, max: u32) -> Result<String> {
    use base64::Engine as _;
    let im = editar::abrir_imagen(&std::fs::read(ruta)?)?;
    let im = if im.width().max(im.height()) > max { im.resize(max, max, image::imageops::FilterType::Triangle) } else { im };
    let (tipo, b) = if im.color().has_alpha() {
        let mut b = std::io::Cursor::new(Vec::new());
        im.write_to(&mut b, image::ImageFormat::Png)?;
        ("png", b.into_inner())
    } else {
        ("jpeg", a_jpeg(&im, 90)?)
    };
    Ok(format!("data:image/{tipo};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

pub fn de_base64(t: &str) -> Result<Vec<u8>> {
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::STANDARD.decode(t)?)
}
