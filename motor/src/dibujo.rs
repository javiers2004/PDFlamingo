//! Dibujo sobre páginas existentes, con fuentes TrueType incrustadas y recortadas.
use crate::comun::{arr, real, Geo};
use anyhow::{anyhow, bail, Result};
use image::{DynamicImage, GenericImageView};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use subsetter::GlyphRemapper;

struct Fuente {
    clave: String,
    id: ObjectId,
    datos: Vec<u8>,
    mapa: GlyphRemapper,
    uso: BTreeMap<u16, char>,
    upem: f32,
}

/// Fuentes compartidas por todas las páginas de un documento.
#[derive(Default)]
pub struct Pintor {
    fuentes: Vec<Fuente>,
    ausentes: BTreeSet<String>,
    contador: usize,
}

/// Fuentes de reserva para caracteres que la elegida no tiene (símbolos, chino, japonés...).
const RESERVA: &[&str] = &["segoeui.ttf", "arial.ttf", "seguisym.ttf", "msyh.ttc", "YuGothM.ttc", "msgothic.ttc", "malgun.ttf", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf"];

pub fn archivo_fuente(familia: &str, negrita: bool, cursiva: bool) -> &'static str {
    let f = familia.to_lowercase();
    let i = (negrita as usize) + 2 * (cursiva as usize);
    let hay = |l: &[&str]| l.iter().any(|k| f.contains(k));
    let t: [&str; 4] = if hay(&["courier", "mono", "consol"]) {
        ["cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"]
    } else if hay(&["times", "garamond", "cambria", "roman"]) || f.contains("serif") && !f.contains("sans") {
        ["times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"]
    } else if hay(&["calibri", "carlito", "aptos"]) {
        ["calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"]
    } else if hay(&["verdana"]) {
        ["verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"]
    } else if hay(&["georgia"]) {
        ["georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"]
    } else if hay(&["comic"]) {
        ["comic.ttf", "comicbd.ttf", "comici.ttf", "comicz.ttf"]
    } else if hay(&["script", "firma"]) {
        ["segoesc.ttf", "segoescb.ttf", "segoesc.ttf", "segoescb.ttf"]
    } else if hay(&["ink"]) {
        ["Inkfree.ttf"; 4]
    } else {
        ["arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"]
    };
    t[i]
}

#[cfg(windows)]
pub fn leer_fuente(archivo: &str) -> Option<Vec<u8>> {
    let raiz = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    std::fs::read(std::path::Path::new(&raiz).join("Fonts").join(archivo)).ok()
}

/// Fuera de Windows se usan fuentes libres incluidas en el programa, con las mismas medidas cuando existen.
#[cfg(not(windows))]
pub fn leer_fuente(archivo: &str) -> Option<Vec<u8>> {
    macro_rules! f {
        ($n:literal) => {
            include_bytes!(concat!("../../recursos/fuentes/", $n, ".ttf"))
        };
    }
    let b: &[u8] = match archivo {
        "arial.ttf" => f!("LiberationSans-Regular"),
        "arialbd.ttf" => f!("LiberationSans-Bold"),
        "ariali.ttf" => f!("LiberationSans-Italic"),
        "arialbi.ttf" => f!("LiberationSans-BoldItalic"),
        "times.ttf" | "georgia.ttf" => f!("LiberationSerif-Regular"),
        "timesbd.ttf" | "georgiab.ttf" => f!("LiberationSerif-Bold"),
        "timesi.ttf" | "georgiai.ttf" => f!("LiberationSerif-Italic"),
        "timesbi.ttf" | "georgiaz.ttf" => f!("LiberationSerif-BoldItalic"),
        "cour.ttf" => f!("LiberationMono-Regular"),
        "courbd.ttf" => f!("LiberationMono-Bold"),
        "couri.ttf" => f!("LiberationMono-Italic"),
        "courbi.ttf" => f!("LiberationMono-BoldItalic"),
        "calibri.ttf" => f!("Carlito-Regular"),
        "calibrib.ttf" => f!("Carlito-Bold"),
        "calibrii.ttf" => f!("Carlito-Italic"),
        "calibriz.ttf" => f!("Carlito-BoldItalic"),
        // «segoeui» es la primera reserva para símbolos que la fuente elegida no tiene.
        "verdana.ttf" | "verdanai.ttf" | "segoeui.ttf" => f!("DejaVuSans"),
        "verdanab.ttf" | "verdanaz.ttf" => f!("DejaVuSans-Bold"),
        "comic.ttf" => f!("ComicNeue-Regular"),
        "comicbd.ttf" => f!("ComicNeue-Bold"),
        "comici.ttf" => f!("ComicNeue-Italic"),
        "comicz.ttf" => f!("ComicNeue-BoldItalic"),
        "segoesc.ttf" => f!("DancingScript-Regular"),
        "segoescb.ttf" => f!("DancingScript-Bold"),
        "Inkfree.ttf" => f!("PatrickHand-Regular"),
        _ => return None,
    };
    Some(b.to_vec())
}

