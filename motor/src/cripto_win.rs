//! Firma con la criptografía de Windows: archivos .pfx/.p12 y certificados del almacén (FNMT, DNIe...) aunque no sean exportables.
use super::{der, largo_der, Verificada, HUECO};
use crate::comun::Op;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use windows::core::{w, HSTRING, PCWSTR, PSTR};
use windows::Win32::Security::Cryptography::*;

const COD: u32 = 0x0001_0001; // X509_ASN_ENCODING | PKCS_7_ASN_ENCODING

/// Certificado con clave privada y el almacén donde está el resto de su cadena.
pub struct Identidad {
    cert: Cert,
    extra: Option<HCERTSTORE>,
}
impl Identidad {
    pub fn nombre(&self) -> String {
        self.cert.nombre(false)
    }
    pub fn fechas(&self) -> (chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>) {
        self.cert.fechas()
    }
    pub fn cms(&self, partes: [&[u8]; 2], tsa: Option<&str>) -> Result<Vec<u8>> {
        cms(&self.cert, self.extra, partes, tsa)
    }
}

struct Almacen(HCERTSTORE);
impl Drop for Almacen {
    fn drop(&mut self) {
        unsafe {
            let _ = CertCloseStore(Some(self.0), 0);
        }
    }
}
struct Cert(*mut CERT_CONTEXT);
impl Drop for Cert {
    fn drop(&mut self) {
        unsafe {
            let _ = CertFreeCertificateContext(Some(self.0));
        }
    }
}
struct Cadena(*mut CERT_CHAIN_CONTEXT);
impl Drop for Cadena {
    fn drop(&mut self) {
        unsafe { CertFreeCertificateChain(self.0) }
    }
}

impl Cert {
    fn der(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts((*self.0).pbCertEncoded, (*self.0).cbCertEncoded as usize) }
    }
    fn nombre(&self, emisor: bool) -> String {
        let mut b = [0u16; 512];
        let n = unsafe { CertGetNameStringW(self.0, CERT_NAME_SIMPLE_DISPLAY_TYPE, if emisor { CERT_NAME_ISSUER_FLAG } else { 0 }, None, Some(&mut b)) };
        String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])
    }
    fn fechas(&self) -> (chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>) {
        let f = |t: windows::Win32::Foundation::FILETIME| {
            let v = ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64;
            chrono::DateTime::from_timestamp(v / 10_000_000 - 11_644_473_600, 0).unwrap_or_default()
        };
        unsafe { (f((*(*self.0).pCertInfo).NotBefore), f((*(*self.0).pCertInfo).NotAfter)) }
    }
    fn huella(&self) -> String {
        let mut b = [0u8; 20];
        let mut n = 20u32;
        unsafe {
            let _ = CertGetCertificateContextProperty(self.0, CERT_SHA1_HASH_PROP_ID, Some(b.as_mut_ptr() as *mut c_void), &mut n);
        }
        b.iter().map(|x| format!("{x:02X}")).collect()
    }
    /// Cadena de confianza sin consultar Internet. El código de error es 0 si Windows confía en ella.
    fn cadena(&self, extra: Option<HCERTSTORE>) -> Option<(Cadena, u32)> {
        let p = CERT_CHAIN_PARA { cbSize: std::mem::size_of::<CERT_CHAIN_PARA>() as u32, ..Default::default() };
        let mut c = std::ptr::null_mut();
        unsafe {
            CertGetCertificateChain(None, self.0, None, extra, &p, 4, None, &mut c).ok()?;
            let e = (*c).TrustStatus.dwErrorStatus;
            Some((Cadena(c), e))
        }
    }
}

fn abrir_mi() -> Result<Almacen> {
    unsafe { Ok(Almacen(CertOpenSystemStoreW(None, w!("MY"))?)) }
}

fn recorrer(a: &Almacen) -> Vec<Cert> {
    let mut v = Vec::new();
    let mut p: *mut CERT_CONTEXT = std::ptr::null_mut();
    unsafe {
        loop {
            p = CertFindCertificateInStore(a.0, CERT_QUERY_ENCODING_TYPE(COD), 0, CERT_FIND_HAS_PRIVATE_KEY, None, (!p.is_null()).then_some(p as *const _));
            if p.is_null() {
                return v;
            }
            v.push(Cert(CertDuplicateCertificateContext(Some(p))));
        }
    }
}

/// Certificados personales instalados en Windows que pueden firmar.
pub fn certificados() -> Result<Vec<Value>> {
    let a = abrir_mi()?;
    let ahora = chrono::Utc::now();
    Ok(recorrer(&a)
        .iter()
        .map(|c| {
            let (i, f) = c.fechas();
            json!({"huella": c.huella(), "nombre": c.nombre(false), "emisor": c.nombre(true), "caduca": f.format("%d/%m/%Y").to_string(), "vigente": i <= ahora && ahora <= f})
        })
        .collect())
}

