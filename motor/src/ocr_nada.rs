//! Sistemas sin reconocedor propio: la interfaz oculta el OCR.
use super::Leida;
use anyhow::{bail, Result};
use image::DynamicImage;

pub struct Motor;

pub fn disponible() -> bool {
    false
}

pub fn idiomas() -> Result<Vec<(String, String)>> {
    Ok(Vec::new())
}

impl Motor {
    pub fn nuevo(_idioma: &str) -> Result<Motor> {
        bail!("El reconocimiento de texto no está disponible en este dispositivo")
    }
    pub fn reconocer(&self, _im: &DynamicImage) -> Result<(Vec<Leida>, f32)> {
        bail!("El reconocimiento de texto no está disponible en este dispositivo")
    }
}