type Tramo = (usize, Vec<u16>, f32);

impl Pintor {
    fn fuente(&mut self, doc: &mut Document, archivo: &str) -> Option<usize> {
        if let Some(i) = self.fuentes.iter().position(|f| f.clave == archivo) {
            return Some(i);
        }
        if self.ausentes.contains(archivo) {
            return None;
        }
        let datos = leer_fuente(archivo);
        let upem = datos.as_ref().and_then(|d| {
            let cara = ttf_parser::Face::parse(d, 0).ok()?;
            cara.tables().glyf?;
            Some(cara.units_per_em() as f32)
        });
        match (datos, upem) {
            (Some(datos), Some(upem)) => {
                self.fuentes.push(Fuente { clave: archivo.into(), id: doc.new_object_id(), datos, mapa: GlyphRemapper::new(), uso: BTreeMap::new(), upem });
                Some(self.fuentes.len() - 1)
            }
            _ => {
                self.ausentes.insert(archivo.into());
                None
            }
        }
    }

    /// Divide el texto en tramos según la primera fuente que tenga cada carácter.
    fn tramos(&mut self, doc: &mut Document, archivo: &str, texto: &str) -> Result<Vec<Tramo>> {
        let mut r: Vec<Tramo> = Vec::new();
        for ch in texto.chars() {
            if ch.is_control() {
                continue;
            }
            let mut elegido = None;
            for a in std::iter::once(archivo).chain(RESERVA.iter().copied()) {
                if let Some(i) = self.fuente(doc, a) {
                    let f = &self.fuentes[i];
                    let cara = ttf_parser::Face::parse(&f.datos, 0).map_err(|e| anyhow!("{e}"))?;
                    if let Some(g) = cara.glyph_index(ch) {
                        elegido = Some((i, g.0, cara.glyph_hor_advance(g).unwrap_or(0) as f32 / f.upem));
                        break;
                    }
                }
            }
            let Some((i, g, av)) = elegido else {
                if ch == '?' {
                    bail!("No se encuentran las fuentes");
                }
                let s = self.tramos(doc, archivo, "?")?.remove(0);
                r.push(s);
                continue;
            };
            let f = &mut self.fuentes[i];
            let n = f.mapa.remap(g);
            f.uso.entry(n).or_insert(ch);
            match r.last_mut() {
                Some(u) if u.0 == i => {
                    u.1.push(n);
                    u.2 += av;
                }
                _ => r.push((i, vec![n], av)),
            }
        }
        Ok(r)
    }

    pub fn ancho(&mut self, doc: &mut Document, archivo: &str, tam: f32, texto: &str) -> Result<f32> {
        Ok(self.tramos(doc, archivo, texto)?.iter().map(|t| t.2).sum::<f32>() * tam)
    }