fn explica(e: windows::core::Error) -> anyhow::Error {
    match e.code().0 as u32 {
        0x8010_006E | 0x8009_0036 | 0x8007_04C7 => anyhow!("Has cancelado la firma"),
        0x8010_0069 | 0x8010_000C => anyhow!("No se encuentra la tarjeta: insértala en el lector"),
        0x8010_006B => anyhow!("PIN incorrecto"),
        0x8009_200B | 0x8009_000D | 0x8009_0016 => anyhow!("El certificado no tiene clave privada disponible"),
        _ => anyhow!("Windows no ha podido firmar: {}", e.message()),
    }
}

/// CMS separado con el atributo signingCertificateV2 que exige PAdES.
fn cms(c: &Cert, extra: Option<HCERTSTORE>, partes: [&[u8]; 2], tsa: Option<&str>) -> Result<Vec<u8>> {
    let h = Sha256::digest(c.der());
    let mut sc = der(0x30, &der(0x30, &der(0x30, &der(0x04, &h))));
    let mut oid_sc = *b"1.2.840.113549.1.9.16.2.47\0";
    let mut oid_sha = *b"2.16.840.1.101.3.4.2.1\0";
    let mut blob = CRYPT_INTEGER_BLOB { cbData: sc.len() as u32, pbData: sc.as_mut_ptr() };
    let mut attr = CRYPT_ATTRIBUTE { pszObjId: PSTR(oid_sc.as_mut_ptr()), cValue: 1, rgValue: &mut blob };
    let cadena = c.cadena(extra);
    let mut certs: Vec<*mut CERT_CONTEXT> = vec![c.0];
    if let Some((ch, _)) = &cadena {
        unsafe {
            if (*ch.0).cChain > 0 {
                let s = *(*ch.0).rgpChain;
                for i in 1..(*s).cElement as usize {
                    certs.push((**(*s).rgpElement.add(i)).pCertContext as *mut _);
                }
            }
        }
    }
    let p = CRYPT_SIGN_MESSAGE_PARA {
        cbSize: std::mem::size_of::<CRYPT_SIGN_MESSAGE_PARA>() as u32,
        dwMsgEncodingType: COD,
        pSigningCert: c.0,
        HashAlgorithm: CRYPT_ALGORITHM_IDENTIFIER { pszObjId: PSTR(oid_sha.as_mut_ptr()), Parameters: Default::default() },
        cMsgCert: certs.len() as u32,
        rgpMsgCert: certs.as_mut_ptr(),
        cAuthAttr: 1,
        rgAuthAttr: &mut attr,
        ..Default::default()
    };
    let ptr = [partes[0].as_ptr(), partes[1].as_ptr()];
    let tam = [partes[0].len() as u32, partes[1].len() as u32];
    let mut n = HUECO as u32;
    let mut b = vec![0u8; HUECO];
    // Una sola llamada con hueco de sobra: con tarjeta, dos llamadas pedirían el PIN dos veces.
    unsafe { CryptSignMessage(&p, true, 2, Some(ptr.as_ptr()), tam.as_ptr(), Some(b.as_mut_ptr()), &mut n) }.map_err(explica)?;
    b.truncate(n as usize);
    let b = corregir_ecdsa(&b).unwrap_or(b);
    match tsa {
        Some(u) => sellar(&b, u),
        None => Ok(b),
    }
}

