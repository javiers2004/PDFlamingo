// Editor de apuntes: texto, imágenes, audio, enlaces, notas, subrayados, dibujo, tablas, fórmulas, páginas e índice.
import { CLIC, NOMBRE, importar, movil, h, vaciar, boton, icono, orden, aviso, mensaje, segura, confirmar, dialogo, elegir, elegirCualquiera, nombre, ext, esPdf, IMAGENES, puede } from './nucleo.js';
import { botones, campo, casilla, color, lista, numero, texto, historial, formulario, recoger } from './opciones.js';
import { FUENTES } from './catalogo.js';
import { Editor, guardarImagen, verImagen } from './editor.js';
import { acciones, repetir } from './avanzadas.js';
import { recortar } from './trazos.js';

const AUDIO = ['mp3', 'm4a', 'aac', 'wav', 'ogg', 'oga', 'opus', 'flac', 'webm', 'wma'];
const PLANTILLAS = [['blanca', 'En blanco'], ['rayas', 'Rayas'], ['cuadricula', 'Cuadrícula'], ['puntos', 'Puntos'], ['cornell', 'Cornell'], ['pentagrama', 'Pentagrama'], ['milimetrada', 'Milimetrada']];
const FLUOR = ['#ffe14d', '#8ef08e', '#8fd3ff', '#ffa6d2', '#ffbe6b'];
const TINTAS = ['#111111', '#1f4fa8', '#c8342c', '#24763f', '#7441b0'];
const PAPEL = ['#fff3a1', '#d4f5c8', '#cfe8ff', '#ffd9ea', '#ffffff'];
const MODOS = [['resaltar', 'Resaltar'], ['subrayar', 'Subrayar'], ['tachar', 'Tachar'], ['ondulado', 'Ondulado']];
export const NOMBRES = { texto: 'Texto', imagen: 'Imagen', trazo: 'Dibujo', resaltado: 'Zona resaltada', rectangulo: 'Rectángulo', elipse: 'Elipse', linea: 'Línea', flecha: 'Flecha', audio: 'Audio', adjunto: 'Archivo adjunto', nota: 'Comentario', enlace: 'Enlace', marcatexto: 'Texto marcado', tabla: 'Tabla' };
const ESTILO = { texto: 'texto', trazo: 'lapiz', rotulador: 'rotulador', marcar: 'marcar', rectangulo: 'forma', elipse: 'forma', linea: 'forma', flecha: 'forma' };
/** [modo, nombre, icono, tecla] */
const UTILES = [
  ['marcar', 'Marcar texto', 'M8 14l8-9 4 3.5-8 9H8zM5 21h14', 'm'], ['texto', 'Texto', 'M5 6V4h14v2M12 4v16M9 20h6', 't'], ['trazo', 'Lápiz', 'M4 20l1-4L16 5l3 3L8 19zM14 7l3 3', 'l'],
  ['rotulador', 'Rotulador a mano alzada', 'M9 15l-3 3 1 2h4l2-2M9 15l8-11 4 3-8 11zM3 21h4', 'r'], ['borrador', 'Borrar trazos', 'M8 20l-5-5L13 5l7 7-8 8zM8 10l7 7M12 20h9', 'b'],
  ['rectangulo', 'Rectángulo', 'M4 6h16v12H4z'], ['elipse', 'Elipse', 'M12 5c5 0 9 3 9 7s-4 7-9 7-9-3-9-7 4-7 9-7z'], ['linea', 'Línea', 'M5 19L19 5'], ['flecha', 'Flecha', 'M5 19L19 5M11 5h8v8'], ['tapar', 'Tapar con blanco', 'M4 8h16v8H4zM8 12h8'],
];
const IC = {
  postit: 'M4 4h16v10l-6 6H4zM20 14h-6v6', nota: 'M4 5h16v11H10l-4 4v-4H4zM8 9h8M8 12h5', imagen: 'M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15.5 9.5v.1', audio: 'M9 18V6l10-2v12M9 18a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0zM19 16a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0z',
  grabar: 'M12 3a3 3 0 013 3v5a3 3 0 01-6 0V6a3 3 0 013-3zM6 11a6 6 0 0012 0M12 17v4M9 21h6', enlace: 'M10 14a4 4 0 005.7 0l3-3A4 4 0 0013 5.3l-1 1M14 10a4 4 0 00-5.7 0l-3 3A4 4 0 0011 18.7l1-1', adjunto: 'M19 11l-7.5 7.5a4.5 4.5 0 01-6.4-6.4L13 4.3a3 3 0 014.3 4.3l-7.8 7.8a1.5 1.5 0 01-2.1-2.1L14 7.7',
  tabla: 'M4 5h16v14H4zM4 10h16M4 14.5h16M10 5v14', formula: 'M18 5H7l6 7-6 7h11', pegatina: 'M12 3a9 9 0 100 18 9 9 0 000-18zM9 10v.1M15 10v.1M8.5 14.5c1.8 2.3 5.2 2.3 7 0', indice: 'M4 6h2M9 6h11M4 12h2M9 12h11M4 18h2M9 18h11',
};
const EMOJIS = '⭐ ❗ ❓ ✅ ❌ 💡 📌 🔥 ⚠️ 👉 👀 🧠 📚 📝 📖 🎯 🏆 🚩 ⏰ 📅 🔍 🔑 🔗 💬 👍 👎 👏 🙂 😅 😍 🤔 😴 🎉 ❤️ 💯 ➕ ➖ ➗ ✖️ ♾️ ⬆️ ⬇️ ⬅️ ➡️ 🔁 🧪 🔬 🧬 🧮 📐 🌍 💻 🎵 🎨 ⚖️ 🏛️ 💊 ⚽'.split(' ');
const FORMULAS = [['a/b', '\\frac{a}{b}'], ['√x', '\\sqrt{x}'], ['xⁿ', 'x^{n}'], ['xᵢ', 'x_{i}'], ['Σ', '\\sum_{i=1}^{n} '], ['∫', '\\int_{a}^{b} '], ['lím', '\\lim_{x \\to \\infty} '], ['∂', '\\frac{\\partial f}{\\partial x}'], ['Matriz', '\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}'], ['Sistema', '\\begin{cases} x + y = 1 \\\\ x - y = 0 \\end{cases}'], ['→', '\\rightarrow '], ['⇒', '\\Rightarrow '], ['≤', '\\leq '], ['≠', '\\neq '], ['≈', '\\approx '], ['·', '\\cdot '], ['∞', '\\infty '], ['π', '\\pi '], ['α', '\\alpha '], ['β', '\\beta '], ['Δ', '\\Delta '], ['λ', '\\lambda '], ['θ', '\\theta '], ['Ω', '\\Omega '], ['∈', '\\in '], ['ℝ', '\\mathbb{R}'], ['Texto', '\\text{texto}']];

