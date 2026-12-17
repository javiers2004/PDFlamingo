//! Programas externos que ya están en el equipo y diferencias entre sistemas.
use crate::comun::Temporal;
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

#[cfg(windows)]
#[path = "sistema_win.rs"]
mod win;
#[cfg(windows)]
pub use win::{abrir, cuadro_error, powershell};

/// Qué puede hacer la aplicación en este sistema. La interfaz solo enseña lo que funciona de verdad.
pub fn capacidades() -> Value {
    let office = ["word", "excel", "powerpoint"].map(|p| hay_office(p) || libreoffice().is_some());
    json!({
        "sistema": std::env::consts::OS,
        "word": hay_word(),
        "word_inverso": word_abre_pdf(),
        // En Windows las herramientas se enseñan siempre: basta con instalar Office o LibreOffice.
        "word_pdf": office[0] || cfg!(windows), "excel_pdf": office[1] || cfg!(windows), "ppt_pdf": office[2] || cfg!(windows),
        "html_pdf": navegador().is_some(),
        "ocr": crate::ocr::disponible(),
        "escaner": cfg!(windows),
        "recibir_fotos": !cfg!(any(target_os = "android", target_os = "ios")),
        "almacen": cfg!(windows),
    })
}

/// Una aplicación en su caja de arena no puede lanzar los programas del equipo aunque los vea.
fn encerrada() -> bool {
    cfg!(any(target_os = "android", target_os = "ios")) || std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}

/// Primer programa que exista: rutas completas o nombres que se buscan en el PATH.
fn localizar(l: &[&str]) -> Option<PathBuf> {
    if encerrada() {
        return None;
    }
    let en_path = |n: &str| std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(n)).find(|p| p.is_file());
    l.iter().find_map(|x| if x.contains(['/', '\\']) { Some(PathBuf::from(x)).filter(|p| p.is_file()) } else { en_path(x) })
}

#[cfg(windows)]
fn libreoffice() -> Option<PathBuf> {
    localizar(&["C:\\Program Files\\LibreOffice\\program\\soffice.exe", "C:\\Program Files (x86)\\LibreOffice\\program\\soffice.exe"])
}
#[cfg(not(windows))]
fn libreoffice() -> Option<PathBuf> {
    localizar(&["/Applications/LibreOffice.app/Contents/MacOS/soffice", "soffice", "libreoffice"])
}

