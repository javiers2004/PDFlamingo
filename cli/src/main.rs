//! Uso: pdflamingo-cli <herramienta> <carpeta_salida> <opciones_json | @archivo.json> [archivos...]
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("Uso: pdflamingo-cli <herramienta> <carpeta_salida> <opciones_json | @archivo.json> [archivos...]");
        std::process::exit(2);
    }
    let texto = match a[2].strip_prefix('@') {
        Some(r) => std::fs::read_to_string(r).unwrap_or_else(|e| fallo(&format!("{r}: {e}"))),
        None => a[2].clone(),
    };
    let op = serde_json::from_str(&texto).unwrap_or_else(|e| fallo(&format!("Opciones no válidas: {e}")));
    let entradas: Vec<PathBuf> = a[3..].iter().map(PathBuf::from).collect();
    match motor::ejecutar(&a[0], &entradas, &op, &PathBuf::from(&a[1]), &|_, _| {}) {
        Ok(r) => {
            for x in r.archivos {
                println!("{}", x.display());
            }
            for x in r.avisos {
                println!("  aviso: {x}");
            }
        }
        Err(e) => fallo(&format!("{e:#}")),
    }
}

fn fallo(t: &str) -> ! {
    eprintln!("ERROR: {t}");
    std::process::exit(1)
}