const mmss = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
export const destinoEnlace = e => e?.tipo === 'pagina' ? `Página ${e.pagina}` : e?.tipo === 'archivo' ? e.ruta || '' : e?.url || '';
const cargarImg = src => new Promise((ok, mal) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => mal('No se puede leer la imagen'); i.src = src; });

/** Reproductor de un audio. `pedir` devuelve los bytes. Hay que llamar a `soltar` al quitarlo. */
export function reproductor(pedir, tipo) {
  const a = h('audio', { controls: true });
  let url = null, vivo = true;
  pedir().then(b => {
    if (vivo) a.src = url = URL.createObjectURL(new Blob([b], { type: { mp3: 'audio/mpeg', m4a: 'audio/mp4', aac: 'audio/aac', wav: 'audio/wav', flac: 'audio/flac', webm: 'audio/webm' }[tipo] || 'audio/ogg' }));
  }).catch(e => aviso(mensaje(e), true));
  a.onerror = () => vivo && url && a.replaceWith(h('p.nota', 'Este formato de audio no se puede oír aquí. Ábrelo con otro programa.'));
  a.soltar = () => { vivo = false; a.pause(); if (url) URL.revokeObjectURL(url); };
  return a;
}

const muestras = (l, valor, f, titulo) => {
  const n = h('div.muestras', { role: 'group', 'aria-label': titulo });
  const otro = color(valor || '#000000', c => { f(c); marcar(c); });
  otro.title = 'Otro color';
  const marcar = v => n.querySelectorAll('button').forEach((b, i) => b.setAttribute('aria-pressed', String(l[i] === v)));
  n.append(...l.map(c => h('button', { type: 'button', style: `background:${c}`, 'aria-label': `${titulo} ${c}`, onclick: () => { f(c); marcar(c); otro.value = c; } })), otro);
  marcar(valor);
  return n;
};

