//! Puente entre la interfaz y el motor. Cada orden es una función pequeña que delega en `motor`.
use motor::comun::{Op, Temporal};
use motor::{apuntes, firma, formularios, movil::Captura, ocr, seguridad, vista, Resultado};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Manager, State};

type Res<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Ejecuta trabajo pesado fuera del hilo de la interfaz. Un fallo interno se convierte en mensaje.
async fn aparte<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)))
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|_| Err(anyhow::anyhow!("Error interno al procesar el archivo. Prueba antes con Reparar PDF")))
        .map_err(err)
}

/// Carpeta de salida: la elegida o, si no hay, la del primer archivo (Descargas si no existe).
#[cfg(desktop)]
fn carpeta(app: &AppHandle, salida: Option<String>, archivos: &[PathBuf]) -> PathBuf {
    if let Some(s) = salida.filter(|s| !s.is_empty()) {
        return s.into();
    }
    let temporal = std::env::temp_dir();
    archivos
        .first()
        .and_then(|a| a.parent())
        .filter(|p| p.is_dir() && !p.starts_with(&temporal) && se_puede_escribir(p))
        .map(Path::to_path_buf)
        .or_else(|| app.path().download_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// En una caja de arena se puede leer un archivo sin tener permiso para escribir a su lado.
#[cfg(desktop)]
fn se_puede_escribir(p: &Path) -> bool {
    let f = p.join(format!(".pdflamingo-{:016x}", rand_u64()));
    let ok = std::fs::File::create(&f).is_ok();
    let _ = std::fs::remove_file(&f);
    ok
}
#[cfg(desktop)]
fn rand_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// En el móvil el sistema entrega copias: en iOS el resultado va a la carpeta de la aplicación, visible en Archivos;
/// en Android se prepara aquí y la actividad lo copia después a Descargas.
#[cfg(mobile)]
fn carpeta(app: &AppHandle, _salida: Option<String>, _archivos: &[PathBuf]) -> PathBuf {
    let p = if cfg!(target_os = "ios") { app.path().document_dir() } else { app.path().app_cache_dir().map(|d| d.join("salida")) };
    let p = p.unwrap_or_else(|_| std::env::temp_dir());
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Archivos que el usuario elige en el móvil: llegan por trozos y se guardan con su nombre.
fn carpeta_entrada(app: &AppHandle) -> PathBuf {
    app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir()).join("entrada")
}

#[tauri::command]
fn importar_abrir(app: AppHandle, nombre: String, publico: Option<bool>) -> Res<PathBuf> {
    let limpio: String = nombre.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let limpio = limpio.trim().trim_start_matches('.');
    if publico == Some(true) {
        // Un adjunto que se guarda va donde los resultados, sin pisar otro con el mismo nombre.
        let d = carpeta(&app, None, &[]);
        return Ok(motor::comun::libre(&d, limpio));
    }
    let base = carpeta_entrada(&app);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    for n in 1.. {
        let d = base.join(n.to_string());
        if std::fs::create_dir(&d).is_ok() {
            let f = d.join(if limpio.is_empty() { "archivo" } else { limpio });
            return std::fs::File::create(&f).map(|_| f).map_err(|e| e.to_string());
        }
    }
    unreachable!()
}

#[tauri::command]
async fn importar_trozo(app: AppHandle, ruta: PathBuf, datos: String) -> Res<()> {
    use std::io::Write;
    if ruta.components().any(|c| c == std::path::Component::ParentDir) || !ruta.starts_with(carpeta_entrada(&app)) {
        return Err("Destino no válido".into());
    }
    let b = motor::de_base64(&datos).map_err(err)?;
    std::fs::OpenOptions::new().append(true).open(&ruta).and_then(|mut f| f.write_all(&b)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn ejecutar(app: AppHandle, id: String, archivos: Vec<PathBuf>, opciones: Value, salida: Option<String>, avance: Channel<Value>) -> Res<Resultado> {
    // El editor trabaja sobre una copia temporal: la carpeta la marca el PDF original.
    let referencia = match opciones["origen"].as_str() {
        Some(o) => vec![PathBuf::from(o)],
        None => archivos.clone(),
    };
    let dir = carpeta(&app, salida, &referencia);
    aparte(move || motor::ejecutar(&id, &archivos, &opciones, &dir, &|f, t| drop(avance.send(json!({"f": f, "t": t}))))).await
}

#[tauri::command]
async fn ejecutar_flujo(app: AppHandle, pasos: Vec<Value>, archivos: Vec<PathBuf>, salida: Option<String>, avance: Channel<Value>) -> Res<Resultado> {
    let dir = carpeta(&app, salida, &archivos);
    aparte(move || motor::ejecutar_flujo(&pasos, &archivos, &dir, &|f, t| drop(avance.send(json!({"f": f, "t": t}))))).await
}

/// Tamaño visible de cada página, en puntos.
#[tauri::command]
async fn info_pdf(ruta: PathBuf, clave: Option<String>) -> Res<Value> {
    aparte(move || {
        vista::con_documento(&ruta, clave.as_deref(), |d| {
            let p: Vec<Value> = d.pages().iter().map(|p| json!({"w": p.width().value, "h": p.height().value})).collect();
            Ok(json!({"paginas": p, "titulo": motor::comun::nombre(&ruta)}))
        })
    })
    .await
}

#[tauri::command]
async fn pagina(ruta: PathBuf, n: u32, ppp: f32, clave: Option<String>) -> Res<Response> {
    aparte(move || {
        let im = vista::con_documento(&ruta, clave.as_deref(), |d| {
            let p = d.pages().get((n as i32 - 1) as _).map_err(|e| anyhow::anyhow!("{e}"))?;
            vista::pintar(&p, ppp.clamp(10.0, 400.0))
        })?;
        Ok(Response::new(motor::a_jpeg(&im, 88)?))
    })
    .await
}

/// Resultado real de una herramienta, dibujado sin guardar nada junto al original.
#[tauri::command]
async fn previa(id: String, rutas: Vec<PathBuf>, opciones: Value, n: u32, ppp: f32) -> Res<Response> {
    aparte(move || {
        let t = Temporal::nueva()?;
        let r = motor::ejecutar(&id, &rutas, &opciones, &t.0, &|_, _| {})?;
        let _g = vista::cerrojo();
        let d = vista::abrir(&r.archivos[0], opciones["clave"].as_str())?;
        // El resultado puede tener menos páginas que el original (varias por hoja).
        let n = (n as i32 - 1).clamp(0, (d.pages().len() as i32 - 1).max(0));
        let p = d.pages().get(n as _).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Response::new(motor::a_jpeg(&vista::pintar(&p, ppp.clamp(10.0, 200.0))?, 85)?))
    })
    .await
}

/// Carpeta del último resultado provisional. Se borra al pedir otro o al salir.
#[derive(Default)]
struct Provisional(Mutex<Option<Temporal>>);

#[tauri::command]
async fn previa_pdf(app: AppHandle, id: String, rutas: Vec<PathBuf>, opciones: Value) -> Res<PathBuf> {
    let (t, r) = aparte(move || {
        let t = Temporal::nueva()?;
        let r = motor::ejecutar(&id, &rutas, &opciones, &t.0, &|_, _| {})?;
        Ok((t, r))
    })
    .await?;
    *app.state::<Provisional>().0.lock().unwrap() = Some(t);
    r.archivos.into_iter().next().ok_or_else(|| "Sin resultado".into())
}

/// Carpeta de trabajo del editor. Dura mientras haya un documento abierto en él.
#[derive(Default)]
struct Taller(Mutex<Option<Temporal>>);

fn carpeta_taller(app: &AppHandle) -> Res<PathBuf> {
    app.state::<Taller>().0.lock().unwrap().as_ref().map(|t| t.0.clone()).ok_or_else(|| "Vuelve a abrir el documento en el editor".into())
}

#[tauri::command]
async fn taller_abrir(app: AppHandle, ruta: PathBuf, clave: Option<String>) -> Res<Value> {
    let (t, v) = aparte(move || {
        let t = Temporal::nueva()?;
        let v = apuntes::taller_abrir(&ruta, clave.as_deref(), &t.0)?;
        Ok((t, v))
    })
    .await?;
    *app.state::<Taller>().0.lock().unwrap() = Some(t);
    Ok(v)
}

#[tauri::command]
async fn taller_paginas(app: AppHandle, base: PathBuf, accion: String, n: u32, plantilla: String) -> Res<PathBuf> {
    let dir = carpeta_taller(&app)?;
    aparte(move || apuntes::taller_paginas(&base, &dir, &accion, n, &plantilla)).await
}

/// `texto` vacío de verdad (null) elimina la anotación.
#[tauri::command]
async fn taller_anotacion(app: AppHandle, base: PathBuf, id: String, texto: Option<String>) -> Res<PathBuf> {
    let dir = carpeta_taller(&app)?;
    aparte(move || apuntes::taller_anotacion(&base, &dir, &id, texto.as_deref())).await
}

/// Guarda una grabación en la carpeta de trabajo. El audio llega en bruto y el nombre en la cabecera.
#[tauri::command]
fn taller_grabacion(app: AppHandle, peticion: tauri::ipc::Request) -> Res<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(b) = peticion.body() else { return Err("Grabación no válida".into()) };
    let ext = peticion.headers().get("ext").and_then(|x| x.to_str().ok()).unwrap_or("");
    if !["m4a", "webm", "wav"].contains(&ext) {
        return Err("Formato de audio no válido".into());
    }
    let dir = carpeta_taller(&app)?;
    for n in 1.. {
        let d = dir.join(format!("grabacion{n}"));
        if std::fs::create_dir(&d).is_ok() {
            let f = d.join(format!("Grabación {n}.{ext}"));
            return std::fs::write(&f, b).map(|_| f).map_err(|e| e.to_string());
        }
    }
    unreachable!()
}

/// Audio del disco, para oírlo en el editor.
#[tauri::command]
async fn leer_audio(ruta: PathBuf) -> Res<Response> {
    if !apuntes::es_audio(&motor::comun::nombre(&ruta)) {
        return Err("Ese archivo no es un audio".into());
    }
    aparte(move || Ok(Response::new(std::fs::read(&ruta)?))).await
}

#[tauri::command]
async fn anotaciones(ruta: PathBuf, clave: Option<String>) -> Res<Vec<Value>> {
    aparte(move || apuntes::anotaciones(&ruta, clave.as_deref())).await
}

#[tauri::command]
async fn indice_leer(ruta: PathBuf, clave: Option<String>) -> Res<Vec<Value>> {
    aparte(move || apuntes::indice_de(&ruta, clave.as_deref())).await
}

#[tauri::command]
async fn indice_detectar(ruta: PathBuf, clave: Option<String>) -> Res<Vec<Value>> {
    aparte(move || apuntes::detectar_titulos(&ruta, clave.as_deref())).await
}

/// Archivo incrustado en el PDF: sus bytes o, con `destino`, una copia en el disco.
#[tauri::command]
async fn adjunto(ruta: PathBuf, clave: Option<String>, id: String, destino: Option<PathBuf>) -> Res<Response> {
    aparte(move || {
        let (_, b) = apuntes::adjunto(&ruta, clave.as_deref(), &id)?;
        Ok(Response::new(match destino {
            Some(d) => std::fs::write(d, b).map(|_| vec![])?,
            None => b,
        }))
    })
    .await
}

/// LaTeX → MathML.
#[tauri::command]
fn formula(tex: String) -> Res<String> {
    apuntes::formula(&tex).map_err(err)
}

/// Entrega una dirección o un archivo al programa que el sistema tenga asociado.
fn abrir_fuera(app: &AppHandle, que: &str, web: bool) -> Res<()> {
    #[cfg(windows)]
    {
        let _ = (app, web);
        motor::sistema::abrir(que).map_err(err)
    }
    #[cfg(not(windows))]
    {
        use tauri_plugin_opener::OpenerExt;
        let o = app.opener();
        if web { o.open_url(que, None::<&str>) } else { o.open_path(que, None::<&str>) }.map_err(|e| format!("No se puede abrir {que}: {e}"))
    }
}

#[tauri::command]
fn abrir_web(app: AppHandle, url: String) -> Res<()> {
    abrir_fuera(&app, &apuntes::url_limpia(&url).map_err(err)?, true)
}

#[tauri::command]
async fn palabras(ruta: PathBuf, n: u32, clave: Option<String>) -> Res<Vec<vista::Palabra>> {
    aparte(move || {
        vista::con_documento(&ruta, clave.as_deref(), |d| {
            let p = d.pages().get((n as i32 - 1) as _).map_err(|e| anyhow::anyhow!("{e}"))?;
            Ok(vista::palabras(&p))
        })
    })
    .await
}

#[tauri::command]
async fn detectar_datos(ruta: PathBuf, opciones: Value) -> Res<Vec<Value>> {
    aparte(move || seguridad::detectar(&ruta, Op(&opciones))).await
}

#[tauri::command]
async fn diferencias(a: PathBuf, b: PathBuf, opciones: Value) -> Res<Value> {
    aparte(move || seguridad::diferencias(&a, &b, Op(&opciones))).await
}

#[tauri::command]
async fn campos_leer(ruta: PathBuf, clave: Option<String>) -> Res<Vec<Value>> {
    aparte(move || formularios::leer(&ruta, clave.as_deref())).await
}

#[tauri::command]
async fn campos_detectar(ruta: PathBuf, clave: Option<String>) -> Res<Vec<Value>> {
    aparte(move || formularios::detectar(&ruta, clave.as_deref())).await
}

#[tauri::command]
async fn certificados() -> Res<Vec<Value>> {
    aparte(firma::certificados).await
}

#[tauri::command]
async fn firmas(ruta: PathBuf) -> Res<Vec<Value>> {
    aparte(move || firma::validar(&ruta)).await
}

#[tauri::command]
async fn entorno() -> Res<Value> {
    aparte(|| {
        Ok(json!({
            "idiomas": ocr::idiomas().unwrap_or_default().into_iter().map(|(v, t)| json!({"valor": v, "texto": t})).collect::<Vec<_>>(),
            "puede": motor::sistema::capacidades(),
        }))
    })
    .await
}

/// Imagen del disco como `data:` para la vista previa y los elementos del editor.
#[tauri::command]
async fn leer_imagen(ruta: PathBuf, max: Option<u32>) -> Res<String> {
    aparte(move || motor::imagen_data(&ruta, max.unwrap_or(2000))).await
}

#[derive(Default)]
struct Movil(Mutex<Option<Captura>>);

fn carpeta_escaneos(app: &AppHandle) -> PathBuf {
    app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir()).join("escaneos")
}

#[tauri::command]
fn movil_iniciar(app: AppHandle, m: State<Movil>) -> Res<Value> {
    let c = Captura::iniciar(carpeta_escaneos(&app)).map_err(err)?;
    let d = c.datos().map_err(err)?;
    *m.0.lock().unwrap() = Some(c);
    Ok(d)
}

#[tauri::command]
fn movil_recibidas(m: State<Movil>) -> Vec<PathBuf> {
    m.0.lock().unwrap().as_ref().map(|c| c.recibidas()).unwrap_or_default()
}

#[tauri::command]
fn movil_parar(m: State<Movil>) {
    m.0.lock().unwrap().take();
}

#[tauri::command]
async fn escanear(app: AppHandle) -> Res<PathBuf> {
    let d = carpeta_escaneos(&app);
    aparte(move || motor::a_pdf::escanear(&d)).await
}

/// Borra las capturas ya usadas: pueden contener documentos personales.
#[tauri::command]
fn borrar_escaneos(app: AppHandle) {
    let _ = std::fs::remove_dir_all(carpeta_escaneos(&app));
}

/// Abre un resultado con su programa, o lo señala en su carpeta.
#[tauri::command]
fn abrir(app: AppHandle, ruta: PathBuf, carpeta: bool) -> Res<()> {
    let ruta = std::fs::canonicalize(&ruta).map_err(|_| "El archivo ya no existe".to_string())?;
    let t = ruta.to_string_lossy().replace("\\\\?\\", "");
    let ext = motor::a_pdf::extension(&ruta);
    // Nada que pueda ejecutar código: un PDF ajeno podría enlazarlo.
    const SEGURAS: [&str; 36] = [
        "pdf", "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "docx", "doc", "odt", "rtf", "xlsx", "xls", "ods", "csv", "pptx", "ppt", "ppsx", "odp", "md", "txt", "epub",
        "mp3", "m4a", "aac", "wav", "ogg", "oga", "opus", "flac", "wma", "mp4", "mkv", "mov",
    ];
    if !carpeta && !SEGURAS.contains(&ext.as_str()) {
        return Err("Ese tipo de archivo no se abre desde aquí".into());
    }
    if !carpeta {
        return abrir_fuera(&app, &t, false);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{t}\"")).spawn().map(drop).map_err(|e| e.to_string())
    }
    #[cfg(all(desktop, not(windows)))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().reveal_item_in_dir(&t).map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    Err("En este dispositivo, busca el archivo con la aplicación Archivos".into())
}

