//! Paquete para Microsoft Store.
use crate::{escribir, iconos, raiz, salida, Datos};
use anyhow::{bail, ensure, Context, Result};
use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

/// makeappx y makepri vienen con el SDK de Windows o con el paquete NuGet Microsoft.Windows.SDK.BuildTools.
fn herramienta(n: &str) -> Result<PathBuf> {
    let mut bases: Vec<PathBuf> = env::var_os("SDK_WINDOWS").into_iter().map(PathBuf::from).collect();
    bases.extend(env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("PDFlamingo-herramientas/sdk-windows/bin")));
    bases.extend(env::var_os("ProgramFiles(x86)").map(|d| Path::new(&d).join("Windows Kits/10/bin")));
    for b in bases {
        let mut v: Vec<_> = fs::read_dir(&b).into_iter().flatten().flatten().map(|e| e.path().join("x64").join(n)).filter(|p| p.is_file()).collect();
        v.sort();
        if let Some(p) = v.pop() {
            return Ok(p);
        }
    }
    bail!("No encuentro {n}. Instala el SDK de Windows o indica su carpeta «bin» en la variable SDK_WINDOWS")
}

fn lanzar(c: &mut Command) -> Result<()> {
    let r = c.output()?;
    ensure!(r.status.success(), "{}\n{}{}", c.get_program().to_string_lossy(), String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    Ok(())
}

pub fn crear(d: &Datos, programa: &Path) -> Result<()> {
    let p = salida("microsoft/paquete");
    if p.exists() {
        fs::remove_dir_all(&p)?;
    }
    fs::create_dir_all(&p)?;
    for f in ["pdflamingo.exe", "pdfium.dll", "WebView2Loader.dll"] {
        let o = Some(programa.join(f)).filter(|o| o.is_file()).unwrap_or_else(|| raiz().join("recursos").join(f));
        fs::copy(&o, p.join(f)).with_context(|| format!("Falta {f} en {}", programa.display()))?;
    }
    let a = p.join("Assets");
    let poner = |n: String, t: u32| escribir(&a.join(n), iconos::png(t, iconos::Forma::Escritorio)?);
    for (n, base) in [("Square44x44Logo", 44u32), ("Square150x150Logo", 150), ("StoreLogo", 50)] {
        for e in [100u32, 125, 150, 200, 400] {
            poner(format!("{n}.scale-{e}.png"), (base * e).div_ceil(100))?;
        }
    }
    for t in [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256] {
        for v in ["", "_altform-unplated", "_altform-lightunplated"] {
            poner(format!("Square44x44Logo.targetsize-{t}{v}.png"), t)?;
        }
    }
    let m = p.join("AppxManifest.xml");
    d.de_plantilla("microsoft/AppxManifest.xml", &m, &[])?;
    let (pri, conf) = (herramienta("makepri.exe")?, salida("microsoft/priconfig.xml"));
    lanzar(Command::new(&pri).args(["createconfig", "/dq", "es-ES", "/o", "/cf"]).arg(&conf))?;
    // Sin esto, las imágenes de cada escala irían a paquetes aparte y no a este.
    let t = fs::read_to_string(&conf)?;
    if let (Some(i), Some(f)) = (t.find("<packaging>"), t.find("</packaging>")) {
        fs::write(&conf, format!("{}{}", &t[..i], &t[f + 12..]))?;
    }
    lanzar(Command::new(&pri).args(["new", "/o", "/pr"]).arg(&p).arg("/cf").arg(&conf).arg("/mn").arg(&m).arg("/of").arg(p.join("resources.pri")))?;
    fs::remove_file(conf)?;
    let s = salida(&format!("microsoft/PDFlamingo_{}.0_x64.msix", env!("CARGO_PKG_VERSION")));
    lanzar(Command::new(herramienta("makeappx.exe")?).args(["pack", "/o", "/d"]).arg(&p).arg("/p").arg(&s))?;
    println!("{} ({:.1} MB)", s.strip_prefix(raiz())?.display(), fs::metadata(&s)?.len() as f64 / 1048576.0);
    if d.de("microsoft.identidad").is_empty() {
        println!("AVISO  Lleva una identidad provisional: la tienda lo rechazará hasta que rellenes [microsoft] en datos.toml.");
    }
    Ok(())
}