export function editar(S) {
  const a = S.archivos[0], T = a.taller, reemplazable = !movil && !T.firmado && !a.clave;
  let doc = { ruta: T.base, paginas: a.paginas, clave: null, nombre: a.nombre };
  let indice = T.indice, indiceTocado = false, grabadora = null, limpio;
  let origen = a.ruta, mismo = T.propio && reemplazable;
  const est = { texto: { color: '#111111', tam: 14, familia: 'Arial' }, forma: { color: '#c8342c', grosor: 2 }, lapiz: { color: '#1f4fa8', grosor: 2 }, rotulador: { color: FLUOR[0], grosor: 14 }, marcar: { color: FLUOR[0], modo: 'resaltar' } };
  const nuevo = t => ({
    texto: { tipo: 'texto', clic: true, texto: 'Texto', w: 200, h: 18, giro: 0, opacidad: 100, ...est.texto },
    postit: { tipo: 'texto', clic: true, texto: 'Nota', w: 150, h: 32, giro: 0, opacidad: 100, familia: est.texto.familia, tam: 13, color: '#222222', relleno: PAPEL[0], margen: 8 },
    nota: { tipo: 'nota', clic: true, texto: '', w: 22, h: 22, color: '#ffd23f' },
    rectangulo: { tipo: 'rectangulo', giro: 0, opacidad: 100, ...est.forma }, elipse: { tipo: 'elipse', giro: 0, opacidad: 100, ...est.forma },
    linea: { tipo: 'linea', opacidad: 100, ...est.forma }, flecha: { tipo: 'flecha', opacidad: 100, ...est.forma },
    trazo: { tipo: 'trazo', opacidad: 100, seguir: true, ...est.lapiz }, rotulador: { tipo: 'trazo', rotulador: true, opacidad: 100, seguir: true, ...est.rotulador },
    tapar: { tipo: 'rectangulo', color: '#ffffff', relleno: '#ffffff', grosor: 0, opacidad: 100 },
    enlace: { tipo: 'enlace', color: '#1f63b0', borde: false, enlace: { tipo: 'web', url: '' } },
  })[t];

  const util = {}, grabacion = h('div.grupo.grabando', { hidden: true });
  const barra = h('div.grupo.utiles', UTILES.map(([k, t, ic, tecla]) => util[k] = boton(ic, t + (tecla ? ` (${tecla.toUpperCase()})` : ''), () => ed.herramienta(ed.modo === k ? null : k), { 'aria-pressed': 'false' })), historial(() => ed), grabacion);
  const prop = h('div.columna');
  let alCerrarPanel = null;
  const panel = (...n) => { alCerrarPanel?.(); alCerrarPanel = null; vaciar(prop, n); };

  const ed = new Editor(doc, {
    barra, nuevo,
    alSeleccionar: el => ver(el), anclado: el => el.tipo === 'marcatexto',
    alCambiar: () => S.ocupado = ed.foto !== limpio || !!grabadora,
    alModo: m => { for (const k in util) util[k].setAttribute('aria-pressed', String(k === m)); if (m) verUtil(m); else if (!ed.sel) ver(null); },
    pulsar: (e, n, m) => m === 'borrador' ? ed.borrador(e, n) : m === 'marcar' ? marcar(e, n) : false,
    alColocar: el => { if (el.tipo === 'nota' || el.tipo === 'enlace') prop.querySelector('textarea,input[type=text]')?.focus(); },
    alDoble: el => {
      if (el.tipo === 'tabla') editarTabla(el);
      else if (el.tex) editarFormula(el);
      else if (el.tipo === 'audio') prop.querySelector('audio')?.play();
      else if (el.tipo === 'nota') prop.querySelector('textarea')?.focus();
      else return false;
      return true;
    },
    insignia: el => el.enlace && el.tipo !== 'enlace' && h('i.insignia', icono(IC.enlace, 24)),
    titulo: el => [el.nombre, ['nota', 'audio', 'adjunto', 'marcatexto'].includes(el.tipo) && el.texto, destinoEnlace(el.enlace)].filter(Boolean).join('\n'),
    estado: () => ({ ruta: doc.ruta, paginas: doc.paginas, indice, indiceTocado }),
    restaurar: x => { ({ indice, indiceTocado } = x); if (x.ruta !== doc.ruta) { doc = { ...doc, ruta: x.ruta, paginas: x.paginas }; ed.recargar(doc); ajenas(); } },
  });
  ed.els = T.elementos.filter(e => e.tipo in NOMBRES && e.pagina >= 1 && e.pagina <= doc.paginas.length).map(e => ({ ...e, ...(e.imagen && { imagen: guardarImagen(e.imagen) }), id: /^e\d+$/.test(e.id) ? e.id : ed.idNuevo() }));
  ed.pintar();
  limpio = ed.foto = ed.instantanea();

  // ---------- Anotaciones que ya traía el PDF ----------
  async function ajenas() {
    const { ruta } = doc, l = await orden('anotaciones', { ruta, clave: null }).catch(() => []);
    if (ruta !== doc.ruta) return;
    ed.v.zona.querySelectorAll('.ajena').forEach(n => n.remove());
    for (const x of l) {
      ed.v.capas[x.pagina]?.prepend(h('button.ajena', { type: 'button', title: x.texto || destinoEnlace(x.enlace) || x.nombre || NOMBRES[x.tipo], style: `left:${x.x}px;top:${x.y}px;width:${x.w}px;height:${x.h}px`,
        onpointerdown: e => { if (!ed.modo) e.stopPropagation(); }, onclick: () => { if (ed.modo) return; ed.elegir(null); verAjena(x); } }));
    }
  }
  const cambiarAjena = async (x, t) => { const ruta = await orden('taller_anotacion', { base: doc.ruta, id: x.id, texto: t }); doc = { ...doc, ruta }; ed.recargar(doc); ed.guardar(); ajenas(); ver(null); };
  function verAjena(x) {
    const t = h('textarea', { rows: 4, value: x.texto }), comenta = x.tipo !== 'enlace';
    panel(h('h3', `${NOMBRES[x.tipo]} del documento`), h('p.suave', 'Ya estaba en el PDF antes de abrirlo aquí.'), x.enlace && h('p.url', destinoEnlace(x.enlace)), x.nombre && h('p.url', x.nombre),
      comenta && campo('Comentario', t), h('div.fila', comenta && h('button', { onclick: segura(() => cambiarAjena(x, t.value)) }, 'Cambiar texto'), h('button', { onclick: segura(() => cambiarAjena(x, null)) }, 'Eliminar')));
  }
  ajenas();

  // ---------- Marcar texto ----------
  const pal = {};
  const palabras = n => pal[doc.ruta + n] ||= orden('palabras', { ruta: doc.ruta, n, clave: null });
  const cercana = (ws, [x, y]) => {
    let m = 0, d = Infinity;
    ws.forEach((w, i) => { const v = Math.max(w.y - y, y - w.y - w.h, 0) * 4 + Math.max(w.x - x, x - w.x - w.w, 0); if (v < d) { d = v; m = i; } });
    return m;
  };
  /** Junta las palabras seguidas de una misma línea en una sola zona. */
  const zonasDe = ws => ws.reduce((r, w) => {
    const u = r.at(-1);
    if (u && Math.abs(u.base - w.base) < w.h * 0.4 && w.x > u.x) { const y = Math.min(u.y, w.y); u.h = Math.max(u.y + u.h, w.y + w.h) - y; u.y = y; u.w = Math.max(u.w, w.x + w.w - u.x); } else r.push({ x: w.x, y: w.y, w: w.w, h: w.h, base: w.base });
    return r;
  }, []).map(({ base, ...z }) => z);
  function marcar(e, n) {
    const ini = ed.v.punto(e, n), el = { id: ed.idNuevo(), tipo: 'marcatexto', pagina: n, texto: '', ...est.marcar };
    let fin = ini, ws = null, soltado = false;
    const pintar = () => {
      if (!ws?.length) return;
      const [i, j] = [cercana(ws, ini), cercana(ws, fin)].sort((p, q) => p - q), z = zonasDe(ws.slice(i, j + 1));
      const x = Math.min(...z.map(q => q.x)), y = Math.min(...z.map(q => q.y));
      Object.assign(el, { zonas: z, x, y, w: Math.max(...z.map(q => q.x + q.w)) - x, h: Math.max(...z.map(q => q.y + q.h)) - y });
      ed.pintarEl(el);
    };
    const acabar = () => {
      if (!soltado || !ws) return;
      if (!ws.length) return aviso('Esta página no tiene texto que se pueda seleccionar. Usa el rotulador, o pasa antes OCR PDF', true);
      pintar(); ed.borrarNodo(el); ed.anadir(el, false);
    };
    palabras(n).then(l => { ws = l; soltado ? acabar() : pintar(); }).catch(x => aviso(mensaje(x), true));
    ed.seguir(ev => { fin = ed.v.punto(ev, n); pintar(); }, ev => { if (ev.type === 'pointerup') fin = ed.v.punto(ev, n); soltado = true; acabar(); });
    return true;
  }

  // ---------- Insertar ----------
  const reducir = async src => {  // una foto de móvil no necesita más de 2400 px
    const i = await cargarImg(src), k = 2400 / Math.max(i.naturalWidth, i.naturalHeight);
    if (k >= 1) return [src, i.naturalWidth, i.naturalHeight];
    const c = h('canvas', { width: Math.round(i.naturalWidth * k), height: Math.round(i.naturalHeight * k) });
    c.getContext('2d').drawImage(i, 0, 0, c.width, c.height);
    return [c.toDataURL('image/jpeg', 0.9), c.width, c.height];
  };
  const ponerImagen = async src => {
    const [s, w, al] = await reducir(src), p = ed.pag(ed.v.actual), k = Math.min(1, p.w * 0.5 / w, p.h * 0.5 / al);
    ed.anadirAlCentro({ tipo: 'imagen', imagen: guardarImagen(s), w: w * k, h: al * k, giro: 0, opacidad: 100 });
  };
  const ponerAudio = r => ed.anadirAlCentro({ tipo: 'audio', archivo: r, nombre: nombre(r), texto: '', w: 28, h: 28, color: '#c8342c' });
  const ponerAdjunto = r => ed.anadirAlCentro({ tipo: 'adjunto', archivo: r, nombre: nombre(r), texto: '', w: 24, h: 28, color: '#1f63b0' });
  const deArchivo = async r => IMAGENES.includes(ext(r)) ? ponerImagen(await orden('leer_imagen', { ruta: r })) : AUDIO.includes(ext(r)) ? ponerAudio(r) : ponerAdjunto(r);
  const ponerTexto = t => { const { clic, ...b } = nuevo('texto'); ed.ajustarTexto(ed.anadirAlCentro({ ...b, texto: t, w: 280 })); };
  const pegatina = async () => {
    const x = await dialogo('Pegatinas', c => h('div.emojis', EMOJIS.map(x => h('button', { type: 'button', onclick: () => c(x) }, x))), 'ancho');
    if (!x) return;
    const l = h('canvas', { width: 320, height: 320 }), k = l.getContext('2d');
    k.font = '220px "Segoe UI Emoji","Apple Color Emoji","Noto Color Emoji",sans-serif'; k.textAlign = 'center'; k.textBaseline = 'middle'; k.fillText(x, 160, 170);
    const r = recortar(l);
    if (r) ed.anadirAlCentro({ tipo: 'imagen', imagen: guardarImagen(r.src), w: 36, h: 36 * r.h / r.w, giro: 0, opacidad: 100 });
  };

  // ---------- Grabación ----------
  const grabar = segura(async () => {
    if (grabadora) return grabadora.parar();
    let micro;
    try { micro = await navigator.mediaDevices.getUserMedia({ audio: true }); } catch { throw 'No se puede usar el micrófono. Comprueba que está conectado y que ' + NOMBRE + ' tiene permiso para usarlo' + (puede.sistema === 'windows' ? ' (Configuración > Privacidad > Micrófono)' : ''); }
    const mime = ['audio/mp4;codecs=mp4a.40.2', 'audio/mp4', 'audio/webm;codecs=opus'].find(x => MediaRecorder.isTypeSupported(x));
    const r = new MediaRecorder(micro, { mimeType: mime, audioBitsPerSecond: 64000 }), trozos = [], inicio = Date.now();
    const tiempo = h('span', '0:00'), reloj = setInterval(() => tiempo.textContent = mmss((Date.now() - inicio) / 1000), 500);
    const cortar = () => { clearInterval(reloj); micro.getTracks().forEach(t => t.stop()); grabadora = null; grabacion.hidden = true; };
    r.ondataavailable = e => trozos.push(e.data);
    r.onstop = segura(async () => {
      if (!grabadora) return;  // se salió del editor
      cortar();
      const ext = mime.includes('mp4') ? 'm4a' : 'webm', b = new Blob(trozos);
      // Android no admite datos binarios en una llamada: van por trozos, como cualquier otro archivo.
      ponerAudio(movil ? await importar(new File([b], 'Grabación.' + ext)) : await orden('taller_grabacion', new Uint8Array(await b.arrayBuffer()), { headers: { ext } }));
    });
    grabadora = { parar: () => r.stop(), tirar: () => { cortar(); r.stop(); } };
    r.start(5000);
    vaciar(grabacion, h('i'), tiempo, h('button', { type: 'button', onclick: grabar }, 'Detener'));
    grabacion.hidden = false; S.ocupado = true;
    if (!ed.sel && !ed.modo) ver(null);
    aviso('Grabando. Puedes seguir tomando apuntes: al detenerla, el audio se coloca en la página que estés viendo');
  });

  // ---------- Tabla ----------
  const medirTabla = el => {
    const c = ed.nodoDe(el).firstChild;
    c.style.height = 'auto';
    for (const r of c.rows) r.style.height = 'auto';
    el.altos = [...c.rows].map(r => r.offsetHeight); el.h = el.altos.reduce((x, y) => x + y, 0);
    ed.pintarEl(el); ed.guardar();
  };
  async function editarTabla(el) {
    const f = el ? structuredClone(el.filas) : [['', '', ''], ['', '', ''], ['', '', '']];
    let cab = el?.cabecera ?? true;
    const ok = await dialogo('Tabla', c => {
      const t = h('table.rejilla');
      const pintar = () => vaciar(t, f.map((r, i) => h('tr', r.map((v, j) => h('td', h('textarea', { rows: 1, value: v, 'aria-label': `Fila ${i + 1}, columna ${j + 1}`, oninput: e => r[j] = e.target.value }))))));
      const b = (t, g, puede) => h('button', { type: 'button', onclick: () => { if (puede()) { g(); pintar(); } } }, t);
      pintar();
      return [h('div.fila.envuelve', b('+ Fila', () => f.push(f[0].map(() => '')), () => f.length < 40), b('− Fila', () => f.pop(), () => f.length > 1), b('+ Columna', () => f.forEach(r => r.push('')), () => f[0].length < 12), b('− Columna', () => f.forEach(r => r.pop()), () => f[0].length > 1), casilla('Primera fila como títulos', cab, v => cab = v)),
        h('div.desliza', t), h('footer', h('button', { type: 'button', onclick: () => c() }, 'Cancelar'), h('button.primario', { type: 'button', onclick: () => c(true) }, 'Aceptar'))];
    }, 'ancho');
    if (!ok) return;
    if (el) Object.assign(el, { filas: f, cabecera: cab });
    else el = ed.anadirAlCentro({ tipo: 'tabla', filas: f, cabecera: cab, tam: 11, familia: 'Arial', color: '#111111', w: Math.min(ed.pag(ed.v.actual).w - 80, f[0].length * 110), h: f.length * 20, opacidad: 100, giro: 0 });
    ed.pintarEl(el); medirTabla(el); ver(el);
  }

  // ---------- Fórmula ----------
  async function editarFormula(el) {
    let tex = el?.tex || '', tinta = el?.tinta || '#111111', mathml = '', vez = 0;
    const ok = await dialogo('Fórmula', c => {
      const vista = h('div.formula', { style: `color:${tinta}` }), fallo = h('small.malo');
      const ver = async () => {
        tex = t.value;
        const yo = ++vez;
        if (!tex.trim()) { mathml = fallo.textContent = ''; return vaciar(vista); }
        try { const m = await orden('formula', { tex }); if (yo === vez) { vista.innerHTML = mathml = m; fallo.textContent = ''; } } catch (e) { if (yo === vez) { mathml = ''; fallo.textContent = mensaje(e); } }
      };
      const t = h('textarea', { rows: 3, value: tex, spellcheck: false, autofocus: true, placeholder: 'Por ejemplo: E = mc^2', 'aria-label': 'Fórmula en LaTeX', oninput: ver });
      ver();
      return [t, h('div.fichas', FORMULAS.map(([n, x]) => h('button', { type: 'button', title: x, onclick: () => { t.setRangeText(x, t.selectionStart, t.selectionEnd, 'end'); t.focus(); ver(); } }, n))), vista, fallo, campo('Color', muestras(TINTAS, tinta, v => { tinta = v; vista.style.color = v; }, 'Color')),
        h('footer', h('button', { type: 'button', onclick: () => c() }, 'Cancelar'), h('button.primario', { type: 'button', onclick: () => mathml ? c(true) : aviso('Escribe una fórmula válida', true) }, 'Aceptar'))];
    }, 'ancho');
    if (!ok) return;
    const r = await dibujarFormula(mathml, tinta), k = el ? el.w / (el.base || el.w) : 1;
    const datos = { imagen: guardarImagen(r.src), tex, tinta, base: r.w, w: r.w * k, h: r.h * k };
    if (!el) return void ed.anadirAlCentro({ tipo: 'imagen', giro: 0, opacidad: 100, ...datos });
    ed.cambiar(el, datos); ver(el);
  }

  // ---------- Páginas e índice ----------
  const paginas = segura(async (accion, n, plantilla = '') => {
    const d = accion === 'quitar' ? -1 : 1, ruta = await orden('taller_paginas', { base: doc.ruta, accion, n, plantilla });
    const info = await orden('info_pdf', { ruta, clave: null });
    const nueva = p => p > n ? p + d : p, fuera = p => d < 0 && p === n;
    ed.els = ed.els.filter(e => !fuera(e.pagina) && !(e.tipo === 'enlace' && e.enlace?.tipo === 'pagina' && fuera(e.enlace.pagina)));
    for (const e of ed.els) {
      e.pagina = nueva(e.pagina);
      if (e.enlace?.tipo !== 'pagina') continue;
      if (fuera(e.enlace.pagina)) delete e.enlace; else e.enlace = { ...e.enlace, pagina: nueva(e.enlace.pagina) };
    }
    if (d < 0 && indice.some(x => fuera(x.pagina))) indiceTocado = true;
    indice = indice.filter(x => !fuera(x.pagina)).map(x => ({ ...x, pagina: nueva(x.pagina) }));
    doc = { ...doc, ruta, paginas: info.paginas };
    ed.recargar(doc, d < 0 ? Math.min(n, info.paginas.length) : n + 1);
    ed.guardar(); ajenas(); ver(null);
  });
  const quitarPagina = async () => {
    const n = ed.v.actual;
    if (doc.paginas.length < 2) return aviso('El documento tiene que conservar alguna página', true);
    if (await confirmar('¿Eliminar la página?', `Se quitará la página ${n} con todo lo que tiene. Puedes deshacerlo después.`, 'Eliminar')) paginas('quitar', n);
  };
  const editarIndice = async () => {
    const l = structuredClone(indice);
    const ok = await dialogo('Índice del documento', c => {
      const n = h('div.lista-indice');
      const pintar = foco => {
        vaciar(n, l.length ? l.map((x, i) => h('div.fila', { style: `padding-left:${(x.nivel - 1) * 22}px` }, texto(x.titulo, v => x.titulo = v, { 'aria-label': 'Título' }), h('span.suave', 'pág.'), h('span.corto', numero(x.pagina, v => x.pagina = v, { min: 1, max: doc.paginas.length })),
          boton('izq', 'Subir de nivel', () => { x.nivel = Math.max(1, x.nivel - 1); pintar(); }), boton('der', 'Bajar de nivel', () => { x.nivel = Math.min(6, x.nivel + 1); pintar(); }), boton('papelera', 'Quitar', () => { l.splice(i, 1); pintar(); }))) : h('p.suave', 'El índice aparece al lado del PDF y sirve para saltar de un tema a otro.'));
        if (foco != null) { const i = n.children[foco]?.querySelector('input'); i?.focus(); i?.select(); }
      };
      pintar();
      return [h('div.fila.envuelve', h('button', { type: 'button', onclick: () => { const p = ed.v.actual; let i = l.findIndex(x => x.pagina > p); if (i < 0) i = l.length; l.splice(i, 0, { titulo: `Página ${p}`, pagina: p, nivel: 1 }); pintar(i); } }, 'Añadir la página actual'),
        h('button', { type: 'button', onclick: segura(async () => { const t = await orden('indice_detectar', { ruta: doc.ruta, clave: null }); if (!t.length) throw 'No se distinguen títulos en el texto'; l.splice(0, l.length, ...t); pintar(); }) }, 'Detectar los títulos')), n,
        h('footer', h('button', { type: 'button', onclick: () => c() }, 'Cancelar'), h('button.primario', { type: 'button', onclick: () => c(true) }, 'Aceptar'))];
    }, 'ancho');
    if (!ok) return;
    indice = l.filter(x => x.titulo.trim()); indiceTocado = true; ed.guardar();
  };

  // ---------- Panel ----------
  const varios = exts => async () => { for (const r of await elegir(exts)) await deArchivo(r); };
  const INSERTAR = [
    ['Texto', UTILES[1][2], () => ed.herramienta('texto')], ['Nota adhesiva', IC.postit, () => ed.herramienta('postit')], ['Comentario', IC.nota, () => ed.herramienta('nota')], ['Imagen', IC.imagen, varios(IMAGENES)],
    ['Audio', IC.audio, varios(AUDIO)], ['Grabar audio', IC.grabar, grabar], ['Enlace', IC.enlace, () => ed.herramienta('enlace')], ['Archivo adjunto', IC.adjunto, async () => { const r = await elegirCualquiera(); if (r) ponerAdjunto(r); }],
    ['Tabla', IC.tabla, () => editarTabla()], ['Fórmula', IC.formula, () => editarFormula()], ['Pegatina', IC.pegatina, pegatina], ['Índice', IC.indice, editarIndice],
  ].filter(x => x[0] !== 'Grabar audio' || navigator.mediaDevices?.getUserMedia && window.MediaRecorder);
  let modelo = 'blanca';
  const apariencia = (el, f) => {  // el: elemento o estilo de la herramienta
    const tinta = l => campo('Color', muestras(l || TINTAS, el.color, v => f({ color: v }), 'Color'));
    const grosor = () => campo('Grosor', numero(el.grosor, v => f({ grosor: v }), { min: 0, max: 60, paso: 0.5 }));
    switch (el.tipo) {
      case 'texto': return [h('div.dos', campo('Letra', lista(FUENTES, el.familia, v => f({ familia: v }))), campo('Tamaño', numero(el.tam, v => f({ tam: v }), { min: 4, max: 300 }))), tinta(),
        h('div.fila', [['negrita', 'N', 'Negrita'], ['cursiva', 'C', 'Cursiva'], ['subrayado', 'S', 'Subrayado']].map(([k, t, n]) => h('button.alterna.f-' + k, { type: 'button', title: n, 'aria-label': n, 'aria-pressed': String(!!el[k]), onclick: e => { const v = e.currentTarget.getAttribute('aria-pressed') !== 'true'; e.currentTarget.setAttribute('aria-pressed', String(v)); f({ [k]: v }); } }, t)),
          el.id && botones([['izquierda', 'Izq.'], ['centro', 'Centro'], ['derecha', 'Der.']], el.alinear || 'izquierda', v => f({ alinear: v }), 'Alineación')),
        el.id && [casilla('Fondo de color', !!el.relleno, v => { f({ relleno: v ? PAPEL[0] : null, margen: v ? 8 : 0 }); ver(el); }), el.relleno && muestras(PAPEL, el.relleno, v => f({ relleno: v }), 'Fondo')]];
      case 'imagen': return el.tex && h('button', { onclick: () => editarFormula(el) }, 'Cambiar la fórmula');
      case 'tabla': return [h('button', { onclick: () => editarTabla(el) }, 'Cambiar el contenido'), h('div.dos', campo('Letra', lista(FUENTES, el.familia, v => { f({ familia: v }); medirTabla(el); })), campo('Tamaño', numero(el.tam, v => { f({ tam: v }); medirTabla(el); }, { min: 5, max: 60 }))), tinta()];
      case 'marcatexto': case 'marcar': return [botones(MODOS, el.modo, v => { const c = (v === 'resaltar') === (el.modo === 'resaltar') ? el.color : v === 'resaltar' ? FLUOR[0] : '#c8342c'; f({ modo: v, color: c }); el.id ? ver(el) : verUtil('marcar'); }, 'Estilo'), tinta(el.modo === 'resaltar' ? FLUOR : TINTAS)];
      case 'nota': return tinta(['#ffd23f', ...FLUOR.slice(1)]);
      case 'enlace': return el.id && casilla('Mostrar un borde', el.borde, v => f({ borde: v }));
      case 'audio': case 'adjunto': return tinta();
      case 'resaltado': return tinta(FLUOR);
      case 'trazo': return [tinta(el.rotulador ? FLUOR : TINTAS), grosor()];
    }
    return [tinta(), grosor(), ['rectangulo', 'elipse'].includes(el.tipo) && el.id && [casilla('Relleno', !!el.relleno, v => { f({ relleno: v ? '#ffe9a8' : null }); ver(el); }), el.relleno && muestras(PAPEL, el.relleno, v => f({ relleno: v }), 'Relleno')]];
  };
  const AYUDA = { texto: CLIC() + ' donde quieras escribir.', postit: CLIC() + ' donde quieras pegar la nota.', nota: CLIC() + ' donde quieras dejar el comentario.', trazo: 'Dibuja sobre la página. Esc para terminar.', rotulador: 'Pinta sobre la página. Esc para terminar.', borrador: 'Pasa por encima de los trazos de lápiz o rotulador para borrarlos.', marcar: 'Arrastra sobre el texto del documento. Esc para terminar.', enlace: 'Arrastra sobre la zona que quieras hacer pulsable.' };
  function verUtil(m) {
    const t = ESTILO[m], n = UTILES.find(u => u[0] === m)?.[1] || { postit: 'Nota adhesiva', nota: 'Comentario', enlace: 'Enlace' }[m];
    panel(h('h3', n), h('p.suave', AYUDA[m] || 'Arrastra sobre la página. Esc para terminar.'), t && apariencia({ ...est[t], tipo: m === 'rotulador' ? 'trazo' : m, rotulador: m === 'rotulador' }, d => Object.assign(est[t], d)),
      m === 'enlace' && h('p.suave', 'También puedes enlazar un texto, una imagen o una forma: elígelo y abre «Enlace» en este panel.'), m === 'tapar' && h('p.nota', 'Solo tapa a la vista. Para borrar datos de verdad, usa Censurar PDF.'));
  }
  const panelEnlace = (el, f) => {
    const zona = el.tipo === 'enlace', n = h('div.columna');
    const pintar = () => {
      const e = el.enlace, t = e?.tipo || '';
      vaciar(n, botones([...(zona ? [] : [['', 'Ninguno']]), ['web', 'Web'], ...(movil ? [] : [['archivo', 'Archivo']]), ['pagina', 'Página']], t, v => { f({ enlace: v ? { tipo: v, ...(v === 'pagina' ? { pagina: ed.v.actual } : v === 'web' ? { url: '' } : { ruta: '' }) } : undefined }); pintar(); n.querySelector('input')?.focus(); }, 'Destino del enlace'),
        t === 'web' && h('div.fila', texto(e.url, v => f({ enlace: { tipo: 'web', url: v } }), { placeholder: 'https://…', 'aria-label': 'Dirección web' }), boton('abrir', 'Probar el enlace', segura(() => orden('abrir_web', { url: el.enlace.url })))),
        t === 'archivo' && [h('button', { onclick: async () => { const r = await elegirCualquiera(); if (r) { f({ enlace: { tipo: 'archivo', ruta: r } }); pintar(); } } }, e.ruta ? 'Elegir otro archivo…' : 'Elegir archivo…'), e.ruta && h('p.url', e.ruta), h('small', 'El archivo no se copia dentro del PDF. Si vas a enviarlo, usa «Archivo adjunto».')],
        t === 'pagina' && numero(e.pagina, v => f({ enlace: { tipo: 'pagina', pagina: v } }), { min: 1, max: doc.paginas.length }));
    };
    pintar();
    return zona ? n : h('details', { open: !!el.enlace }, h('summary', 'Enlace'), n);
  };
  function ver(el) {
    if (!el) {
      return panel(h('h3', 'Insertar'), h('div.paleta.insertar', INSERTAR.map(([t, ic, f]) => h('button', { type: 'button', onclick: segura(f) }, icono(ic, 18), t === 'Grabar audio' && grabadora ? 'Detener grabación' : t))),
        h('h3', 'Páginas'), h('div.fila', lista(PLANTILLAS, modelo, v => modelo = v, { 'aria-label': 'Tipo de página nueva' }), h('button', { onclick: () => paginas('insertar', ed.v.actual, modelo) }, 'Insertar')), h('button', { onclick: quitarPagina }, 'Eliminar la página actual'), h('hr'),
        reemplazable ? casilla('Guardar en el mismo archivo', mismo, v => { mismo = v; S.destino.hidden = v; }, 'Sin marcar, se crea una copia y el archivo abierto no se toca.') : (T.firmado || a.clave) && h('p.suave', T.firmado ? 'El PDF tiene una firma digital: se guardará una copia sin firma válida.' : 'El PDF tiene contraseña: se guardará una copia sin ella.'),
        !movil && h('p.suave', 'Ctrl+S guarda sin salir. Ctrl+V pega imágenes y texto. También puedes arrastrar archivos hasta aquí.'));
    }
    const f = d => {
      ed.cambiar(el, d);
      if (el.tipo === 'texto' && ['tam', 'familia', 'negrita', 'cursiva', 'margen'].some(k => k in d)) ed.ajustarTexto(el);
      const s = el.rotulador ? 'rotulador' : el.tipo === 'marcatexto' ? 'marcar' : ESTILO[el.tipo];
      if (!el.relleno) for (const k in d) if (s && k in est[s]) est[s][k] = d[k];
    };
    const comenta = ['nota', 'audio', 'adjunto', 'marcatexto'].includes(el.tipo), anota = comenta || el.tipo === 'enlace';
    const o = h('output', (el.opacidad ?? 100) + '%');
    const audio = el.tipo === 'audio' && reproductor(() => orden('leer_audio', { ruta: el.archivo }), ext(el.archivo));
    panel(h('h3', el.tex ? 'Fórmula' : NOMBRES[el.tipo]), el.nombre && h('p.url', el.nombre), audio,
      comenta && campo(el.tipo === 'nota' ? 'Texto' : 'Comentario', h('textarea', { rows: el.tipo === 'nota' ? 6 : 3, value: el.texto || '', oninput: e => { el.texto = e.target.value; }, onchange: () => ed.cambiar(el, {}) })),
      apariencia(el, f), !comenta && panelEnlace(el, f),
      !anota && campo('Opacidad', h('div.fila', h('input', { type: 'range', min: 5, max: 100, value: String(el.opacidad ?? 100), oninput: e => { o.textContent = e.target.value + '%'; el.opacidad = +e.target.value; ed.pintarEl(el); }, onchange: () => ed.guardar() }), o)),
      el.tipo === 'marcatexto' ? h('button', { onclick: () => ed.quitar(el) }, 'Eliminar') : acciones(ed, el), !anota && repetir(ed, el));
    if (audio) alCerrarPanel = audio.soltar;
  }
  ver(null);

  // ---------- Teclado y portapapeles ----------
  const ocupado = () => document.querySelector('dialog[open],.resultado');
  const escribiendo = e => e.target.closest?.('input,textarea,select,[contenteditable]') || ocupado();
  const tecla = e => {
    if (e.ctrlKey && e.key.toLowerCase() === 's') { e.preventDefault(); e.stopPropagation(); if (!ocupado()) { document.activeElement?.blur(); S.ejecutar?.(true); } return; }
    if (escribiendo(e)) return;
    // Las teclas del editor valen aunque el foco esté en la barra o en el panel.
    if (!ed.v.zona.contains(e.target) && (['Escape', 'Delete'].includes(e.key) || e.ctrlKey && ['z', 'y', 'd'].includes(e.key.toLowerCase()))) return ed.tecla(e);
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const u = UTILES.find(x => x[3] === e.key.toLowerCase());
    if (u) { e.preventDefault(); ed.herramienta(ed.modo === u[0] ? null : u[0]); }
  };
  const copiar = e => {
    if (escribiendo(e) || !ed.sel || ed.sel.tipo === 'marcatexto') return;
    e.preventDefault();
    e.clipboardData.setData('application/x-pdflamingo', JSON.stringify(ed.sel));
    if (ed.sel.tipo === 'texto') e.clipboardData.setData('text/plain', ed.sel.texto);
    if (e.type === 'cut') ed.quitar(ed.sel);
  };
  const pegar = segura(async e => {
    if (escribiendo(e)) return;
    const p = e.clipboardData, propio = p.getData('application/x-pdflamingo'), im = [...p.files].find(f => f.type.startsWith('image/')), t = p.getData('text/plain').trim();
    if (!propio && !im && !t) return;
    e.preventDefault();
    if (propio) {
      const { id, pagina, ...c } = JSON.parse(propio), n = ed.v.actual, d = n === pagina ? 14 : 0;
      if (c.puntos) c.puntos = c.puntos.map(q => [q[0] + d, q[1] + d]);
      ed.anadir({ ...c, pagina: n, x: c.x + d, y: c.y + d });
    } else if (im) await ponerImagen(await new Promise(ok => { const l = new FileReader(); l.onload = () => ok(l.result); l.readAsDataURL(im); }));
    else ponerTexto(t);
  });
  // El teclado se escucha al bajar: el texto que se está escribiendo frena las teclas al subir.
  const oyentes = [['keydown', tecla, true], ['copy', copiar], ['cut', copiar], ['paste', pegar]];
  oyentes.forEach(o => document.addEventListener(...o));

  return {
    espacio: ed.nodo, panel: prop, editor: ed,
    cerrar: () => { grabadora?.tirar(); alCerrarPanel?.(); oyentes.forEach(o => document.removeEventListener(...o)); ed.cerrar(); },
    soltar: r => !esPdf(r) && (deArchivo(r).catch(e => aviso(mensaje(e), true)), true),
    entradas: () => [doc.ruta], enSuSitio: () => mismo,
    terminado: r => { origen = r.archivos[0]; mismo = reemplazable; S.destino.hidden = mismo; limpio = ed.foto; S.ocupado = !!grabadora; if (!ed.sel && !ed.modo) ver(null); },
    opciones: () => {
      if (grabadora) throw 'Detén antes la grabación de audio';
      ed.guardar();
      if (ed.foto === limpio) throw 'Todavía no has cambiado nada en el documento';
      const vacio = e => !destinoEnlace(e).trim(), malo = ed.els.find(e => e.tipo === 'enlace' && vacio(e.enlace));
      if (malo) { ed.v.ir(malo.pagina, malo.y); ed.elegir(malo); throw `Falta el destino de un enlace en la página ${malo.pagina}`; }
      return { origen, sobrescribir: mismo, ...(indiceTocado && { indice }), elementos: ed.els.map(({ seguir, clic, enlace, ...e }) => ({ ...e, ...(e.imagen && { imagen: verImagen(e.imagen) }), ...(enlace && !vacio(enlace) && { enlace }) })) };
    },
  };
}