/// Windows identifica las firmas ECDSA con el OID de la clave pública; el estándar (RFC 5753) pide
/// ecdsa-with-SHA256. Devuelve el mensaje corregido, o nada si no hay que tocarlo.
fn corregir_ecdsa(b: &[u8]) -> Option<Vec<u8>> {
    const CLAVE: &[u8] = &[0x06, 0x07, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
    const FIRMA: &[u8] = &[0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];
    let total = largo_der(b)?;
    let etiqueta = *b.first()?;
    if etiqueta & 0x20 == 0 {
        return None;
    }
    let cab = if b[1] < 128 { 2 } else { 2 + (b[1] & 0x7F) as usize };
    let dentro = b.get(cab..total)?;
    // Sin curva como parámetro: es el algoritmo de la firma, no la clave pública de un certificado.
    if etiqueta == 0x30 && (dentro == CLAVE || dentro.strip_prefix(CLAVE) == Some(&[0x05, 0x00])) {
        return Some(der(0x30, FIRMA));
    }
    let (mut i, mut salida, mut cambio) = (0, Vec::with_capacity(b.len() + 8), false);
    while i < dentro.len() {
        let n = largo_der(&dentro[i..])?;
        let hijo = dentro.get(i..i + n)?;
        match corregir_ecdsa(hijo) {
            Some(x) => {
                salida.extend(x);
                cambio = true;
            }
            None => salida.extend_from_slice(hijo),
        }
        i += n;
    }
    cambio.then(|| der(etiqueta, &salida))
}

/// Añade un sello de tiempo RFC 3161. Solo viaja el resumen de la firma, nunca el documento.
fn sellar(firma: &[u8], url: &str) -> Result<Vec<u8>> {
    unsafe {
        let m = CryptMsgOpenToDecode(COD, CMSG_DETACHED_FLAG, 0, None, None, None);
        if m.is_null() {
            bail!("No se puede leer la firma");
        }
        struct M(*mut c_void);
        impl Drop for M {
            fn drop(&mut self) {
                unsafe {
                    let _ = CryptMsgClose(Some(self.0));
                }
            }
        }
        let m = M(m);
        CryptMsgUpdate(m.0, Some(firma), true)?;
        let leer = |k: u32| -> Result<Vec<u8>> {
            let mut n = 0;
            CryptMsgGetParam(m.0, k, 0, None, &mut n)?;
            let mut b = vec![0u8; n as usize];
            CryptMsgGetParam(m.0, k, 0, Some(b.as_mut_ptr() as *mut c_void), &mut n)?;
            b.truncate(n as usize);
            Ok(b)
        };
        let valor = leer(CMSG_ENCRYPTED_DIGEST)?;
        let mut ctx = std::ptr::null_mut();
        let mut quien = std::ptr::null_mut();
        CryptRetrieveTimeStamp(&HSTRING::from(url), 0, 20_000, windows::core::s!("2.16.840.1.101.3.4.2.1"), None, &valor, &mut ctx, &mut quien, None)
            .map_err(|e| anyhow!("El servidor de sellado de tiempo no responde: {}", e.message()))?;
        let token = std::slice::from_raw_parts((*ctx).pbEncoded, (*ctx).cbEncoded as usize).to_vec();
        CryptMemFree(Some(ctx as *const c_void));
        let _ = CertFreeCertificateContext(Some(quien));
        let oid = [0x06, 0x0B, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x10, 0x02, 0x0E];
        let mut at = der(0x30, &[&oid[..], &der(0x31, &token)].concat());
        let p = CMSG_CTRL_ADD_SIGNER_UNAUTH_ATTR_PARA {
            cbSize: std::mem::size_of::<CMSG_CTRL_ADD_SIGNER_UNAUTH_ATTR_PARA>() as u32,
            dwSignerIndex: 0,
            blob: CRYPT_INTEGER_BLOB { cbData: at.len() as u32, pbData: at.as_mut_ptr() },
        };
        CryptMsgControl(m.0, 0, CMSG_CTRL_ADD_SIGNER_UNAUTH_ATTR, Some(&p as *const _ as *const c_void))?;
        leer(CMSG_ENCODED_MESSAGE)
    }
}

/// Busca el certificado elegido y ejecuta `f` mientras su almacén sigue abierto.
pub fn con_identidad<T>(op: Op, f: impl FnOnce(&Identidad) -> Result<T>) -> Result<T> {
    if let Some(r) = op.opcional("certificado") {
        let mut datos = std::fs::read(&r).with_context(|| format!("No se puede leer el certificado {r}"))?;
        let b = CRYPT_INTEGER_BLOB { cbData: datos.len() as u32, pbData: datos.as_mut_ptr() };
        let clave = HSTRING::from(op.texto("clave_certificado", ""));
        // La clave privada se queda en memoria: no se instala nada en Windows.
        let a = unsafe { PFXImportCertStore(&b, PCWSTR(clave.as_ptr()), PKCS12_NO_PERSIST_KEY | PKCS12_ALWAYS_CNG_KSP) }
            .map_err(|_| anyhow!("No se puede abrir el certificado: revisa la contraseña"))?;
        let a = Almacen(a);
        let cert = recorrer(&a).into_iter().next().context("El archivo no contiene un certificado con clave privada")?;
        return f(&Identidad { cert, extra: Some(a.0) });
    }
    let h = op.opcional("huella").context("Elige un certificado para firmar")?;
    let a = abrir_mi()?;
    let cert = recorrer(&a).into_iter().find(|c| c.huella().eq_ignore_ascii_case(&h)).context("El certificado elegido ya no está instalado")?;
    f(&Identidad { cert, extra: None })
}

/// Comprueba una firma separada. Nada si el contenido no coincide o la firma está dañada.
pub fn verificar(firma: &[u8], partes: [&[u8]; 2]) -> Option<Verificada> {
    let [p1, p2] = partes;
    let para = CRYPT_VERIFY_MESSAGE_PARA { cbSize: std::mem::size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32, dwMsgAndCertEncodingType: COD, ..Default::default() };
    let mut q = std::ptr::null_mut();
    unsafe { CryptVerifyDetachedMessageSignature(&para, 0, firma, 2, [p1.as_ptr(), p2.as_ptr()].as_ptr(), [p1.len() as u32, p2.len() as u32].as_ptr(), Some(&mut q)) }.ok()?;
    if q.is_null() {
        return None;
    }
    let c = Cert(q);
    let cs = unsafe { CryptGetMessageCertificates(COD, None, 0, firma) }.ok().map(Almacen);
    let e = c.cadena(cs.as_ref().map(|a| a.0)).map_or(u32::MAX, |x| x.1);
    let detalle = if e == 0 {
        "Certificado de confianza"
    } else if e & 0x20 != 0 {
        "El emisor no está entre las autoridades de confianza de Windows"
    } else if e & 1 != 0 {
        "El certificado ha caducado"
    } else {
        "Windows no puede confirmar la confianza del certificado"
    };
    Some(Verificada { firmante: c.nombre(false), emisor: c.nombre(true), confianza: e == 0, detalle })
}
