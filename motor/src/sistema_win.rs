//! Lo que solo existe en Windows: PowerShell, Office y los cuadros del sistema.
use crate::comun::Temporal;
use anyhow::{bail, Context, Result};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const SIN_VENTANA: u32 = 0x0800_0000;

/// Ejecuta un guion de PowerShell. Los datos viajan en variables de entorno, nunca dentro del código.
pub fn powershell(guion: &str, env: &[(&str, &str)], segundos: u64) -> Result<String> {
    let t = Temporal::nueva()?;
    let f = t.0.join("guion.ps1");
    let cab = "[Console]::OutputEncoding = [Text.Encoding]::UTF8\ntrap { [Console]::Error.WriteLine(\"LPERR:$($_.Exception.Message)\"); exit 1 }\nfunction Anotar($proceso, $antes) { $m = @(Get-Process $proceso -ErrorAction SilentlyContinue | Where-Object { $antes -notcontains $_.Id } | ForEach-Object Id); if ($m.Count -eq 1) { Set-Content $env:LP_PID $m[0] } }\n";
    std::fs::write(&f, format!("\u{FEFF}{cab}{guion}"))?;
    let (so, se) = (t.0.join("o.txt"), t.0.join("e.txt"));
    let mut p = Command::new("powershell.exe");
    p.args(["-NoProfile", "-NonInteractive", "-Sta", "-ExecutionPolicy", "Bypass", "-File"]).arg(&f);
    let fpid = t.0.join("pid.txt");
    p.env("LP_PID", &fpid).envs(env.iter().copied()).creation_flags(SIN_VENTANA).stdin(Stdio::null());
    p.stdout(std::fs::File::create(&so)?).stderr(std::fs::File::create(&se)?);
    let previos = conversores_pdf();
    let mut h = p.spawn().context("No se puede iniciar PowerShell")?;
    // Al abrir ciertos PDF, Word se queda esperando para siempre. Se nota en que ni él ni su conversor
    // (PDFREFLOW, un proceso aparte) gastan procesador: entonces no tiene sentido agotar el plazo.
    let vigilar = env.contains(&("LP_MODO", "docx"));
    let (mut gasto, mut cambio, mut mirado) = (0.0, Instant::now(), Instant::now());
    let fin = Instant::now() + Duration::from_secs(segundos);
    let ok = loop {
        if let Some(s) = h.try_wait()? {
            break s.success();
        }
        let pid = || std::fs::read_to_string(&fpid).ok().and_then(|x| x.trim().trim_start_matches('\u{FEFF}').parse::<u32>().ok());
        let conversor = || conversores_pdf().into_iter().find(|p| !previos.contains(p));
        let mut parado = false;
        if vigilar && mirado.elapsed() > Duration::from_secs(1) {
            mirado = Instant::now();
            if let Some(w) = pid() {
                let g = procesador(w) + conversor().map_or(0.0, procesador);
                if (g - gasto).abs() > 0.25 {
                    (gasto, cambio) = (g, Instant::now());
                }
                parado = cambio.elapsed() > Duration::from_secs(QUIETO);
            }
        }
        if parado || Instant::now() > fin {
            // Solo se cierra el Office que ha abierto este guion, nunca el del usuario.
            let suyos = [pid(), if vigilar { conversor() } else { None }];
            for n in suyos.into_iter().flatten() {
                let _ = Command::new("taskkill").args(["/F", "/PID", &n.to_string()]).creation_flags(SIN_VENTANA).output();
            }
            // Un momento para que el guion termine solo y deje las preferencias de Office como estaban.
            for _ in 0..40 {
                if h.try_wait()?.is_some() { break }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = h.kill();
            let _ = h.wait();
            bail!("{}", if parado { "se ha quedado bloqueado" } else { "El programa externo ha tardado demasiado" });
        }
        std::thread::sleep(Duration::from_millis(80));
    };
    let leer = |p: &Path| String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).trim_start_matches('\u{FEFF}').trim().to_string();
    if !ok {
        let e = leer(&se);
        let m = e.split("LPERR:").nth(1).unwrap_or(&e).lines().next().unwrap_or("").trim().to_string();
        bail!("{}", if m.is_empty() { "El programa externo ha fallado".into() } else { m });
    }
    Ok(leer(&so))
}

/// Segundos sin actividad tras los que se da a Word por bloqueado.
const QUIETO: u64 = 12;

/// Segundos de procesador que ha gastado un proceso.
fn procesador(pid: u32) -> f64 {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0.0 };
        let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
        let _ = CloseHandle(p);
    }
    let s = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    s(k) + s(u)
}

/// Procesos con los que Word convierte los PDF que abre.
fn conversores_pdf() -> Vec<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut v = Vec::new();
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut hay = Process32FirstW(s, &mut e).is_ok();
        while hay {
            let n = String::from_utf16_lossy(&e.szExeFile);
            if n.trim_end_matches('\0').eq_ignore_ascii_case("PDFREFLOW.EXE") {
                v.push(e.th32ProcessID);
            }
            hay = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}