/** MathML → imagen. El navegador la compone dentro de un SVG y se copia a un lienzo. */
async function dibujarFormula(mathml, tinta) {
  const K = 5, m = h('div.formula.medida');
  m.innerHTML = mathml;
  document.body.append(m);
  const r0 = m.firstElementChild.getBoundingClientRect(), w = Math.ceil(r0.width + 20), al = Math.ceil(r0.height + 20), xml = new XMLSerializer().serializeToString(m.firstElementChild);
  m.remove();
  const i = await cargarImg('data:image/svg+xml;charset=utf-8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w * K}" height="${al * K}" viewBox="0 0 ${w} ${al}"><foreignObject width="${w}" height="${al}"><div xmlns="http://www.w3.org/1999/xhtml" style="font-size:20px;padding:10px;color:${tinta}">${xml}</div></foreignObject></svg>`));
  const c = h('canvas', { width: w * K, height: al * K });
  c.getContext('2d').drawImage(i, 0, 0);
  const r = recortar(c);
  if (!r) throw 'No se ha podido dibujar la fórmula';
  return { src: r.src, w: r.w / K * 0.8, h: r.h / K * 0.8 };
}

// ---------- Cuaderno nuevo ----------
export function cuaderno(S) {
  const img = h('img', { alt: 'Muestra de la página' });
  let reloj, vez = 0, url;
  const pedir = () => {
    clearTimeout(reloj);
    reloj = setTimeout(async () => {
      const yo = ++vez;
      try {
        const b = await orden('previa', { id: 'cuaderno', rutas: [], opciones: { ...S.op, hojas: 1 }, n: 1, ppp: 100 });
        if (yo !== vez) return;
        URL.revokeObjectURL(url);
        img.src = url = URL.createObjectURL(new Blob([b], { type: 'image/jpeg' }));
      } catch (e) { aviso(mensaje(e), true); }
    }, 150);
  };
  pedir();
  return { espacio: h('div.visor', h('div.zona.hojas', h('div.muestra-hoja', img))), panel: formulario(S.t.op, S.op, pedir), opciones: () => recoger(S.t.op, S.op), cerrar: () => { vez++; clearTimeout(reloj); URL.revokeObjectURL(url); } };
}
