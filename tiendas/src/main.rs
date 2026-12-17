//! Prepara la aplicación para cada tienda a partir de `datos.toml`, `fichas.toml` y las plantillas.
mod iconos;
mod licencias;
mod msix;
mod textos;

use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Carpeta del proyecto.
pub fn raiz() -> PathBuf {
    // Se mira al ejecutar, no al compilar: la carpeta del proyecto puede cambiar de sitio.
    let d = env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").into());
    Path::new(&d).parent().unwrap().to_path_buf()
}
pub fn salida(s: &str) -> PathBuf {
    raiz().join("tiendas/salida").join(s)
}
pub fn escribir(p: &Path, b: impl AsRef<[u8]>) -> Result<()> {
    fs::create_dir_all(p.parent().unwrap())?;
    // Solo se toca lo que cambia: así no se vuelve a compilar todo.
    if fs::read(p).ok().as_deref() != Some(b.as_ref()) {
        fs::write(p, b).with_context(|| format!("No se puede escribir {}", p.display()))?;
    }
    Ok(())
}

pub struct Datos {
    t: toml::Table,
    pub fichas: toml::Table,
}
impl Datos {
    fn leer() -> Result<Self> {
        let l = |f: &str| -> Result<toml::Table> { Ok(fs::read_to_string(raiz().join("tiendas").join(f))?.parse().with_context(|| format!("{f} tiene un error de escritura"))?) };
        let d = Datos { t: l("datos.toml")?, fichas: l("fichas.toml")? };
        let id = d.de("identificador");
        ensure!(id.split('.').count() >= 2 && id.split('.').all(|p| p.starts_with(|c: char| c.is_ascii_lowercase()) && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())), "El identificador «{id}» no vale en todas las tiendas: usa palabras en minúsculas, sin tildes ni guiones, separadas por puntos");
        ensure!(!d.de("nombre").is_empty(), "Falta el nombre en datos.toml");
        Ok(d)
    }
    /// Un dato, por ejemplo `microsoft.identidad`. Vacío si no está.
    pub fn de(&self, k: &str) -> String {
        let (tabla, k) = match k.split_once('.') {
            Some((s, k)) => (self.t.get(s).and_then(|v| v.as_table()), k),
            None => (Some(&self.t), k),
        };
        tabla.and_then(|t| t.get(k)).and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
    }
    /// El dato o, mientras no se rellene, uno provisional que permite construir y probar.
    fn o(&self, k: &str, provisional: &str) -> String {
        Some(self.de(k)).filter(|s| !s.is_empty()).unwrap_or_else(|| provisional.into())
    }
    pub fn ficha(&self, tienda: &str, k: &str) -> String {
        let v = if tienda.is_empty() { self.fichas.get(k) } else { self.fichas.get(tienda).and_then(|t| t.get(k)) };
        self.poner(v.and_then(|v| v.as_str()).unwrap_or("").trim())
    }
    /// Cambia {NOMBRE} y compañía en un texto para personas.
    pub fn poner(&self, t: &str) -> String {
        let f = self.de("fecha");
        let fecha = match f.split('-').map(|x| x.parse::<usize>().unwrap_or(0)).collect::<Vec<_>>()[..] {
            [a, m @ 1..=12, d] => format!("{d} de {} de {a}", ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"][m - 1]),
            _ => f,
        };
        t.replace("{NOMBRE}", &self.de("nombre")).replace("{EDITOR}", &self.o("editor", "(pendiente)")).replace("{CORREO}", &self.o("correo", "(pendiente)")).replace("{FECHA}", &fecha).replace("{SNAP}", &self.de("snap.nombre"))
    }
    /// Rellena una plantilla de configuración. `xml` escapa los valores.
    fn plantilla(&self, t: &str, xml: bool, extra: &[(&str, String)]) -> Result<String> {
        let id = self.de("identificador");
        let contacto: Vec<String> = [("contact", self.de("correo")), ("website", self.de("web"))].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}: {v}")).collect();
        let sangrar = |t: &str| t.lines().map(|l| if l.is_empty() { l.into() } else { format!("  {l}") }).collect::<Vec<_>>().join("\n");
        let mut v = vec![
            ("NOMBRE", self.de("nombre")),
            ("ID", id.clone()),
            ("CARPETA", self.de("nombre")),
            ("VERSION", env!("CARGO_PKG_VERSION").into()),
            ("FECHA", self.de("fecha")),
            ("EDITOR", self.o("editor", "Pendiente")),
            ("ID_EDITOR", id.rsplit_once('.').unwrap().0.into()),
            ("RESUMEN", self.ficha("", "resumen")),
            ("PRESENTACION", self.ficha("", "presentacion")),
            ("LICENCIA", "LicenseRef-proprietary".into()),
            ("LICENCIA_SNAP", "Proprietary".into()),
            ("CONTACTO_SNAP", contacto.join("\n")),
            ("DESCRIPCION_SNAP", sangrar(&textos::descripcion(self, "snap"))),
            ("SNAP_NOMBRE", self.de("snap.nombre")),
            ("EQUIPO", self.o("apple.equipo", "EQUIPO0000")),
            ("MS_IDENTIDAD", self.o("microsoft.identidad", "Provisional.LectorPDF")),
            ("MS_PUBLICADOR", self.o("microsoft.publicador", "CN=Provisional")),
            ("MS_NOMBRE_PUBLICADOR", self.o("microsoft.nombre_publicador", "Provisional")),
        ];
        v.extend(extra.iter().cloned());
        let mut r = t.to_string();
        for (k, x) in v {
            let x = if xml { x.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") } else { x };
            r = r.replace(&format!("{{{{{k}}}}}"), &x);
        }
        if let Some(p) = r.find("{{") {
            bail!("Plantilla con un hueco sin rellenar: {}", r[p..].chars().take(30).collect::<String>());
        }
        Ok(r)
    }
    pub fn de_plantilla(&self, origen: &str, destino: &Path, extra: &[(&str, String)]) -> Result<()> {
        let o = raiz().join("tiendas/plantillas").join(origen);
        let xml = matches!(o.extension().and_then(|e| e.to_str()), Some("xml" | "plist" | "xcprivacy"));
        escribir(destino, self.plantilla(&fs::read_to_string(&o).with_context(|| o.display().to_string())?, xml, extra)?)
    }
}

