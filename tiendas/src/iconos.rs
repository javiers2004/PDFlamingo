//! Todos los iconos salen de `icono.svg`. Los más pequeños, de `icono-mini.svg`, con menos detalle.
use crate::{escribir, raiz, salida};
use anyhow::{Context, Result};
use image::{ExtendedColorType, ImageEncoder};
use resvg::{tiny_skia, usvg};
use std::fs;

#[derive(Clone, Copy, PartialEq)]
pub enum Forma {
    /// Esquinas redondeadas sobre fondo transparente.
    Escritorio,
    /// Cuadrado completo sin transparencia: la tienda redondea.
    Lleno,
}

fn pintar(svg: &str, w: u32, h: u32) -> Result<tiny_skia::Pixmap> {
    let mut o = usvg::Options::default();
    o.fontdb_mut().load_fonts_dir(raiz().join("recursos/fuentes"));
    let t = usvg::Tree::from_str(svg, &o)?;
    let mut m = tiny_skia::Pixmap::new(w, h).context("Tamaño no válido")?;
    let e = (w as f32 / t.size().width()).min(h as f32 / t.size().height());
    resvg::render(&t, tiny_skia::Transform::from_scale(e, e), &mut m.as_mut());
    Ok(m)
}

/// Contenido del icono, sin la etiqueta svg que lo envuelve.
fn dibujo(mini: bool) -> Result<String> {
    let n = if mini { "icono-mini.svg" } else { "icono.svg" };
    let s = fs::read_to_string(raiz().join("tiendas").join(n))?;
    Ok(s[s.find('>').context(n)? + 1..s.rfind("</svg>").context(n)?].to_string())
}

pub fn png(lado: u32, f: Forma) -> Result<Vec<u8>> {
    dibujar(lado, f, lado <= 32)
}

fn dibujar(lado: u32, f: Forma, mini: bool) -> Result<Vec<u8>> {
    let d = dibujo(mini)?;
    let svg = match f {
        Forma::Escritorio => format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="15 15 78 78"><clipPath id="c"><rect x="17" y="17" width="74" height="74" rx="16"/></clipPath><g clip-path="url(#c)">{d}</g></svg>"#),
        Forma::Lleno => format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="14 14 80 80">{d}</svg>"#),
    };
    let m = pintar(&svg, lado, lado)?;
    if f == Forma::Escritorio {
        return Ok(m.encode_png()?);
    }
    sin_alfa(&m)
}

fn sin_alfa(m: &tiny_skia::Pixmap) -> Result<Vec<u8>> {
    let rgb: Vec<u8> = m.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect();
    let mut b = Vec::new();
    image::codecs::png::PngEncoder::new(&mut b).write_image(&rgb, m.width(), m.height(), ExtendedColorType::Rgb8)?;
    Ok(b)
}

/// Gráfico de cabecera de Google Play.
fn cabecera() -> Result<Vec<u8>> {
    let d = dibujo(false)?;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 500"><rect width="1024" height="500" fill="#d42f66"/><g transform="translate(40 28) scale(4.1)">{d}</g>
<g font-family="Carlito" fill="#fff"><text x="500" y="222" font-size="76" font-weight="700">Apuntes, firma</text><text x="500" y="302" font-size="76" font-weight="700">y PDF</text><text x="500" y="362" font-size="32">Sin cuentas. Sin subir tus archivos.</text></g></svg>"##
    );
    sin_alfa(&pintar(&svg, 1024, 500)?)
}

pub fn todo() -> Result<()> {
    let i = raiz().join("app/icons");
    for (n, t) in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)] {
        escribir(&i.join(n), png(t, Forma::Escritorio)?)?;
    }
    let mut ico = Vec::new();
    let marcos = [16u32, 24, 32, 48, 64, 256].iter().map(|t| Ok(image::codecs::ico::IcoFrame::with_encoded(png(*t, Forma::Escritorio)?, *t, *t, ExtendedColorType::Rgba8)?)).collect::<Result<Vec<_>>>()?;
    image::codecs::ico::IcoEncoder::new(&mut ico).encode_images(&marcos)?;
    escribir(&i.join("icon.ico"), ico)?;
    // Icono de macOS: una lista de PNG con una etiqueta por tamaño.
    let mut c = Vec::new();
    for (e, t) in [(b"ic11", 32u32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024)] {
        let p = png(t, Forma::Escritorio)?;
        c.extend(e);
        c.extend((p.len() as u32 + 8).to_be_bytes());
        c.extend(p);
    }
    let mut icns = b"icns".to_vec();
    icns.extend((c.len() as u32 + 8).to_be_bytes());
    icns.extend(c);
    escribir(&i.join("icon.icns"), icns)?;
    escribir(&raiz().join("app/ui/icono.png"), dibujar(64, Forma::Escritorio, true)?)?;
    escribir(&salida("google/icono-512.png"), png(512, Forma::Lleno)?)?;
    escribir(&salida("google/grafico-1024x500.png"), cabecera()?)?;
    escribir(&salida("microsoft/logotipo-300.png"), png(300, Forma::Escritorio)?)?;
    escribir(&salida("apple/icono-1024.png"), png(1024, Forma::Lleno)?)?;
    // Proyecto de Xcode: se repinta cada imagen del catálogo con su mismo tamaño.
    let x = raiz().join("app/gen/apple/Assets.xcassets/AppIcon.appiconset");
    for f in fs::read_dir(x).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")) {
        escribir(&f, png(image::image_dimensions(&f)?.0, Forma::Lleno)?)?;
    }
    Ok(())
}
