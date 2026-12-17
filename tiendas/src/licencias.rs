//! Reúne las licencias de todo lo que viaja dentro de la aplicación.
use crate::{escribir, raiz};
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::{fs, process::Command};

/// Textos de licencia de una carpeta. Si hay varias a elegir, basta con MIT.
fn textos(d: &Path, expresion: &str) -> Vec<String> {
    let mut l: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).filter(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
        ["license", "licence", "copying", "notice", "unlicense", "copyright"].iter().any(|x| n.starts_with(x)) && !n.ends_with(".rs") && !n.ends_with(".html")
    }).collect();
    l.sort();
    if expresion.contains("MIT") && (expresion.contains(" OR ") || expresion.contains('/')) {
        if let Some(m) = l.iter().find(|p| p.file_name().unwrap().to_string_lossy().to_lowercase().contains("mit")) {
            l = vec![m.clone()];
        }
    }
    l.iter().filter_map(|p| fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).replace('\r', "").trim().to_string()).filter(|t| !t.is_empty()).collect()
}

const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

const BSD: &str = "Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:\n\n1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.\n\n2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.\n\n3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.\n\nTHIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS \"AS IS\" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.";

pub fn todo() -> Result<()> {
    let r = Command::new("cargo").args(["metadata", "--format-version", "1"]).current_dir(raiz()).output()?;
    let m: Value = serde_json::from_slice(&r.stdout).context("cargo metadata")?;
    let paquetes: HashMap<&str, &Value> = m["packages"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p)).collect();
    let nodos: HashMap<&str, &Value> = m["resolve"]["nodes"].as_array().unwrap().iter().map(|n| (n["id"].as_str().unwrap(), n)).collect();
    // Solo lo que acaba en el programa: ni pruebas ni herramientas de compilación.
    let mut pila: Vec<&str> = paquetes.iter().filter(|(_, p)| p["source"].is_null() && p["name"] != "tiendas").map(|(i, _)| *i).collect();
    let mut vistos = BTreeSet::new();
    while let Some(i) = pila.pop() {
        if vistos.insert(i) {
            pila.extend(nodos[i]["deps"].as_array().unwrap().iter().filter(|d| d["dep_kinds"].as_array().unwrap().iter().any(|k| k["kind"].is_null())).map(|d| d["pkg"].as_str().unwrap()));
        }
    }
    let mut grupos: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (mut mpl, mut sin) = (BTreeSet::new(), vec![]);
    for p in vistos.iter().map(|i| paquetes[i]).filter(|p| !p["source"].is_null()) {
        let t = |k: &str| p[k].as_str().unwrap_or("");
        let nombre = format!("{} {} ({})", t("name"), t("version"), t("license"));
        if t("license").contains("MPL") {
            mpl.insert(format!("{0} {1}: https://crates.io/crates/{0}/{1}", t("name"), t("version")));
        }
        let mut l = textos(Path::new(t("manifest_path")).parent().unwrap(), t("license"));
        if l.is_empty() {
            let autores = p["authors"].as_array().into_iter().flatten().filter_map(|a| a.as_str()).map(|a| a.split(" <").next().unwrap()).collect::<Vec<_>>().join(", ");
            if t("license").contains("MIT") {
                l.push(format!("MIT License\n\nCopyright (c) {}\n\n{MIT}", if autores.is_empty() { format!("the {} authors", t("name")) } else { autores }));
            } else if t("license") == "BSD-3-Clause" {
                l.push(format!("Copyright (c) {}. All rights reserved.\n\n{BSD}", if autores.is_empty() { format!("the {} authors", t("name")) } else { autores }));
            } else {
                sin.push(nombre.clone());
                l.push(format!("{}. Código y licencia: {}", t("license"), t("repository")));
            }
        }
        for x in l {
            grupos.entry(x).or_default().insert(nombre.clone());
        }
    }
    let raya = "\n\n----------------------------------------\n\n";
    let mut s = String::from("LICENCIAS DE TERCEROS\n\nEsta aplicación incluye los siguientes componentes. Cada uno conserva su licencia y los derechos de quien lo creó.");
    let mut carpeta = |titulo: &str, d: &str| -> Result<()> {
        s += &format!("{raya}{titulo}");
        let mut l: Vec<_> = fs::read_dir(raiz().join(d))?.flatten().map(|e| e.path()).collect();
        l.sort();
        for f in l {
            s += &format!("\n\n[{}]\n\n{}", f.file_stem().unwrap().to_string_lossy(), String::from_utf8_lossy(&fs::read(&f)?).replace('\r', "").trim());
        }
        Ok(())
    };
    carpeta("FUENTES Y PERFIL DE COLOR", "recursos/licencias")?;
    carpeta("PDFIUM Y SUS COMPONENTES", "recursos/licencias-pdfium")?;
    s += &format!("{raya}SOLO EN ANDROID\n\nAndroidX, Material Components for Android y la biblioteca estándar de Kotlin se distribuyen con la licencia Apache 2.0: https://www.apache.org/licenses/LICENSE-2.0\n\nSOLO EN WINDOWS\n\nWebView2Loader.dll, © Microsoft Corporation, forma parte del SDK de WebView2 y se distribuye según su licencia: https://www.nuget.org/packages/Microsoft.Web.WebView2");
    s += &format!("{raya}CÓDIGO CON LICENCIA MPL 2.0\n\nEstos componentes se usan sin modificar. Su código fuente está disponible en:\n\n{}", mpl.into_iter().collect::<Vec<_>>().join("\n"));
    s += &format!("{raya}BIBLIOTECAS DE RUST");
    let mut g: Vec<_> = grupos.into_iter().collect();
    g.sort_by(|a, b| a.1.first().cmp(&b.1.first()));
    for (t, l) in g {
        s += &format!("\n\n[{}]\n\n{t}", l.into_iter().collect::<Vec<_>>().join(", "));
    }
    println!("Licencias: {} bibliotecas, {} KB{}", vistos.len(), s.len() / 1024, if sin.is_empty() { String::new() } else { format!(". Sin texto propio: {}", sin.join(", ")) });
    escribir(&raiz().join("app/ui/legal/licencias.txt"), s + "\n")
}