    /// Parte el texto en renglones que caben en `ancho`.
    pub fn partir(&mut self, doc: &mut Document, archivo: &str, tam: f32, texto: &str, ancho: f32) -> Result<Vec<String>> {
        let mut r = Vec::new();
        for parrafo in texto.split('\n') {
            let mut act = String::new();
            for pal in parrafo.split_whitespace() {
                let cand = if act.is_empty() { pal.to_string() } else { format!("{act} {pal}") };
                if self.ancho(doc, archivo, tam, &cand)? <= ancho {
                    act = cand;
                    continue;
                }
                if !act.is_empty() {
                    r.push(std::mem::take(&mut act));
                }
                // Palabra más ancha que la caja (o idiomas sin espacios): se parte por letras.
                for c in pal.chars() {
                    let k = format!("{act}{c}");
                    if !act.is_empty() && self.ancho(doc, archivo, tam, &k)? > ancho {
                        r.push(std::mem::take(&mut act));
                    }
                    act.push(c);
                }
            }
            r.push(act);
        }
        Ok(r)
    }

    /// Escribe las fuentes usadas. Hay que llamarlo una vez, antes de guardar.
    pub fn cerrar(self, doc: &mut Document) -> Result<()> {
        for (n, f) in self.fuentes.into_iter().enumerate() {
            if f.uso.is_empty() {
                continue;
            }
            let cara = ttf_parser::Face::parse(&f.datos, 0).map_err(|e| anyhow!("{e}"))?;
            let k = 1000.0 / f.upem;
            let ps = cara.names().into_iter().filter(|x| x.name_id == ttf_parser::name_id::POST_SCRIPT_NAME).find_map(|x| x.to_string()).unwrap_or_else(|| "Fuente".into());
            let etiqueta: String = (0..6).map(|i| (b'A' + ((n * 7 + i * 5 + f.uso.len()) % 26) as u8) as char).collect();
            let nombre = format!("{etiqueta}+{}", ps.replace(' ', "")).into_bytes();
            let recorte = subsetter::subset(&f.datos, 0, &f.mapa).map_err(|e| anyhow!("No se puede recortar la fuente: {e:?}"))?;
            let largo = recorte.len() as i64;
            let archivo = doc.add_object(Stream::new(dictionary! {"Length1" => largo}, recorte));
            let total = f.mapa.num_gids() as usize;
            let cidset: Vec<u8> = (0..total.div_ceil(8)).map(|b| (0..8).filter(|i| b * 8 + i < total).fold(0u8, |a, i| a | (0x80 >> i))).collect();
            let cidset = doc.add_object(Stream::new(Dictionary::new(), cidset));
            let bb = cara.global_bounding_box();
            let desc = doc.add_object(dictionary! {
                "Type" => "FontDescriptor", "FontName" => Object::Name(nombre.clone()), "Flags" => 4,
                "FontBBox" => arr(&[bb.x_min as f32 * k, bb.y_min as f32 * k, bb.x_max as f32 * k, bb.y_max as f32 * k]),
                "ItalicAngle" => real(cara.italic_angle()), "Ascent" => real(cara.ascender() as f32 * k),
                "Descent" => real(cara.descender() as f32 * k),
                "CapHeight" => real(cara.capital_height().unwrap_or(700) as f32 * k), "StemV" => 80,
                "FontFile2" => archivo, "CIDSet" => cidset,
            });
            let w: Vec<Object> = f.mapa.remapped_gids().map(|g| real(cara.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) as f32 * k)).collect();
            let cid = doc.add_object(dictionary! {
                "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => Object::Name(nombre.clone()),
                "CIDSystemInfo" => dictionary!{"Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0},
                "FontDescriptor" => desc, "DW" => 1000, "W" => vec![Object::Integer(0), Object::Array(w)], "CIDToGIDMap" => "Identity",
            });
            let tu = doc.add_object(Stream::new(Dictionary::new(), cmap_unicode(&f.uso)?.into_bytes()));
            doc.set_object(f.id, dictionary! {
                "Type" => "Font", "Subtype" => "Type0", "BaseFont" => Object::Name(nombre), "Encoding" => "Identity-H",
                "DescendantFonts" => vec![Object::Reference(cid)], "ToUnicode" => tu,
            });
        }
        Ok(())
    }
}