fn archivos(d: &Path, f: &mut dyn FnMut(&Path) -> Result<()>) -> Result<()> {
    for e in fs::read_dir(d)? {
        let p = e?.path();
        if p.is_dir() { archivos(&p, f)? } else { f(&p)? }
    }
    Ok(())
}

fn configurar(d: &Datos) -> Result<()> {
    let app = raiz().join("app");
    let p = app.join("tauri.conf.json");
    let mut c: Value = serde_json::from_str(&fs::read_to_string(&p)?)?;
    let (nombre, id) = (d.de("nombre"), d.de("identificador"));
    let anterior = c["identifier"].as_str().unwrap_or("").to_string();
    c["productName"] = json!(nombre);
    c["identifier"] = json!(id);
    c["version"] = json!(env!("CARGO_PKG_VERSION"));
    c["app"]["windows"][0]["title"] = json!(nombre);
    let b = &mut c["bundle"];
    b["publisher"] = json!(d.o("editor", "Pendiente"));
    b["copyright"] = json!(format!("© {} {}", d.de("fecha").get(..4).unwrap_or(""), d.o("editor", "Pendiente")));
    b["shortDescription"] = json!(d.ficha("", "resumen"));
    b["longDescription"] = json!(d.ficha("", "presentacion"));
    match d.de("web") {
        w if w.is_empty() => drop(b.as_object_mut().unwrap().remove("homepage")),
        w => b["homepage"] = json!(w),
    }
    escribir(&p, serde_json::to_string_pretty(&c)? + "\n")?;
    escribir(&app.join("ui/js/datos.js"), format!("// Generado desde tiendas/datos.toml.\nexport const NOMBRE = {};\n", json!(nombre)))?;
    escribir(&raiz().join("motor/src/nombre.txt"), &nombre)?;
    let i = app.join("ui/index.html");
    let h = fs::read_to_string(&i)?;
    let (a, z) = (h.find("<title>").context("index.html sin título")? + 7, h.find("</title>").context("index.html sin título")?);
    escribir(&i, format!("{}{}{}", &h[..a], nombre.replace('&', "&amp;").replace('<', "&lt;"), &h[z..]))?;

    if !nombre.chars().all(|c| c.is_ascii_alphanumeric() || " -".contains(c)) {
        println!("AVISO  linux: el nombre del paquete .deb sale del nombre de la aplicación y solo admite letras sin tilde, números y guiones.");
    }
    // Tauri saca el nombre del paquete .deb del nombre de la aplicación.
    let p = app.join("tauri.linux.conf.json");
    let mut c: Value = serde_json::from_str(&fs::read_to_string(&p)?)?;
    c["bundle"]["publisher"] = json!(format!("{} <{}>", d.o("editor", "Pendiente"), d.o("correo", "pendiente@example.invalid")));
    let f = c["bundle"]["linux"]["deb"]["files"].as_object_mut().context("tauri.linux.conf.json")?;
    f.retain(|k, _| !k.starts_with("/usr/share/doc/"));
    f.insert(format!("/usr/share/doc/{}/copyright", heck::ToKebabCase::to_kebab_case(nombre.as_str())), json!("ui/legal/licencias.txt"));
    escribir(&p, serde_json::to_string_pretty(&c)? + "\n")?;

    // Android: el proyecto se genera con «cargo tauri android init» y encima van las plantillas.
    let g = app.join("gen/android");
    if g.is_dir() {
        let codigo = g.join("app/src/main/java");
        let paquete = codigo.join(id.replace('.', "/"));
        if anterior != id || !paquete.is_dir() {
            println!("AVISO  El identificador ha cambiado. Borra la carpeta app/gen/android, ejecuta «cargo tauri android init» dentro de app y repite «aplicar».");
        } else {
            let base = raiz().join("tiendas/plantillas/android");
            archivos(&base, &mut |f| {
                let r = f.strip_prefix(&base)?;
                let destino = if r == Path::new("MainActivity.kt") { paquete.join(r) } else { g.join(r) };
                d.de_plantilla(&format!("android/{}", r.to_string_lossy().replace('\\', "/")), &destino, &[])
            })?;
            // Iconos de muestra del proyecto vacío.
            let res = g.join("app/src/main/res");
            for c in fs::read_dir(&res)?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("mipmap-") && n != "mipmap-anydpi-v26")) {
                fs::remove_dir_all(c)?;
            }
            for f in ["drawable/ic_launcher_background.xml", "drawable-v24/ic_launcher_foreground.xml", "values/ic_launcher_background.xml"] {
                let _ = fs::remove_file(res.join(f));
            }
        }
    }

    for f in ["Info.plist", "Info.ios.plist"] {
        d.de_plantilla(&format!("apple/{f}"), &app.join(f), &[])?;
    }
    for f in ["Entitlements.plist", "PrivacyInfo.xcprivacy"] {
        d.de_plantilla(&format!("apple/{f}"), &app.join("apple").join(f), &[])?;
    }
    d.de_plantilla("apple/tauri.appstore.conf.json", &app.join("tauri.appstore.conf.json"), &[])?;
    let correo = d.o("correo", "pendiente@example.invalid");
    d.de_plantilla("linux/cambios", &app.join("linux/cambios"), &[("PAQUETE", heck::ToKebabCase::to_kebab_case(nombre.as_str())), ("CORREO", correo), ("FECHA_RFC", fecha_rfc(&d.de("fecha")))])?;
    d.de_plantilla("linux/metainfo.xml", &app.join("linux/metainfo.xml"), &[])?;
    d.de_plantilla("linux/app.desktop", &app.join("linux/lectorpdf.desktop"), &[("ICONO", "lectorpdf".into())])?;
    Ok(())
}

