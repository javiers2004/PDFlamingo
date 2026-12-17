//! Firma y validación sin ayuda del sistema: archivos .pfx/.p12 con clave RSA o de curva elíptica (P-256 y P-384).
use super::{der, Verificada};
use crate::comun::Op;
use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, NaiveDateTime, Utc};
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::pkcs8::DecodePrivateKey;
use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

// Identificadores de objeto, ya codificados.
const DATOS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x01];
const FIRMADOS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02];
const AT_TIPO: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x03];
const AT_RESUMEN: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x04];
const AT_CERT: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x10, 0x02, 0x2F];
const AT_SELLO: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x10, 0x02, 0x0E];
const SHA1: &[u8] = &[0x2B, 0x0E, 0x03, 0x02, 0x1A];
const SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
const SHA384: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02];
const SHA512: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03];
const RSA: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01];
const RSA_PSS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x0A];
const EC: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
const EC_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];
const P256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];
const P384: &[u8] = &[0x2B, 0x81, 0x04, 0x00, 0x22];
const CN: &[u8] = &[0x55, 0x04, 0x03];
const O: &[u8] = &[0x55, 0x04, 0x0A];

// ---------- Lectura de ASN.1 ----------
#[derive(Clone, Copy)]
struct Nodo<'a> {
    et: u8,
    /// Elemento entero, con su cabecera.
    todo: &'a [u8],
    den: &'a [u8],
}

/// Primer elemento de `b` y lo que queda detrás. Admite también la longitud indefinida de algunos programas.
fn nodo(b: &[u8], nivel: u8) -> Option<(Nodo<'_>, &[u8])> {
    let et = *b.first()?;
    if et & 0x1F == 0x1F || nivel > 40 {
        return None;
    }
    let n = *b.get(1)? as usize;
    let (cab, largo) = match n {
        0x80 => {
            let mut r = &b[2..];
            while !r.starts_with(&[0, 0]) {
                r = nodo(r, nivel + 1)?.1;
            }
            let fin = b.len() - r.len();
            return Some((Nodo { et, todo: &b[..fin + 2], den: &b[2..fin] }, &r[2..]));
        }
        n if n < 0x80 => (2, n),
        n => {
            let k = n & 0x7F;
            if k > 4 {
                return None;
            }
            (2 + k, b.get(2..2 + k)?.iter().fold(0usize, |a, x| (a << 8) | *x as usize))
        }
    };
    let fin = cab.checked_add(largo)?;
    Some((Nodo { et, todo: b.get(..fin)?, den: b.get(cab..fin)? }, &b[fin..]))
}

impl<'a> Nodo<'a> {
    fn hijos(&self) -> Vec<Nodo<'a>> {
        let (mut v, mut r) = (Vec::new(), self.den);
        while let Some((n, q)) = nodo(r, 0) {
            v.push(n);
            r = q;
        }
        v
    }
}

// ---------- Certificados ----------
struct Cert<'a> {
    serie: &'a [u8],
    emisor: Nodo<'a>,
    titular: Nodo<'a>,
    desde: DateTime<Utc>,
    hasta: DateTime<Utc>,
    algoritmo: &'a [u8],
    curva: &'a [u8],
    clave: &'a [u8],
}

fn fecha(n: &Nodo) -> Option<DateTime<Utc>> {
    let t = std::str::from_utf8(n.den).ok()?.trim_end_matches('Z');
    let t = if n.et == 0x17 { format!("{}{t}", if t.get(..2)? < "50" { "20" } else { "19" }) } else { t.to_string() };
    NaiveDateTime::parse_from_str(&t, "%Y%m%d%H%M%S").ok().map(|x| x.and_utc())
}