fn cmap_unicode(uso: &BTreeMap<u16, char>) -> Result<String> {
    let mut cm = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    let pares: Vec<_> = uso.iter().collect();
    for t in pares.chunks(100) {
        writeln!(cm, "{} beginbfchar", t.len())?;
        for (g, c) in t {
            let mut b = [0u16; 2];
            let h: String = c.encode_utf16(&mut b).iter().map(|u| format!("{u:04X}")).collect();
            writeln!(cm, "<{g:04X}> <{h}>")?;
        }
        cm.push_str("endbfchar\n");
    }
    cm.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    Ok(cm)
}

/// Añade una imagen al documento. Con `calidad` se guarda como JPEG.
pub fn imagen(doc: &mut Document, im: &DynamicImage, calidad: Option<u8>) -> Result<ObjectId> {
    let (w, h) = im.dimensions();
    let base = |cs: &str| dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => cs, "BitsPerComponent" => 8};
    let mut d = base("DeviceRGB");
    if im.color().has_alpha() {
        let a: Vec<u8> = im.to_rgba8().pixels().map(|p| p[3]).collect();
        if a.iter().any(|v| *v != 255) {
            let mut s = Stream::new(base("DeviceGray"), a);
            s.compress()?;
            d.set("SMask", doc.add_object(s));
        }
    }
    let rgb = im.to_rgb8();
    let s = match calidad {
        Some(q) => {
            let mut b = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, q).encode_image(&rgb)?;
            d.set("Filter", "DCTDecode");
            Stream::new(d, b).with_compression(false)
        }
        None => {
            let mut s = Stream::new(d, rgb.into_raw());
            s.compress()?;
            s
        }
    };
    Ok(doc.add_object(s))
}

/// Contenido que se añade a una página, en coordenadas visuales con origen abajo a la izquierda.
pub struct Capa {
    pub geo: Geo,
    ops: String,
    fuentes: BTreeSet<usize>,
    xobj: Vec<(String, ObjectId)>,
    opac: Vec<f32>,
    mezcla: bool,
    /// Marca la capa para que el editor pueda retirarla al volver a abrir el PDF.
    pub editable: bool,
}

pub struct Letra<'a> {
    pub archivo: &'a str,
    pub tam: f32,
    pub color: [f32; 3],
}

type Borde = Option<([f32; 3], f32)>;