#[cfg(windows)]
fn navegador() -> Option<PathBuf> {
    localizar(&[
        "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    ])
}
#[cfg(not(windows))]
fn navegador() -> Option<PathBuf> {
    localizar(&[
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge", "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "google-chrome-stable", "google-chrome", "chromium", "chromium-browser", "microsoft-edge-stable", "microsoft-edge",
    ])
}

/// Programa auxiliar sin ventana de consola.
fn oculto(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, win::SIN_VENTANA);
    c
}

/// Dirección `file:` de una ruta del disco.
pub fn url_de(r: &Path) -> String {
    let t = r.to_string_lossy().replace("\\\\?\\", "").replace('\\', "/");
    let t = t.replace('%', "%25").replace('#', "%23").replace('?', "%3F").replace(' ', "%20");
    format!("file:///{}", t.trim_start_matches('/'))
}

fn hay_office(prog: &str) -> bool {
    #[cfg(windows)]
    return win::instalado(prog);
    #[cfg(not(windows))]
    {
        let _ = prog;
        false
    }
}

pub fn hay_word() -> bool {
    hay_office("word")
}

/// Para abrir un PDF con Word hay que callar antes un aviso en el Registro, y la versión de la tienda
/// escribe en un Registro aparte que Word no ve: ahí convierte siempre el propio programa.
pub fn word_abre_pdf() -> bool {
    #[cfg(windows)]
    return hay_word() && !win::empaquetada();
    #[cfg(not(windows))]
    false
}

/// `modo`: «pdf», o «docx» para abrir un PDF con Word y guardarlo editable.
pub fn office(prog: &str, modo: &str, entrada: &Path, salida: &Path) -> Result<()> {
    // Se trabaja sobre una copia: evita bloqueos, rutas largas y archivos a medio sincronizar.
    let t = Temporal::nueva()?;
    let ext = entrada.extension().unwrap_or_default().to_string_lossy().into_owned();
    let copia = t.0.join(format!("entrada.{ext}"));
    std::fs::copy(entrada, &copia).with_context(|| format!("No se puede leer {}", entrada.display()))?;
    let res = t.0.join(format!("salida.{modo}"));
    if hay_office(prog) {
        #[cfg(windows)]
        {
            let g = match prog {
                "word" => win::WORD,
                "excel" => win::EXCEL,
                _ => win::POWERPOINT,
            };
            win::powershell(g, &[("LP_ENTRADA", &copia.to_string_lossy()), ("LP_SALIDA", &res.to_string_lossy()), ("LP_MODO", modo)], 240)
                .map_err(|e| if modo == "docx" { e } else { anyhow!("{}", explica(&e.to_string())) })?;
        }
    } else if let (Some(lo), "pdf") = (libreoffice(), modo) {
        let perfil = format!("-env:UserInstallation={}", url_de(&t.0.join("perfil")));
        let s = oculto(&lo).arg(perfil).args(["--headless", "--convert-to", "pdf", "--outdir"]).arg(&t.0).arg(&copia).output()?;
        if !s.status.success() {
            bail!("LibreOffice no ha podido convertir el archivo");
        }
        std::fs::rename(t.0.join("entrada.pdf"), &res)?;
    } else {
        bail!("Hace falta Microsoft Office o LibreOffice para esta conversión");
    }
    if !res.exists() {
        bail!("Office no ha generado el archivo");
    }
    std::fs::copy(&res, salida)?;
    Ok(())
}

#[cfg(windows)]
fn explica(e: &str) -> String {
    let m = e.to_lowercase();
    if m.contains("contraseña") || m.contains("password") {
        "El archivo está protegido con contraseña: quítasela antes en Office".into()
    } else {
        format!("Office no ha podido convertirlo: {e}")
    }
}

/// Edge o Chrome sin ventana, con un perfil temporal propio.
pub struct Navegador {
    hijo: Child,
    ws: WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    n: u64,
    _perfil: Temporal,
}

impl Navegador {
    pub fn abrir() -> Result<Navegador> {
        let exe = navegador().context("Hace falta Microsoft Edge, Google Chrome o Chromium para convertir HTML")?;
        let perfil = Temporal::nueva()?;
        let mut hijo = oculto(&exe)
            .arg(format!("--user-data-dir={}", perfil.0.display()))
            .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--hide-scrollbars", "about:blank"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        match Self::conectar(&perfil.0) {
            Ok(ws) => {
                let mut n = Navegador { hijo, ws, n: 0, _perfil: perfil };
                n.orden("Page.enable", json!({}))?;
                n.orden("Network.enable", json!({}))?;
                Ok(n)
            }
            Err(e) => {
                let _ = hijo.kill();
                Err(e)
            }
        }
    }
    fn conectar(perfil: &Path) -> Result<WebSocket<MaybeTlsStream<std::net::TcpStream>>> {
        let fin = Instant::now() + Duration::from_secs(30);
        loop {
            if Instant::now() > fin {
                bail!("El navegador no responde");
            }
            std::thread::sleep(Duration::from_millis(100));
            let Ok(t) = std::fs::read_to_string(perfil.join("DevToolsActivePort")) else { continue };
            let Some(puerto) = t.lines().next().and_then(|l| l.trim().parse::<u16>().ok()) else { continue };
            let Ok(mut r) = ureq::get(format!("http://127.0.0.1:{puerto}/json/list")).call() else { continue };
            let l: Value = r.body_mut().read_json()?;
            let Some(u) = l.as_array().and_then(|a| a.iter().find(|x| x["type"] == "page")).and_then(|x| x["webSocketDebuggerUrl"].as_str()) else { continue };
            let cfg = tungstenite::protocol::WebSocketConfig::default().max_message_size(None).max_frame_size(None);
            let (ws, _) = tungstenite::client::connect_with_config(u, Some(cfg), 3)?;
            if let MaybeTlsStream::Plain(s) = ws.get_ref() {
                s.set_read_timeout(Some(Duration::from_secs(90)))?;
            }
            return Ok(ws);
        }
    }
    fn leer(&mut self) -> Result<Value> {
        loop {
            match self.ws.read().map_err(|_| anyhow!("El navegador ha tardado demasiado en responder"))? {
                Message::Text(t) => return Ok(serde_json::from_str(t.as_str())?),
                Message::Close(_) => bail!("El navegador se ha cerrado"),
                _ => {}
            }
        }
    }
    fn orden(&mut self, metodo: &str, p: Value) -> Result<Value> {
        self.n += 1;
        let id = self.n;
        self.ws.send(Message::text(json!({"id": id, "method": metodo, "params": p}).to_string()))?;
        loop {
            let m = self.leer()?;
            if m["id"] == id {
                if let Some(e) = m["error"]["message"].as_str() {
                    bail!("El navegador ha fallado: {e}");
                }
                return Ok(m["result"].clone());
            }
        }
    }
    /// Carga la página y devuelve su alto en píxeles.
    pub fn ir(&mut self, url: &str, ancho: u32) -> Result<f32> {
        self.orden("Emulation.setDeviceMetricsOverride", json!({"width": ancho, "height": 900, "deviceScaleFactor": 1, "mobile": false}))?;
        self.orden("Emulation.setEmulatedMedia", json!({"media": "screen"}))?;
        let r = self.orden("Page.navigate", json!({"url": url}))?;
        if let Some(e) = r["errorText"].as_str() {
            bail!("No se puede abrir {url} ({e})");
        }
        // Espera a la carga, recorre la página para activar las imágenes diferidas y deja asentar las fuentes.
        let js = r#"new Promise(async ok => {
            const e = t => new Promise(r => setTimeout(r, t));
            for (let i = 0; i < 300 && document.readyState !== 'complete'; i++) await e(100);
            const h = () => Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0);
            for (let y = 0, n = 0; y < h() && n < 80; y += 900, n++) { scrollTo(0, y); await e(40); }
            scrollTo(0, 0);
            await Promise.race([document.fonts.ready, e(3000)]);
            await Promise.race([Promise.all([...document.images].filter(i => !i.complete).map(i => new Promise(r => { i.onload = i.onerror = r; }))), e(8000)]);
            await e(200); ok(h());
        })"#;
        let r = self.orden("Runtime.evaluate", json!({"expression": js, "awaitPromise": true, "returnByValue": true}))?;
        Ok(r["result"]["value"].as_f64().unwrap_or(1100.0) as f32)
    }
    pub fn imprimir(&mut self, w: f32, h: f32, margen: f32, horizontal: bool) -> Result<Vec<u8>> {
        let r = self.orden("Page.printToPDF", json!({
            "paperWidth": w, "paperHeight": h, "marginTop": margen, "marginBottom": margen, "marginLeft": margen, "marginRight": margen,
            "landscape": horizontal, "printBackground": true, "preferCSSPageSize": false,
        }))?;
        Ok(base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().context("El navegador no ha devuelto el PDF")?)?)
    }
}

impl Drop for Navegador {
    fn drop(&mut self) {
        let _ = self.ws.send(Message::text(r#"{"id":0,"method":"Browser.close"}"#));
        for _ in 0..30 {
            if matches!(self.hijo.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

#[cfg(not(windows))]
pub fn cuadro_error(texto: &str) {
    eprintln!("{texto}");
}

/// Borra las carpetas temporales de ejecuciones que se cortaron: pueden contener copias sin contraseña.
pub fn limpiar_temporales() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = n.strip_prefix("pdflamingo-").and_then(|r| r.split('-').next()?.parse::<u32>().ok()) else { continue };
        if !vivo(pid) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(windows)]
use win::vivo;
/// En el móvil solo hay un proceso de la aplicación; en los demás se pregunta al sistema.
#[cfg(not(windows))]
fn vivo(pid: u32) -> bool {
    if encerrada() {
        return pid == std::process::id();
    }
    // La señal 0 no hace nada: solo comprueba si el proceso existe.
    unsafe { libc::kill(pid as i32, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}