fn archivo_ajustes(app: &AppHandle) -> Res<PathBuf> {
    let d = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d.join("ajustes.json"))
}

#[tauri::command]
fn ajustes_leer(app: AppHandle) -> Res<Value> {
    Ok(std::fs::read_to_string(archivo_ajustes(&app)?).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({})))
}

#[tauri::command]
fn ajustes_guardar(app: AppHandle, ajustes: Value) -> Res<()> {
    // Se escribe aparte y se renombra: un corte a medias no estropea los ajustes.
    let f = archivo_ajustes(&app)?;
    let t = f.with_extension("tmp");
    std::fs::write(&t, serde_json::to_vec_pretty(&ajustes).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&t, &f).map_err(|e| e.to_string())
}

/// Archivos que el sistema pide abrir: «Abrir con» en Windows y Linux, o un aviso en macOS e iOS.
#[derive(Default)]
struct Pedidos(Mutex<Vec<PathBuf>>);

#[tauri::command]
fn argumentos(p: State<Pedidos>) -> Vec<PathBuf> {
    std::mem::take(&mut *p.0.lock().unwrap())
}

/// Fuentes incluidas en el programa, para que la pantalla enseñe la misma letra que se guarda en el PDF.
fn servir_fuente(p: tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    let r = tauri::http::Response::builder().header("Access-Control-Allow-Origin", "*");
    match motor::dibujo::leer_fuente(p.uri().path().trim_start_matches('/')) {
        Some(b) => r.header("Content-Type", "font/ttf").header("Cache-Control", "max-age=86400").body(b),
        None => r.status(404).body(Vec::new()),
    }
    .unwrap_or_default()
}