/// Las macros se desactivan siempre (AutomationSecurity = 3) y los originales se abren en solo lectura.
/// La contraseña ficticia hace que un archivo protegido dé error en vez de abrir una ventana oculta.
///
/// Word avisa al abrir un PDF y, sin ventana, ese aviso lo bloquea: la preferencia que lo oculta
/// se activa solo durante la conversión y después se deja como estaba.
pub const WORD: &str = r#"
$ErrorActionPreference = 'Stop'
$k = 'HKCU:\Software\Microsoft\Office\16.0\Word\Options'; $n = 'DisableConvertPdfWarning'; $tocado = $false
if ($env:LP_MODO -eq 'docx' -and (Test-Path $k)) {
  $previo = (Get-ItemProperty $k -Name $n -ErrorAction SilentlyContinue).$n
  Set-ItemProperty $k -Name $n -Value 1 -Type DWord; $tocado = $true
}
try {
  $antes = @(Get-Process WINWORD -ErrorAction SilentlyContinue | ForEach-Object Id)
  $a = New-Object -ComObject Word.Application
  Anotar 'WINWORD' $antes
  try {
    $a.Visible = $false; $a.DisplayAlerts = 0; $a.AutomationSecurity = 3
    $d = $a.Documents.Open($env:LP_ENTRADA, $false, $true, $false, 'pdflamingo-sin-clave')
    try {
      if ($env:LP_MODO -eq 'pdf') { $d.ExportAsFixedFormat($env:LP_SALIDA, 17, $false, 0, 0, 1, 1, 0, $true, $true, 1) }
      else { $d.SaveAs2($env:LP_SALIDA, 16) }
    } finally { $d.Close($false) }
  } finally { $a.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($a) }
} finally {
  if ($tocado) { if ($null -eq $previo) { Remove-ItemProperty $k -Name $n } else { Set-ItemProperty $k -Name $n -Value $previo -Type DWord } }
}
"#;
pub const EXCEL: &str = r#"
$ErrorActionPreference = 'Stop'
$antes = @(Get-Process EXCEL -ErrorAction SilentlyContinue | ForEach-Object Id)
$a = New-Object -ComObject Excel.Application
Anotar 'EXCEL' $antes
try {
  $a.Visible = $false; $a.DisplayAlerts = $false; $a.AutomationSecurity = 3; $a.AskToUpdateLinks = $false
  $d = $a.Workbooks.Open($env:LP_ENTRADA, 0, $true, 5, 'pdflamingo-sin-clave')
  try { $d.ExportAsFixedFormat(0, $env:LP_SALIDA, 0, $true, $false) } finally { $d.Close($false) }
} finally { $a.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($a) }
"#;
// PowerPoint comparte proceso: solo se cierra si no tenía nada abierto.
pub const POWERPOINT: &str = r#"
$ErrorActionPreference = 'Stop'
$antes = @(Get-Process POWERPNT -ErrorAction SilentlyContinue | ForEach-Object Id)
$a = New-Object -ComObject PowerPoint.Application
Anotar 'POWERPNT' $antes
try {
  $a.DisplayAlerts = 1; $a.AutomationSecurity = 3
  $d = $a.Presentations.Open($env:LP_ENTRADA, -1, 0, 0)
  try { $d.SaveAs($env:LP_SALIDA, 32) } finally { $d.Close() }
} finally { if ($a.Presentations.Count -eq 0) { $a.Quit() }; [void][Runtime.InteropServices.Marshal]::ReleaseComObject($a) }
"#;

pub fn instalado(prog: &str) -> bool {
    let exe = match prog {
        "word" => "WINWORD.EXE",
        "excel" => "EXCEL.EXE",
        _ => "POWERPNT.EXE",
    };
    ["C:\\Program Files\\Microsoft Office", "C:\\Program Files (x86)\\Microsoft Office"]
        .iter()
        .flat_map(|b| ["root\\Office16", "Office16", "Office15", "Office14"].map(|s| Path::new(b).join(s).join(exe)))
        .any(|p| p.exists())
}

/// Cuadro de error de Windows, para cuando la propia ventana no puede abrirse.
pub fn cuadro_error(texto: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    unsafe { MessageBoxW(None, &HSTRING::from(texto), &HSTRING::from(crate::NOMBRE), MB_ICONERROR) };
}

/// Abre un archivo o una dirección con el programa que Windows tenga asociado.
pub fn abrir(que: &str) -> Result<()> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(que), None, None, SW_SHOWNORMAL) };
    if r.0 as isize <= 32 {
        bail!("Windows no tiene ningún programa para abrir {que}");
    }
    Ok(())
}

/// Si sigue en marcha el proceso con ese número.
pub fn vivo(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(p) => unsafe { CloseHandle(p) }.is_ok(),
        Err(_) => false,
    }
}

/// Si se ha instalado como paquete MSIX, que es como lo reparte Microsoft Store.
pub fn empaquetada() -> bool {
    use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut n = 0;
    unsafe { GetCurrentPackageFullName(&mut n, None) != APPMODEL_ERROR_NO_PACKAGE }
}