/// Nombre común o, si no lo hay, la organización.
fn nombre_de(n: &Nodo) -> String {
    let leer = |oid: &[u8]| {
        n.hijos().iter().flat_map(|r| r.hijos()).find_map(|a| {
            let h = a.hijos();
            let v = h.get(1).filter(|_| h[0].den == oid)?;
            Some(match v.et {
                0x1E => String::from_utf16_lossy(&v.den.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
                0x14 => v.den.iter().map(|b| *b as char).collect(),
                _ => String::from_utf8_lossy(v.den).into_owned(),
            })
        })
    };
    leer(CN).or_else(|| leer(O)).unwrap_or_default()
}

impl<'a> Cert<'a> {
    fn leer(b: &'a [u8]) -> Option<Cert<'a>> {
        let h = nodo(b, 0)?.0.hijos().first()?.hijos();
        // La versión solo aparece si no es la primera.
        let h = if h.first()?.et == 0xA0 { &h[1..] } else { &h[..] };
        let [serie, _, emisor, validez, titular, clave, ..] = h else { return None };
        let (v, k) = (validez.hijos(), clave.hijos());
        let alg = k.first()?.hijos();
        Some(Cert {
            serie: serie.den,
            emisor: *emisor,
            titular: *titular,
            desde: fecha(v.first()?)?,
            hasta: fecha(v.get(1)?)?,
            algoritmo: alg.first()?.den,
            curva: alg.get(1).map_or(&[], |x| x.den),
            clave: k.get(1)?.den.get(1..)?,
        })
    }

    /// Comprueba la firma de un resumen ya calculado.
    fn verifica(&self, alg: &Nodo, res: &[u8], resumen: &[u8], firma: &[u8]) -> bool {
        let h = alg.hijos();
        let Some(oid) = h.first().map(|x| x.den) else { return false };
        match self.algoritmo {
            RSA | RSA_PSS => {
                let Ok(k) = rsa::PublicKey::from_pkcs1_der(self.clave) else { return false };
                if oid == RSA_PSS {
                    // El tamaño de la sal viaja en el parámetro [2]; si falta, son 20 bytes.
                    let sal = h.get(1).and_then(|p| p.hijos().into_iter().find(|x| x.et == 0xA2)).and_then(|x| x.hijos().first().map(|n| n.den.iter().fold(0usize, |a, b| (a << 8) | *b as usize))).unwrap_or(20);
                    return match res {
                        SHA256 => k.verify(rsa::Pss::<Sha256>::new_with_salt(sal), resumen, firma),
                        SHA384 => k.verify(rsa::Pss::<Sha384>::new_with_salt(sal), resumen, firma),
                        SHA512 => k.verify(rsa::Pss::<Sha512>::new_with_salt(sal), resumen, firma),
                        _ => k.verify(rsa::Pss::<Sha1>::new_with_salt(sal), resumen, firma),
                    }
                    .is_ok();
                }
                match res {
                    SHA256 => k.pkcs1v15_verify_prehash::<Sha256>(resumen, firma),
                    SHA384 => k.pkcs1v15_verify_prehash::<Sha384>(resumen, firma),
                    SHA512 => k.pkcs1v15_verify_prehash::<Sha512>(resumen, firma),
                    _ => k.pkcs1v15_verify_prehash::<Sha1>(resumen, firma),
                }
                .is_ok()
            }
            EC if self.curva == P256 => {
                use p256::ecdsa::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
                matches!((VerifyingKey::from_sec1_bytes(self.clave), Signature::from_der(firma)), (Ok(k), Ok(f)) if k.verify_prehash(resumen, &f).is_ok())
            }
            EC if self.curva == P384 => {
                use p384::ecdsa::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
                matches!((VerifyingKey::from_sec1_bytes(self.clave), Signature::from_der(firma)), (Ok(k), Ok(f)) if k.verify_prehash(resumen, &f).is_ok())
            }
            _ => false,
        }
    }
}

fn resumir(oid: &[u8], partes: &[&[u8]]) -> Option<Vec<u8>> {
    fn con<D: Digest>(p: &[&[u8]]) -> Vec<u8> {
        let mut d = D::new();
        p.iter().for_each(|x| d.update(x));
        d.finalize().to_vec()
    }
    Some(match oid {
        SHA1 => con::<Sha1>(partes),
        SHA256 => con::<Sha256>(partes),
        SHA384 => con::<Sha384>(partes),
        SHA512 => con::<Sha512>(partes),
        _ => return None,
    })
}

/// Comprueba una firma separada. Nada si el contenido no coincide o la firma está dañada.
pub fn verificar(firma: &[u8], partes: [&[u8]; 2]) -> Option<Verificada> {
    let ci = nodo(firma, 0)?.0.hijos();
    if ci.first()?.den != FIRMADOS {
        return None;
    }
    let sd = ci.get(1)?.hijos().first()?.hijos();
    let certs: Vec<Cert> = sd.iter().find(|x| x.et == 0xA0)?.hijos().iter().filter_map(|c| Cert::leer(c.todo)).collect();
    let si = sd.last().filter(|x| x.et == 0x31)?.hijos().first()?.hijos();
    let (quien, res) = (si.get(1)?, si.get(2)?.hijos().first()?.den);
    let resto = &si[3..];
    let atributos = resto.first().filter(|x| x.et == 0xA0);
    let resto = if atributos.is_some() { &resto[1..] } else { resto };
    let (alg, valor) = (resto.first()?, resto.get(1)?.den);

    let contenido = resumir(res, &partes)?;
    let firmado = match atributos {
        Some(a) => {
            // Los atributos dicen qué contenido se firmó, y la firma protege los atributos.
            let h = a.hijos();
            let at = h.iter().map(|x| x.hijos()).find(|x| x.first().is_some_and(|o| o.den == AT_RESUMEN))?;
            if at.get(1)?.hijos().first()?.den != contenido {
                return None;
            }
            resumir(res, &[&[0x31], &a.todo[1..]])?
        }
        None => contenido,
    };
    let datos = quien.hijos();
    let (suyos, otros): (Vec<&Cert>, Vec<&Cert>) = certs.iter().partition(|c| quien.et == 0x30 && datos.len() == 2 && datos[0].den == c.emisor.den && datos[1].den == c.serie);
    let c = suyos.into_iter().chain(otros).find(|c| c.verifica(alg, res, &firmado, valor))?;
    let ahora = Utc::now();
    let detalle = if ahora < c.desde || ahora > c.hasta { "El certificado ha caducado" } else { "En este sistema no se comprueba si el emisor es de confianza" };
    Some(Verificada { firmante: nombre_de(&c.titular), emisor: nombre_de(&c.emisor), confianza: false, detalle })
}

// ---------- Firma ----------
enum Clave {
    Rsa(Box<rsa::PrivateKey>),
    P256(Box<p256::ecdsa::SigningKey>),
    P384(Box<p384::ecdsa::SigningKey>),
}

/// Certificado con clave privada y el resto de su cadena.
pub struct Identidad {
    clave: Clave,
    /// El primero es el del firmante.
    certs: Vec<Vec<u8>>,
}

/// Aquí no hay almacén de certificados: se firma siempre con un archivo.
pub fn certificados() -> Result<Vec<Value>> {
    Ok(Vec::new())
}

impl Identidad {
    fn cert(&self) -> Cert<'_> {
        Cert::leer(&self.certs[0]).expect("comprobado al abrirlo")
    }
    pub fn nombre(&self) -> String {
        nombre_de(&self.cert().titular)
    }
    pub fn fechas(&self) -> (DateTime<Utc>, DateTime<Utc>) {
        let c = self.cert();
        (c.desde, c.hasta)
    }

    pub fn abrir(datos: &[u8], clave: &str) -> Result<Identidad> {
        let k = KeyStore::from_pkcs12(datos, clave, Pkcs12ImportPolicy::Relaxed).map_err(|_| anyhow!("No se puede abrir el certificado: revisa la contraseña"))?;
        let (_, c) = k.private_key_chain().context("El archivo no contiene un certificado con clave privada")?;
        let d = c.key().as_der();
        let clave = if let Ok(k) = rsa::PrivateKey::from_pkcs8_der(d) {
            Clave::Rsa(Box::new(k))
        } else if let Ok(k) = p256::ecdsa::SigningKey::from_pkcs8_der(d) {
            Clave::P256(Box::new(k))
        } else if let Ok(k) = p384::ecdsa::SigningKey::from_pkcs8_der(d) {
            Clave::P384(Box::new(k))
        } else {
            bail!("El certificado usa un tipo de clave que todavía no se admite aquí")
        };
        let certs: Vec<Vec<u8>> = c.certs().iter().map(|x| x.as_der().to_vec()).collect();
        if certs.first().and_then(|c| Cert::leer(c)).is_none() {
            bail!("No se puede leer el certificado");
        }
        Ok(Identidad { clave, certs })
    }

    fn firmar(&self, resumen: &[u8]) -> Result<Vec<u8>> {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let mal = |_| anyhow!("No se ha podido firmar con este certificado");
        Ok(match &self.clave {
            Clave::Rsa(k) => k.pkcs1v15_sign_prehash_with_rng::<Sha256, _>(&mut rand::rng(), resumen).map_err(|_| anyhow!("No se ha podido firmar con este certificado"))?,
            Clave::P256(k) => PrehashSigner::<p256::ecdsa::Signature>::sign_prehash(&**k, resumen).map_err(mal)?.to_der().as_bytes().to_vec(),
            Clave::P384(k) => PrehashSigner::<p384::ecdsa::Signature>::sign_prehash(&**k, resumen).map_err(mal)?.to_der().as_bytes().to_vec(),
        })
    }

    /// CMS separado con el atributo signingCertificateV2 que exige PAdES.
    pub fn cms(&self, partes: [&[u8]; 2], tsa: Option<&str>) -> Result<Vec<u8>> {
        let sec = |p: &[&[u8]]| der(0x30, &p.concat());
        let oid = |o: &[u8]| der(0x06, o);
        let nulo: &[u8] = &[0x05, 0x00];
        let resumen = resumir(SHA256, &partes).unwrap_or_default();
        let huella = Sha256::digest(&self.certs[0]);
        let atributo = |o: &[u8], v: Vec<u8>| sec(&[&oid(o), &der(0x31, &v)]);
        let mut at = [atributo(AT_TIPO, oid(DATOS)), atributo(AT_RESUMEN, der(0x04, &resumen)), atributo(AT_CERT, sec(&[&sec(&[&sec(&[&der(0x04, &huella)])])]))];
        // Un conjunto se codifica ordenado.
        at.sort();
        let at = at.concat();
        let valor = self.firmar(&Sha256::digest(der(0x31, &at)))?;
        let c = self.cert();
        let sha = sec(&[&oid(SHA256), nulo]);
        let alg = if matches!(self.clave, Clave::Rsa(_)) { sec(&[&oid(RSA), nulo]) } else { sec(&[&oid(EC_SHA256)]) };
        let mut firmante = vec![der(0x02, &[1]), sec(&[c.emisor.todo, &der(0x02, c.serie)]), sha.clone(), der(0xA0, &at), alg, der(0x04, &valor)];
        if let Some(u) = tsa {
            firmante.push(der(0xA1, &atributo(AT_SELLO, sello(&valor, u)?)));
        }
        let todo = [der(0x02, &[1]), der(0x31, &sha), sec(&[&oid(DATOS)]), der(0xA0, &self.certs.concat()), der(0x31, &der(0x30, &firmante.concat()))];
        Ok(sec(&[&oid(FIRMADOS), &der(0xA0, &der(0x30, &todo.concat()))]))
    }
}

/// Sello de tiempo RFC 3161. Solo viaja el resumen de la firma, nunca el documento.
fn sello(valor: &[u8], url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("http://") {
        bail!("Aquí el servidor de sellado debe empezar por http:// (el sello ya va firmado por quien lo emite)");
    }
    let h = Sha256::digest(valor);
    let alg = der(0x30, &[der(0x06, SHA256), vec![0x05, 0x00]].concat());
    let azar = der(0x02, &[&[1u8][..], &rand::random::<[u8; 8]>()].concat());
    let pet = der(0x30, &[der(0x02, &[1]), der(0x30, &[alg, der(0x04, &h)].concat()), azar.clone(), vec![0x01, 0x01, 0xFF]].concat());
    let mal = "El servidor de sellado de tiempo no responde";
    let agente: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(20))).build().into();
    let mut r = agente.post(url).header("Content-Type", "application/timestamp-query").send(&pet[..]).context(mal)?;
    let b = r.body_mut().read_to_vec().context(mal)?;
    let t = nodo(&b, 0).map(|x| x.0.hijos()).unwrap_or_default();
    let estado = t.first().and_then(|e| e.hijos().first().map(|n| n.den.to_vec()));
    let Some(token) = t.get(1).filter(|_| matches!(estado.as_deref(), Some([0 | 1]))) else { bail!("El servidor de sellado de tiempo ha rechazado la petición") };
    // Tiene que responder a esta petición y no a otra.
    let contiene = |q: &[u8]| token.todo.windows(q.len()).any(|w| w == q);
    if !contiene(&h) || !contiene(&azar) {
        bail!("El sello de tiempo recibido no corresponde a esta firma");
    }
    Ok(token.todo.to_vec())
}

/// Abre el certificado elegido y ejecuta `f` con él. La clave privada se queda en memoria.
pub fn con_identidad<T>(op: Op, f: impl FnOnce(&Identidad) -> Result<T>) -> Result<T> {
    let r = op.opcional("certificado").context("Elige un archivo de certificado (.pfx o .p12)")?;
    let datos = std::fs::read(&r).with_context(|| format!("No se puede leer el certificado {r}"))?;
    f(&Identidad::abrir(&datos, &op.texto("clave_certificado", ""))?)
}