/// Al arrancar se borra lo que dejó la sesión anterior: pueden ser documentos personales.
fn preparar(app: &AppHandle) {
    #[cfg(target_os = "android")]
    if let Ok(d) = app.path().app_cache_dir() {
        let _ = std::fs::create_dir_all(&d);
        // Android no tiene una carpeta temporal común en la que se pueda escribir.
        std::env::set_var("TMPDIR", &d);
        let _ = std::fs::remove_dir_all(d.join("salida"));
    }
    let _ = std::fs::remove_dir_all(carpeta_entrada(app));
    std::thread::spawn(motor::sistema::limpiar_temporales);
    borrar_escaneos(app.clone());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn iniciar() {
    // Sin consola, un fallo al arrancar cerraría el programa sin explicación.
    let antes = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        antes(i);
        if cfg!(desktop) && std::thread::current().name() == Some("main") {
            let pista = if cfg!(windows) { " Si se repite, comprueba que Microsoft Edge WebView2 está instalado." } else { "" };
            motor::sistema::cuadro_error(&format!("{} no puede continuar. Cierra las demás ventanas del programa y vuelve a abrirlo.{pista}\n\n{i}", motor::NOMBRE));
        }
    }));
    let pedidos: Vec<PathBuf> = if cfg!(desktop) { std::env::args().skip(1).map(PathBuf::from).filter(|p| p.is_file()).collect() } else { Vec::new() };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("fuente", |_, p| servir_fuente(p))
        .manage(Movil::default())
        .manage(Provisional::default())
        .manage(Taller::default())
        .manage(Pedidos(Mutex::new(pedidos)))
        .setup(|app| Ok(preparar(app.handle())))
        .invoke_handler(tauri::generate_handler![
            ejecutar, ejecutar_flujo, info_pdf, pagina, previa, previa_pdf, taller_abrir, taller_paginas, taller_anotacion, taller_grabacion, leer_audio, anotaciones, indice_leer, indice_detectar, adjunto, formula, abrir_web, palabras, detectar_datos, diferencias, campos_leer, campos_detectar, certificados, firmas, entorno,
            leer_imagen, movil_iniciar, movil_recibidas, movil_parar, escanear, borrar_escaneos, abrir, ajustes_leer, ajustes_guardar, argumentos, importar_abrir, importar_trozo
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar PDFlamingo")
        .run(|app, e| match e {
            tauri::RunEvent::Exit => {
                app.state::<Provisional>().0.lock().unwrap().take();
                app.state::<Taller>().0.lock().unwrap().take();
                borrar_escaneos(app.clone());
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            tauri::RunEvent::Opened { urls } => {
                use tauri::Emitter;
                app.state::<Pedidos>().0.lock().unwrap().extend(urls.iter().filter_map(|u| u.to_file_path().ok()));
                let _ = app.emit("abrir-archivos", ());
            }
            _ => {}
        });
}
