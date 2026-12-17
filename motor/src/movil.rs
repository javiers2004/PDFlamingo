//! Captura desde el móvil: un servidor temporal en la red local, protegido por una dirección secreta.
use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Response, Server};

const MAX: u64 = 40 * 1024 * 1024;

pub struct Captura {
    activo: Arc<AtomicBool>,
    recibidas: Arc<Mutex<Vec<PathBuf>>>,
    pub url: String,
}

impl Drop for Captura {
    fn drop(&mut self) {
        self.activo.store(false, Ordering::Relaxed);
    }
}

/// Dirección de este equipo en la red local. No envía nada: solo consulta la ruta.
fn ip_local() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|i| !i.is_loopback())
}

impl Captura {
    pub fn iniciar(carpeta: PathBuf) -> Result<Captura> {
        std::fs::create_dir_all(&carpeta)?;
        let ip = ip_local().context("El equipo no está conectado a ninguna red")?;
        // Solo escucha en la dirección de la red local, no en todas.
        let s = Server::http((ip, 0)).map_err(|e| anyhow!("No se puede abrir la recepción: {e}"))?;
        let puerto = s.server_addr().to_ip().context("Sin puerto")?.port();
        let secreto = format!("/{:032x}", rand::random::<u128>());
        let url = format!("http://{ip}:{puerto}{secreto}");
        let activo = Arc::new(AtomicBool::new(true));
        let recibidas = Arc::new(Mutex::new(Vec::new()));
        let (a, r) = (activo.clone(), recibidas.clone());
        std::thread::spawn(move || {
            // Se apaga solo a los 20 minutos aunque alguien olvide cerrarlo.
            let fin = Instant::now() + Duration::from_secs(1200);
            while a.load(Ordering::Relaxed) && Instant::now() < fin {
                let Ok(Some(mut q)) = s.recv_timeout(Duration::from_millis(300)) else { continue };
                let html = Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
                let texto = |t: &str, c: u16| Response::from_string(t).with_status_code(c);
                if q.url() != secreto {
                    let _ = q.respond(texto("No encontrado", 404));
                    continue;
                }
                let _ = match q.method() {
                    Method::Get => q.respond(Response::from_string(PAGINA.replace("{NOMBRE}", crate::NOMBRE)).with_header(html)),
                    Method::Post => {
                        let mut b = Vec::new();
                        let leido = q.as_reader().take(MAX + 1).read_to_end(&mut b);
                        let ext = match image::guess_format(&b) {
                            Ok(image::ImageFormat::Jpeg) => Some("jpg"),
                            Ok(image::ImageFormat::Png) => Some("png"),
                            Ok(image::ImageFormat::WebP) => Some("webp"),
                            _ => None,
                        };
                        match ext {
                            Some(x) if leido.is_ok() && b.len() as u64 <= MAX => {
                                let mut l = r.lock().unwrap();
                                let p = carpeta.join(format!("movil_{}_{:03}.{x}", chrono::Local::now().format("%Y%m%d_%H%M%S"), l.len() + 1));
                                if std::fs::write(&p, &b).is_ok() {
                                    l.push(p);
                                    q.respond(texto("ok", 200))
                                } else {
                                    q.respond(texto("No se ha podido guardar", 500))
                                }
                            }
                            _ => q.respond(texto("Solo se admiten fotos de hasta 40 MB", 400)),
                        }
                    }
                    _ => q.respond(texto("No permitido", 405)),
                };
            }
        });
        Ok(Captura { activo, recibidas, url })
    }
    pub fn recibidas(&self) -> Vec<PathBuf> {
        self.recibidas.lock().unwrap().clone()
    }
    pub fn datos(&self) -> Result<Value> {
        let q = qrcode::QrCode::new(self.url.as_bytes())?.render::<image::Luma<u8>>().min_dimensions(260, 260).build();
        let mut b = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(q).write_to(&mut b, image::ImageFormat::Png)?;
        Ok(json!({"url": self.url, "qr": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b.into_inner()))}))
    }
}

/// La foto se reduce a JPEG en el propio móvil: así se envía rápido y sirve también el formato HEIC del iPhone.
const PAGINA: &str = r##"<!doctype html><html lang="es"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{NOMBRE} · Escanear</title>
<style>body{font:17px system-ui;margin:0;padding:28px 20px;text-align:center;background:#f6f5f4;color:#222}label{display:block;background:#c8342c;color:#fff;border-radius:14px;padding:22px;margin:18px 0;font-weight:600;font-size:19px}label.b{background:#fff;color:#c8342c;border:2px solid #c8342c}input{display:none}#e{min-height:28px;margin-top:18px}</style>
<h2>Escanear con {NOMBRE}</h2><p>Las fotos llegan directamente a tu ordenador por la red local.</p>
<label>Hacer una foto<input type="file" accept="image/*" capture="environment"></label><label class="b">Elegir de la galería<input type="file" accept="image/*" multiple></label><div id="e" role="status"></div>
<script>let n=0;const e=document.getElementById('e');
async function jpg(f){try{const b=await createImageBitmap(f,{imageOrientation:'from-image'});const k=Math.min(1,3500/Math.max(b.width,b.height));const c=document.createElement('canvas');c.width=b.width*k;c.height=b.height*k;c.getContext('2d').drawImage(b,0,0,c.width,c.height);return await new Promise(r=>c.toBlob(r,'image/jpeg',.9))}catch(x){return f}}
document.querySelectorAll('input').forEach(i=>i.onchange=async()=>{for(const f of i.files){e.textContent='Enviando…';try{const r=await fetch(location.href,{method:'POST',body:await jpg(f)});if(!r.ok)throw Error(await r.text());n++;e.textContent=n+(n==1?' página enviada':' páginas enviadas')}catch(x){e.textContent='No se ha podido enviar: '+x.message;break}}i.value=''})</script></html>"##;
