//! Reconocedor Vision, integrado en macOS e iOS.
use super::Leida;
use anyhow::{anyhow, bail, Result};
use image::DynamicImage;
use objc2::rc::autoreleasepool;
use objc2::AnyThread;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSRange, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

const NOMBRES: &[(&str, &str)] = &[
    ("es-ES", "Español"), ("en-US", "English"), ("fr-FR", "Français"), ("pt-BR", "Português"), ("it-IT", "Italiano"), ("de-DE", "Deutsch"),
    ("zh-Hans", "简体中文"), ("zh-Hant", "繁體中文"), ("ja-JP", "日本語"), ("ko-KR", "한국어"), ("ru-RU", "Русский"), ("uk-UA", "Українська"), ("ar-SA", "العربية"),
];

pub struct Motor(Vec<String>);

pub fn disponible() -> bool {
    true
}

pub fn idiomas() -> Result<Vec<(String, String)>> {
    let r = unsafe { VNRecognizeTextRequest::new().supportedRecognitionLanguagesAndReturnError() }.map_err(|e| anyhow!("{}", e.localizedDescription()))?;
    Ok(r.iter().map(|c| c.to_string()).map(|c| (c.clone(), NOMBRES.iter().find(|n| n.0 == c).map_or(c, |n| n.1.to_string()))).collect())
}

impl Motor {
    pub fn nuevo(idioma: &str) -> Result<Motor> {
        let l = idiomas()?;
        if idioma.is_empty() || idioma == "auto" {
            return Ok(Motor(["es-ES", "en-US"].iter().filter(|c| l.iter().any(|x| x.0 == **c)).map(|c| c.to_string()).collect()));
        }
        if !l.iter().any(|x| x.0 == idioma) {
            bail!("El sistema no reconoce el idioma «{idioma}»");
        }
        Ok(Motor(vec![idioma.into()]))
    }

    pub fn reconocer(&self, im: &DynamicImage) -> Result<(Vec<Leida>, f32)> {
        let mut b = std::io::Cursor::new(Vec::new());
        im.to_luma8().write_to(&mut b, image::ImageFormat::Png)?;
        let (w, h) = (im.width() as f64, im.height() as f64);
        autoreleasepool(|_| unsafe {
            let pet = VNRecognizeTextRequest::new();
            pet.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            pet.setUsesLanguageCorrection(true);
            let l: Vec<_> = self.0.iter().map(|c| NSString::from_str(c)).collect();
            pet.setRecognitionLanguages(&NSArray::from_retained_slice(&l));
            let g = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &NSData::with_bytes(b.get_ref()), &NSDictionary::new());
            let lista: &VNRequest = &pet;
            g.performRequests_error(&NSArray::from_slice(&[lista])).map_err(|e| anyhow!("No se ha podido leer la página: {}", e.localizedDescription()))?;
            let mut v = Vec::new();
            for o in pet.results().into_iter().flatten() {
                let Some(c) = o.topCandidates(1).firstObject() else { continue };
                let texto = c.string().to_string();
                let ini = v.len();
                for (desde, p) in palabras(&texto) {
                    let Ok(r) = c.boundingBoxForRange_error(NSRange::new(desde, p.encode_utf16().count())) else { continue };
                    // Vision mide de 0 a 1 y desde abajo.
                    let q = r.boundingBox();
                    let (x, y, pw, ph) = (q.origin.x * w, (1.0 - q.origin.y - q.size.height) * h, q.size.width * w, q.size.height * h);
                    v.push(Leida { t: p.into(), x: x as f32, y: y as f32, w: pw as f32, h: ph as f32, linea: (0.0, 0.0) });
                }
                let y0 = v[ini..].iter().map(|p| p.y).fold(f32::MAX, f32::min);
                let y1 = v[ini..].iter().map(|p| p.y + p.h).fold(0.0, f32::max);
                v[ini..].iter_mut().for_each(|p| p.linea = (y0, y1));
            }
            Ok((v, 0.0))
        })
    }
}

/// Palabras con su posición en unidades UTF-16, que es como cuenta Apple.
fn palabras(t: &str) -> Vec<(usize, &str)> {
    let mut v = Vec::new();
    let mut pos = 0;
    for p in t.split(' ') {
        if !p.is_empty() {
            v.push((pos, p));
        }
        pos += p.encode_utf16().count() + 1;
    }
    v
}