impl Capa {
    pub fn nueva(geo: Geo) -> Capa {
        Capa { geo, ops: String::new(), fuentes: BTreeSet::new(), xobj: vec![], opac: vec![], mezcla: false, editable: false }
    }
    /// Abre un bloque con origen en (x, y), girado `grados` y con opacidad 0–1. Ciérralo con `fin`.
    pub fn inicio(&mut self, x: f32, y: f32, grados: f32, opacidad: f32) {
        let (s, c) = grados.to_radians().sin_cos();
        let _ = writeln!(self.ops, "q {c:.5} {s:.5} {:.5} {c:.5} {x:.3} {y:.3} cm", -s);
        if opacidad < 0.999 {
            let i = self.opac.iter().position(|o| (o - opacidad).abs() < 1e-3).unwrap_or_else(|| {
                self.opac.push(opacidad);
                self.opac.len() - 1
            });
            let _ = writeln!(self.ops, "/G{i} gs");
        }
    }
    /// Lo que se dibuje hasta `fin` oscurece el fondo en vez de taparlo, como un rotulador.
    pub fn multiplicar(&mut self) {
        self.mezcla = true;
        self.ops.push_str("/GM gs\n");
    }
    pub fn poligono(&mut self, puntos: &[(f32, f32)], relleno: [f32; 3]) {
        let t: String = puntos.iter().enumerate().map(|(i, p)| format!("{:.3} {:.3} {} ", p.0, p.1, if i == 0 { "m" } else { "l" })).collect();
        self.pinta(Some(relleno), None, &format!("{t}h"));
    }
    pub fn fin(&mut self) {
        self.ops.push_str("Q\n");
    }
    fn mostrar(&mut self, tramos: Vec<Tramo>, tam: f32) {
        for (i, g, _) in tramos {
            self.fuentes.insert(i);
            let h: String = g.iter().map(|x| format!("{x:04X}")).collect();
            let _ = writeln!(self.ops, "/F{i} {tam:.3} Tf <{h}> Tj");
        }
    }
    pub fn texto(&mut self, doc: &mut Document, p: &mut Pintor, x: f32, y: f32, l: &Letra, texto: &str) -> Result<f32> {
        let tr = p.tramos(doc, l.archivo, texto)?;
        let total: f32 = tr.iter().map(|t| t.2).sum();
        let _ = writeln!(self.ops, "BT {:.4} {:.4} {:.4} rg 1 0 0 1 {x:.3} {y:.3} Tm", l.color[0], l.color[1], l.color[2]);
        self.mostrar(tr, l.tam);
        self.ops.push_str("ET\n");
        Ok(total * l.tam)
    }
    /// Texto invisible que ocupa exactamente `ancho`: la capa buscable del OCR.
    #[allow(clippy::too_many_arguments)]
    pub fn invisible(&mut self, doc: &mut Document, p: &mut Pintor, x: f32, y: f32, tam: f32, ancho: f32, grados: f32, texto: &str) -> Result<()> {
        let tr = p.tramos(doc, "arial.ttf", texto)?;
        // El espacio final separa las palabras al copiar o buscar; no cuenta para el ancho.
        let esp = p.tramos(doc, "arial.ttf", " ")?;
        let natural: f32 = tr.iter().map(|t| t.2).sum::<f32>() * tam;
        if natural <= 0.0 {
            return Ok(());
        }
        let (s, c) = grados.to_radians().sin_cos();
        let _ = writeln!(self.ops, "BT 3 Tr {:.2} Tz {c:.5} {s:.5} {:.5} {c:.5} {x:.3} {y:.3} Tm", (ancho / natural * 100.0).clamp(1.0, 1000.0), -s);
        self.mostrar(tr, tam);
        self.mostrar(esp, tam);
        self.ops.push_str("0 Tr 100 Tz ET\n");
        Ok(())
    }
    pub fn rectangulo(&mut self, x: f32, y: f32, w: f32, h: f32, relleno: Option<[f32; 3]>, borde: Borde) {
        self.pinta(relleno, borde, &format!("{x:.3} {y:.3} {w:.3} {h:.3} re"));
    }
    pub fn elipse(&mut self, x: f32, y: f32, w: f32, h: f32, relleno: Option<[f32; 3]>, borde: Borde) {
        let (cx, cy, a, b, k) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, 0.552_284_8);
        let mut t = format!("{:.3} {cy:.3} m ", cx + a);
        for (i, j) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let (p, q, r) = if i * j > 0.0 {
                ((cx + i * a, cy + j * b * k), (cx + i * a * k, cy + j * b), (cx, cy + j * b))
            } else {
                ((cx + i * a * k, cy + j * b), (cx + i * a, cy + j * b * k), (cx + i * a, cy))
            };
            let _ = write!(t, "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ", p.0, p.1, q.0, q.1, r.0, r.1);
        }
        self.pinta(relleno, borde, &format!("{t}h"));
    }
    pub fn trazo(&mut self, puntos: &[(f32, f32)], color: [f32; 3], grosor: f32) {
        if puntos.len() < 2 {
            return;
        }
        let mut t = String::new();
        for (i, (x, y)) in puntos.iter().enumerate() {
            let _ = write!(t, "{x:.3} {y:.3} {} ", if i == 0 { "m" } else { "l" });
        }
        self.pinta(None, Some((color, grosor)), &t);
    }
    fn pinta(&mut self, relleno: Option<[f32; 3]>, borde: Borde, camino: &str) {
        self.ops.push_str("q 1 J 1 j ");
        if let Some(c) = relleno {
            let _ = write!(self.ops, "{:.4} {:.4} {:.4} rg ", c[0], c[1], c[2]);
        }
        if let Some((c, g)) = borde {
            let _ = write!(self.ops, "{:.4} {:.4} {:.4} RG {g:.3} w ", c[0], c[1], c[2]);
        }
        let fin = match (relleno.is_some(), borde.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            _ => "n",
        };
        let _ = writeln!(self.ops, "{camino} {fin} Q");
    }
    pub fn imagen(&mut self, id: ObjectId, x: f32, y: f32, w: f32, h: f32) {
        let i = self.xobj.iter().position(|o| o.1 == id).unwrap_or_else(|| {
            self.xobj.push((format!("I{}", self.xobj.len()), id));
            self.xobj.len() - 1
        });
        let _ = writeln!(self.ops, "q {w:.3} 0 0 {h:.3} {x:.3} {y:.3} cm /I{i} Do Q");
    }

    /// Convierte la capa en un Form XObject.
    pub fn objeto(self, doc: &mut Document, p: &Pintor, matriz: [f32; 6]) -> ObjectId {
        let mut f = Dictionary::new();
        for i in &self.fuentes {
            f.set(format!("F{i}"), p.fuentes[*i].id);
        }
        let mut x = Dictionary::new();
        for (n, id) in &self.xobj {
            x.set(n.as_str(), *id);
        }
        let mut g = Dictionary::new();
        for (i, o) in self.opac.iter().enumerate() {
            g.set(format!("G{i}"), dictionary! {"Type" => "ExtGState", "ca" => real(*o), "CA" => real(*o)});
        }
        if self.mezcla {
            g.set("GM", dictionary! {"Type" => "ExtGState", "BM" => "Multiply"});
        }
        doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form", "BBox" => arr(&[0.0, 0.0, self.geo.ancho(), self.geo.alto()]), "Matrix" => arr(&matriz),
                "Resources" => dictionary!{"Font" => f, "XObject" => x, "ExtGState" => g},
            },
            self.ops.into_bytes(),
        ))
    }

    /// Coloca la capa encima o debajo del contenido de la página.
    pub fn aplicar(self, doc: &mut Document, p: &mut Pintor, pagina: ObjectId, debajo: bool) -> Result<()> {
        if self.ops.is_empty() {
            return Ok(());
        }
        let m = self.geo.matriz();
        let mut dic = Dictionary::new();
        let editable = self.editable;
        p.contador += 1;
        let n = format!("LPdf{}x{}", p.contador, doc.max_id);
        if editable {
            dic.set(crate::apuntes::CAPA, Object::Name(n.as_bytes().to_vec()));
        }
        let id = self.objeto(doc, p, m);
        doc.add_xobject(pagina, n.as_bytes(), id)?;
        let orden = format!("q /{n} Do Q\n");
        let viejos: Vec<Object> = doc.get_page_contents(pagina).into_iter().map(Object::Reference).collect();
        let (antes, despues) = if debajo { (format!("{orden}q\n"), "\nQ\n".to_string()) } else { ("q\n".to_string(), format!("\nQ\n{orden}")) };
        let a = doc.add_object(Stream::new(dic.clone(), antes.into_bytes()));
        let d = doc.add_object(Stream::new(dic, despues.into_bytes()));
        let mut c = vec![Object::Reference(a)];
        c.extend(viejos);
        c.push(Object::Reference(d));
        doc.get_dictionary_mut(pagina)?.set("Contents", c);
        Ok(())
    }
}

/// Documento nuevo y vacío.
pub fn documento() -> Document {
    let mut doc = Document::with_version("1.7");
    let pags = doc.add_object(dictionary! {"Type" => "Pages", "Kids" => Vec::<Object>::new(), "Count" => 0});
    let cat = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pags});
    doc.trailer.set("Root", cat);
    doc
}

pub fn anadir_pagina(doc: &mut Document, w: f32, h: f32) -> Result<ObjectId> {
    let pags = doc.catalog()?.get(b"Pages")?.as_reference()?;
    let id = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pags, "MediaBox" => arr(&[0.0, 0.0, w, h]), "Resources" => Dictionary::new()});
    let d = doc.get_dictionary_mut(pags)?;
    let n = d.get(b"Count")?.as_i64()? + 1;
    d.get_mut(b"Kids")?.as_array_mut()?.push(id.into());
    d.set("Count", n);
    Ok(id)
}