/// «2026-12-17» como lo piden los paquetes de Debian: «Thu, 17 Dec 2026 12:00:00 +0000».
fn fecha_rfc(f: &str) -> String {
    let n: Vec<i64> = f.split('-').filter_map(|x| x.parse().ok()).collect();
    let [a, m, d] = n[..] else { return f.into() };
    // Congruencia de Zeller: 0 es sábado.
    let (y, z) = if m < 3 { (a - 1, m + 12) } else { (a, m) };
    let s = (d + 13 * (z + 1) / 5 + y + y / 4 - y / 100 + y / 400).rem_euclid(7);
    let mes = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get(m as usize - 1).copied().unwrap_or("Jan");
    format!("{}, {d:02} {mes} {a} 12:00:00 +0000", ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"][s as usize])
}

fn aplicar() -> Result<()> {
    let d = Datos::leer()?;
    configurar(&d)?;
    textos::todo(&d)?;
    iconos::todo()?;
    licencias::todo()?;
    println!("Listo. Mira lo que falta con: cargo run -p tiendas -- comprobar");
    Ok(())
}

fn capturas(tienda: &str) -> Vec<(String, u32, u32)> {
    let mut l: Vec<_> = fs::read_dir(raiz().join("tiendas/capturas").join(tienda)).into_iter().flatten().flatten().filter_map(|e| image::image_dimensions(e.path()).ok().map(|(w, h)| (e.file_name().to_string_lossy().into_owned(), w, h))).collect();
    l.sort();
    l
}

fn comprobar(solo: Option<&str>) -> Result<()> {
    let d = Datos::leer()?;
    let mut faltan = 0;
    let mut ver = |tienda: &str, l: Vec<(bool, String)>| {
        if solo.is_some_and(|s| s != tienda) {
            return;
        }
        println!("\n{}", tienda.to_uppercase());
        for (ok, t) in l {
            faltan += !ok as usize;
            println!("  {} {t}", if ok { "[x]" } else { "[ ]" });
        }
    };
    let hay = |k: &str, t: &str| (!d.de(k).is_empty(), format!("{t} ({k})"));
    let id = d.de("identificador");
    let comun = || vec![(!id.starts_with("local."), format!("Identificador definitivo, ahora «{id}»")), hay("editor", "Quién publica"), hay("correo", "Correo de contacto")];
    let privacidad = || (d.de("privacidad").starts_with("https://"), "Política de privacidad publicada en una dirección https".to_string());
    let textos = |t: &str| {
        let m = textos::fuera_de_limite(&d, t);
        (m.is_empty(), if m.is_empty() { "Textos dentro de los límites".into() } else { format!("Textos: {}", m.join("; ")) })
    };
    let foto = |t: &str, min: usize, max: usize, vale: &dyn Fn(u32, u32) -> bool, medida: &str| {
        let l = capturas(t);
        let malas: Vec<_> = l.iter().filter(|(_, w, h)| !vale(*w, *h)).map(|x| x.0.clone()).collect();
        ((min..=max).contains(&l.len()) && malas.is_empty(), format!("Capturas: {} de entre {min} y {max}, {medida}{}", l.len(), if malas.is_empty() { String::new() } else { format!(". No valen: {}", malas.join(", ")) }))
    };
    let existe = |p: PathBuf, t: &str| (p.exists(), format!("{t}: {}", p.strip_prefix(raiz()).unwrap_or(&p).display().to_string().replace('\\', "/")));
    let version = env!("CARGO_PKG_VERSION");

    let mut l = comun();
    l.extend([privacidad(), hay("microsoft.identidad", "Identidad del producto"), hay("microsoft.publicador", "Publicador"), hay("microsoft.nombre_publicador", "Nombre del publicador"), (!version.starts_with('0'), format!("Versión {version}.0 (no puede empezar por 0)")), textos("microsoft"), foto("microsoft", 1, 10, &|w, h| w >= 1366 && h >= 768, "PNG de 1366 × 768 o más"), existe(salida(&format!("microsoft/LectorPDF_{version}.0_x64.msix")), "Paquete")]);
    ver("microsoft", l);
    let mut l = comun();
    let clave = raiz().join("app/gen/android/keystore.properties");
    l.extend([privacidad(), (clave.exists(), "Clave de subida: app/gen/android/keystore.properties".into()), textos("google"), foto("google", 2, 8, &|w, h| w.min(h) >= 320 && w.max(h) <= 3840 && w.max(h) <= 2 * w.min(h), "lados entre 320 y 3840, proporción 2:1 como mucho"), existe(salida("google/icono-512.png"), "Icono"), existe(salida("google/grafico-1024x500.png"), "Gráfico de funciones"), existe(salida("google/LectorPDF.aab"), "Paquete")]);
    ver("google", l);
    let mut l = comun();
    l.extend([privacidad(), hay("web", "Dirección de soporte"), hay("apple.equipo", "Equipo de desarrollo"), textos("apple"), foto("apple-iphone", 1, 10, &|w, h| [(1206, 2622), (1179, 2556), (1290, 2796), (1320, 2868)].contains(&(w.min(h), w.max(h))), "de iPhone de 6,1 a 6,9 pulgadas"), foto("apple-ipad", 1, 10, &|w, h| [(2064, 2752), (2048, 2732)].contains(&(w.min(h), w.max(h))), "de iPad de 13 pulgadas"), foto("apple-mac", 1, 10, &|w, h| [(1280, 800), (1440, 900), (2560, 1600), (2880, 1800)].contains(&(w, h)), "de Mac de 1280 × 800 a 2880 × 1800"), existe(raiz().join("app/gen/apple"), "Proyecto de Xcode (se genera en un Mac)")]);
    ver("apple", l);
    let mut l = comun();
    l.extend([textos("snap"), existe(salida(&format!("linux/lectorpdf_{version}_amd64.deb")), "Paquete .deb"), existe(salida(&format!("linux/lectorpdf_{version}_amd64.AppImage")), "AppImage"), existe(salida("linux/snap/snapcraft.yaml"), "Receta de Snap")]);
    ver("linux", l);
    println!("\n{}", if faltan == 0 { "No falta nada.".into() } else { format!("Faltan {faltan} puntos.") });
    Ok(())
}

fn main() -> Result<()> {
    let a: Vec<String> = env::args().skip(1).collect();
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["aplicar"] => aplicar(),
        ["comprobar"] => comprobar(None),
        ["comprobar", t @ ("microsoft" | "google" | "apple" | "linux")] => comprobar(Some(t)),
        ["msix", programa] => msix::crear(&Datos::leer()?, Path::new(programa)),
        ["snap", deb] => {
            let d = Datos::leer()?;
            d.de_plantilla("linux/snapcraft.yaml", &salida("linux/snap/snapcraft.yaml"), &[("DEB", deb.into())])?;
            escribir(&salida("linux/snap/snap/gui/icon.png"), iconos::png(256, iconos::Forma::Escritorio)?)
        }
        _ => bail!("Uso: tiendas aplicar | comprobar [microsoft|google|apple|linux] | msix <carpeta con el programa> | snap <paquete .deb>"),
    }
}
