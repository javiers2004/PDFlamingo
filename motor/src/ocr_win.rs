//! Reconocedor integrado en Windows.
use super::Leida;
use anyhow::{Context, Result};
use image::DynamicImage;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

pub struct Motor(OcrEngine);

pub fn disponible() -> bool {
    true
}

pub fn idiomas() -> Result<Vec<(String, String)>> {
    let l = OcrEngine::AvailableRecognizerLanguages()?;
    let mut r = Vec::new();
    for i in 0..l.Size()? {
        let x = l.GetAt(i)?;
        r.push((x.LanguageTag()?.to_string_lossy(), x.DisplayName()?.to_string_lossy()));
    }
    Ok(r)
}

impl Motor {
    pub fn nuevo(idioma: &str) -> Result<Motor> {
        motor(idioma).map(Motor)
    }
    pub fn reconocer(&self, im: &DynamicImage) -> Result<(Vec<Leida>, f32)> {
        reconocer(&self.0, im)
    }
}

fn motor(idioma: &str) -> Result<OcrEngine> {
    if idioma.is_empty() || idioma == "auto" {
        return OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| {
            let (t, _) = idiomas()?.into_iter().next().context("Windows no tiene ningún idioma de OCR instalado")?;
            Ok(OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(t))?)?)
        });
    }
    OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(idioma))?)
        .with_context(|| format!("El idioma de OCR «{idioma}» no está instalado. Añádelo en Configuración de Windows › Hora e idioma › Idioma y región"))
}

fn reconocer(m: &OcrEngine, im: &DynamicImage) -> Result<(Vec<Leida>, f32)> {
    let max = OcrEngine::MaxImageDimension()? as f32;
    let k = (max / im.width().max(im.height()) as f32).min(1.0);
    let im = if k < 1.0 { im.resize((im.width() as f32 * k) as u32, (im.height() as f32 * k) as u32, image::imageops::FilterType::Triangle) } else { im.clone() };
    let mut b = im.to_rgba8();
    for p in b.pixels_mut() {
        p.0.swap(0, 2);
    }
    let w = DataWriter::new()?;
    w.WriteBytes(b.as_raw())?;
    let sb = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, b.width() as i32, b.height() as i32)?;
    let r = m.RecognizeAsync(&sb)?.join()?;
    let ang = r.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0) as f32;
    let mut v = Vec::new();
    let ls = r.Lines()?;
    for i in 0..ls.Size()? {
        let ws = ls.GetAt(i)?.Words()?;
        let ini = v.len();
        let (mut y0, mut y1) = (f32::MAX, 0.0f32);
        for j in 0..ws.Size()? {
            let p = ws.GetAt(j)?;
            let c = p.BoundingRect()?;
            y0 = y0.min(c.Y / k);
            y1 = y1.max((c.Y + c.Height) / k);
            v.push(Leida { t: p.Text()?.to_string_lossy(), x: c.X / k, y: c.Y / k, w: c.Width / k, h: c.Height / k, linea: (0.0, 0.0) });
        }
        for p in &mut v[ini..] {
            p.linea = (y0, y1);
        }
    }
    Ok((v, ang))
}
