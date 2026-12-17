// Piezas comunes: puente con Rust, creación de nodos, avisos, diálogos y archivos.
import { NOMBRE } from './datos.js';
const T = window.__TAURI__;
export const orden = (nombre, args, extra) => T.core.invoke(nombre, args, extra);
export const alCerrarVentana = f => T.window.getCurrentWindow().onCloseRequested(f);
export const alSoltarArchivos = f => T.webview.getCurrentWebview().onDragDropEvent(e => f(e.payload));
/** Archivos que pide abrir el sistema con el programa ya en marcha (macOS, iOS y Android). */
export const alPedirArchivos = f => { T.event.listen('abrir-archivos', f); addEventListener('abrir-archivos', f); };
export const alVolver = f => T.app.onBackButtonPress(f);
export { NOMBRE };
export const version = () => T.app.getVersion();

/** Qué puede hacer la aplicación en este sistema. Se carga antes de pintar nada. */
export let puede = {}, movil = false, android = false;
/** Puente con la actividad de Android: copiar a Descargas, abrir y compartir. */
const Puente = window.Puente;

/** Crea un nodo. `h('button.primario', {onclick}, 'Texto')` */
export function h(sel, props, ...hijos) {
  const [et, ...cl] = sel.split('.');
  const n = document.createElement(et || 'div');
  if (cl.length) n.className = cl.join(' ');
  if (props && (props.nodeType || typeof props !== 'object' || Array.isArray(props))) { hijos.unshift(props); props = null; }
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false && !(k in n)) continue;
    if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
    else if (k === 'style') typeof v === 'string' ? n.style.cssText = v : Object.assign(n.style, v);
    else if (k in n && typeof v !== 'string') n[k] = v;
    else if (k === 'value') n.value = v;
    else n.setAttribute(k, v === true ? '' : v);
  }
  poner(n, hijos);
  return n;
}
export function poner(n, hijos) {
  for (const x of [hijos].flat(9)) if (x != null && x !== false) n.append(x.nodeType ? x : document.createTextNode(x));
  return n;
}
export const vaciar = (n, ...hijos) => { n.replaceChildren(); return poner(n, hijos); };

/** Icono de trazo a partir de sus rutas SVG. */
export function icono(d, tam = 20) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: tam, height: tam, fill: 'none', stroke: 'currentColor', 'stroke-width': 1.7, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) s.setAttribute(k, v);
  const p = document.createElementNS(s.namespaceURI, 'path');
  p.setAttribute('d', d);
  s.append(p);
  return s;
}
export const I = {
  atras: 'M15 5l-7 7 7 7', mas: 'M12 5v14M5 12h14', menos: 'M5 12h14', cerrar: 'M6 6l12 12M18 6L6 18', buscar: 'M10.5 17a6.5 6.5 0 100-13 6.5 6.5 0 000 13zM15.5 15.5L20 20',
  girar: 'M19 12a7 7 0 11-2.1-5M19 3v4.5h-4.5', papelera: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5', carpeta: 'M3 6h6l2 2h10v11H3z', abrir: 'M14 4h6v6M20 4l-9 9M18 14v6H4V6h6',
  izq: 'M14 6l-6 6 6 6', der: 'M10 6l6 6-6 6', subir: 'M12 19V6M6 11l6-6 6 6', bajar: 'M12 5v13M6 13l6 6 6-6', bien: 'M5 12.5l4.5 4.5L19 7.5', candado: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 017 0v3', aviso: 'M12 4l9 16H3zM12 10v4M12 17v.1',
  ajustes: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5', deshacer: 'M8 5L4 9l4 4M4 9h10a5.5 5.5 0 010 11h-3', rehacer: 'M16 5l4 4-4 4M20 9H10a5.5 5.5 0 000 11h3', copiar: 'M8 8h12v12H8zM16 8V4H4v12h4', casa: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
};
export const boton = (ic, titulo, onclick, extra = {}) => h('button.icono', { type: 'button', title: titulo, 'aria-label': titulo, onclick, ...extra }, icono(I[ic] || ic, 18));

// ---------- Avisos y diálogos ----------
export function aviso(texto, malo = false) {
  const n = h('div.aviso' + (malo ? '.malo' : ''), { role: malo ? 'alert' : 'status' }, texto);
  const l = document.getElementById('avisos');
  l.querySelectorAll(malo ? '.aviso.malo' : '.aviso:not(.malo)').forEach(x => x.remove());
  l.append(n);
  setTimeout(() => n.remove(), malo ? 9000 : 4500);
}
export const mensaje = e => typeof e === 'string' ? e : e?.message || String(e);
/** Envuelve una acción para que cualquier error se enseñe en vez de perderse. */
export const segura = f => async (...a) => { try { return await f(...a); } catch (e) { aviso(mensaje(e), true); } };

/** Diálogo modal. `cuerpo(cerrar)` devuelve los nodos; resuelve con lo que se pase a `cerrar`. */
export function dialogo(titulo, cuerpo, clase = '') {
  return new Promise(res => {
    const d = h('dialog' + (clase ? '.' + clase : ''), { 'aria-label': titulo });
    let valor;
    const cerrar = v => { valor = v; d.close(); };
    d.addEventListener('close', () => { d.remove(); res(valor); });
    poner(d, [h('header', h('h2', titulo), boton('cerrar', 'Cerrar', () => cerrar())), cuerpo(cerrar)]);
    document.body.append(d);
    d.showModal();
  });
}
export const confirmar = (titulo, texto, si = 'Aceptar') => dialogo(titulo, c => [h('p', texto), h('footer', h('button', { onclick: () => c(false) }, 'Cancelar'), h('button.primario', { onclick: () => c(true), autofocus: true }, si))]);
export function preguntar(titulo, texto, { tipo = 'text', valor = '', si = 'Aceptar' } = {}) {
  return dialogo(titulo, c => {
    const i = h('input', { type: tipo, value: valor, autofocus: true, 'aria-label': titulo });
    return h('form', { onsubmit: e => { e.preventDefault(); c(i.value); } }, texto && h('p', texto), i, h('footer', h('button', { type: 'button', onclick: () => c() }, 'Cancelar'), h('button.primario', si)));
  });
}

// ---------- Archivos ----------
export const ext = r => (r.match(/\.([^.\\/]+)$/)?.[1] || '').toLowerCase();
export const nombre = r => r.split(/[\\/]/).pop();
export const paginas = n => n === 1 ? '1 página' : `${n} páginas`;
export const esPdf = r => ext(r) === 'pdf';
export const IMAGENES = ['jpg', 'jpeg', 'png', 'webp', 'bmp', 'gif', 'tif', 'tiff'];
const MIME = { pdf: 'application/pdf', jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', webp: 'image/webp', bmp: 'image/bmp', gif: 'image/gif', tif: 'image/tiff', tiff: 'image/tiff', html: 'text/html', htm: 'text/html', txt: 'text/plain', md: 'text/markdown', csv: 'text/csv', docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation' };
const mime = r => MIME[ext(r)] || 'application/octet-stream';
/** Selector del propio sistema. En el móvil no hay rutas: se copia cada archivo a la carpeta de la aplicación. */
export function elegirMovil({ exts = null, multiple = true, camara = false } = {}) {
  return new Promise((ok, mal) => {
    const tipos = exts && [...new Set(exts.map(e => MIME[e] || (AUDIOS.includes(e) ? 'audio/*' : null)))];
    const i = h('input', { type: 'file', multiple, hidden: true, accept: camara ? 'image/*' : tipos && !tipos.includes(null) ? tipos.join(',') : '*/*', ...(camara && { capture: 'environment' }) });
    document.body.append(i);
    i.oncancel = () => { i.remove(); ok([]); };
    i.onchange = async () => {
      const r = [];
      try { for (const f of i.files) r.push(await importar(f)); ok(r); } catch (e) { mal(e); } finally { i.remove(); }
    };
    i.click();
  });
}
const AUDIOS = ['mp3', 'm4a', 'aac', 'wav', 'ogg', 'oga', 'opus', 'flac', 'wma'];
export async function importar(f) {
  const ruta = await orden('importar_abrir', { nombre: f.name || 'archivo' }), T = 1.5 * 1024 * 1024;
  for (let p = 0; p < f.size; p += T) {
    const datos = await new Promise((ok, mal) => { const l = new FileReader(); l.onload = () => ok(l.result.slice(l.result.indexOf(',') + 1)); l.onerror = () => mal('No se puede leer ' + f.name); l.readAsDataURL(f.slice(p, p + T)); });
    await orden('importar_trozo', { ruta, datos });
  }
  return ruta;
}
export async function elegir(exts, multiple = true) {
  if (movil) return elegirMovil({ exts, multiple });
  const r = await T.dialog.open({ multiple, filters: [{ name: exts.map(e => e.toUpperCase()).slice(0, 6).join(', '), extensions: exts }] });
  return r == null ? [] : [r].flat();
}
export const elegirCualquiera = async () => movil ? (await elegirMovil({ multiple: false }))[0] : T.dialog.open({ multiple: false });
export const guardarComo = defecto => T.dialog.save({ defaultPath: defecto });
export const elegirCarpeta = () => T.dialog.open({ directory: true });

/** Lee el PDF y pide la contraseña si hace falta. Nunca descarta el archivo: puede ser justo el que hay que reparar. */
export async function preparar(ruta) {
  const a = { ruta, nombre: nombre(ruta), clave: null, paginas: null, problema: null };
  if (!esPdf(ruta)) return a;
  let texto = `«${a.nombre}» está protegido. Escribe su contraseña para abrirlo.`;
  for (;;) {
    try {
      a.paginas = (await orden('info_pdf', { ruta, clave: a.clave })).paginas;
      return a;
    } catch (e) {
      if (!/contraseña/.test(mensaje(e))) { a.problema = 'No se puede mostrar: puede estar dañado'; return a; }
      a.clave = await preguntar('PDF protegido', texto, { tipo: 'password', si: 'Abrir' }) || null;
      if (!a.clave) { a.problema = 'Protegido con contraseña'; return a; }
      texto = 'Esa contraseña no es correcta. Inténtalo de nuevo.';
    }
  }
}

// ---------- Imágenes de página ----------
let activas = 0;
const cola = [];
/** Pide una página ya dibujada. Cola corta, y lo último pedido va primero: es lo que se está viendo. */
export function imagenPagina(a, n, ppp, sigue = () => true) {
  return new Promise((ok, mal) => { cola.push({ a, n, ppp, sigue, ok, mal }); girarCola(); });
}
async function girarCola() {
  if (activas >= 2 || !cola.length) return;
  const p = cola.pop();
  if (!p.sigue()) { p.ok(null); return girarCola(); }
  activas++;
  try {
    const b = await orden('pagina', { ruta: p.a.ruta, n: p.n, ppp: p.ppp, clave: p.a.clave });
    p.ok(URL.createObjectURL(new Blob([b], { type: 'image/jpeg' })));
  } catch (e) { p.mal(e); }
  activas--;
  girarCola();
}
const vigia = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { vigia.unobserve(e.target); e.target._cargar?.(); } }), { rootMargin: '300px' });
/** Miniatura que se dibuja al entrar en pantalla. */
export function miniatura(a, n = 1, ancho = 150) {
  const p = a.paginas?.[n - 1];
  const img = h('img', { alt: `Página ${n}`, draggable: false });
  const caja = h('span.mini', img);
  if (esPdf(a.ruta) && p) {
    caja.style.aspectRatio = `${p.w} / ${p.h}`;
    img._cargar = () => imagenPagina(a, n, Math.max(20, 72 * ancho * 1.5 / Math.max(p.w, p.h)), () => img.isConnected).then(u => {
      if (!u) return vigia.observe(img);
      img.onload = () => URL.revokeObjectURL(u);
      img.src = u;
    }).catch(() => caja.classList.add('rota'));
  } else if (IMAGENES.includes(ext(a.ruta))) {
    img._cargar = () => orden('leer_imagen', { ruta: a.ruta, max: 400 }).then(u => img.src = u).catch(() => caja.classList.add('rota'));
  } else {
    return h('span.mini.ficha', ext(a.ruta).toUpperCase() || '?');
  }
  vigia.observe(img);
  return caja;
}

/** Reordenar arrastrando con el puntero (el arrastre HTML5 lo ocupa Windows para soltar archivos). Con teclado: Ctrl + flechas. */
export function ordenable(cont, alMover) {
  const items = () => [...cont.children].filter(x => x.dataset.orden != null);
  const avisar = (n, desde) => { const a = items().indexOf(n); if (a !== desde) alMover(desde, a); };
  cont.addEventListener('pointerdown', e => {
    const n = e.target.closest('[data-orden]');
    if (!n || n.parentNode !== cont || e.button || e.target.closest('button,input,select')) return;
    const desde = items().indexOf(n), x0 = e.clientX, y0 = e.clientY;
    let copia = null;
    // Con el dedo, deslizar desplaza la lista: para mover hay que mantener pulsado.
    const dedo = e.pointerType === 'touch';
    let listo = !dedo;
    const espera = dedo && setTimeout(() => { listo = true; n.classList.add('cogida'); navigator.vibrate?.(15); }, 350);
    const frenar = ev => { if (listo && ev.cancelable) ev.preventDefault(); };
    if (dedo) { n.addEventListener('touchmove', frenar, { passive: false }); n.addEventListener('contextmenu', frenar); }
    const mover = ev => {
      if (!listo) { if (Math.hypot(ev.clientX - x0, ev.clientY - y0) > 10) fin(); return; }
      if (!copia) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
        const r = n.getBoundingClientRect();
        copia = n.cloneNode(true);
        copia.classList.add('arrastrando');
        Object.assign(copia.style, { width: r.width + 'px', height: r.height + 'px', left: r.left + 'px', top: r.top + 'px' });
        document.body.append(copia);
        n.classList.add('hueco');
      }
      copia.style.transform = `translate(${ev.clientX - x0}px,${ev.clientY - y0}px)`;
      const otro = document.elementsFromPoint(ev.clientX, ev.clientY).map(q => q.closest?.('[data-orden]')).find(q => q && q !== n && q.parentNode === cont);
      if (otro) {
        const r = otro.getBoundingClientRect();
        const horizontal = getComputedStyle(cont).display === 'grid';
        const despues = horizontal ? ev.clientX > r.left + r.width / 2 : ev.clientY > r.top + r.height / 2;
        cont.insertBefore(n, despues ? otro.nextSibling : otro);
      }
      const z = cont.closest('.zona');
      if (z) { const r = z.getBoundingClientRect(); if (ev.clientY > r.bottom - 50) z.scrollTop += 14; else if (ev.clientY < r.top + 50) z.scrollTop -= 14; }
    };
    const fin = () => {
      clearTimeout(espera); n.classList.remove('cogida'); n.removeEventListener('touchmove', frenar); n.removeEventListener('contextmenu', frenar);
      removeEventListener('pointermove', mover); removeEventListener('pointerup', fin); removeEventListener('pointercancel', fin);
      if (!copia) return;
      copia.remove(); n.classList.remove('hueco');
      // El clic que puede seguir a un arrastre no debe activar nada; los siguientes, sí.
      const frena = ev => { ev.stopPropagation(); ev.preventDefault(); };
      addEventListener('click', frena, true);
      setTimeout(() => { removeEventListener('click', frena, true); avisar(n, desde); });
    };
    addEventListener('pointermove', mover); addEventListener('pointerup', fin); addEventListener('pointercancel', fin);
  });
  cont.addEventListener('keydown', e => {
    if (!e.ctrlKey || !['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key) || e.target.dataset?.orden == null) return;
    e.preventDefault();
    const l = items(), i = l.indexOf(e.target), j = i + (e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 1);
    if (j < 0 || j >= l.length) return;
    alMover(i, j);
    items()[j]?.focus();
  });
}
export const mudar = (l, de, a) => l.splice(a, 0, l.splice(de, 1)[0]);

// ---------- Ajustes ----------
export let ajustes = {};
export const cargarAjustes = async () => { ajustes = await orden('ajustes_leer'); ajustes.flujos ||= []; };
export const guardarAjustes = () => orden('ajustes_guardar', { ajustes });
/** Idiomas de OCR y programas disponibles. Se consulta al empezar y se refresca a petición. */
let ent = null;
export const entorno = (otra = false) => (otra || !ent) ? ent = orden('entorno') : ent;
export async function cargarEntorno() {
  puede = (await entorno()).puede;
  android = puede.sistema === 'android';
  movil = android || puede.sistema === 'ios';
  document.documentElement.classList.toggle('movil', movil);
  if (puede.sistema === 'windows') return;
  // Los nombres son los de Windows, que es como se guardan en los documentos; el dibujo, el de la fuente libre incluida.
  const url = f => T.core.convertFileSrc(f, 'fuente'), F = { Arial: ['arial', 'arialbd', 'ariali', 'arialbi'], Calibri: ['calibri', 'calibrib', 'calibrii', 'calibriz'], 'Times New Roman': ['times', 'timesbd', 'timesi', 'timesbi'], Georgia: ['georgia', 'georgiab', 'georgiai', 'georgiaz'], Verdana: ['verdana', 'verdanab'], 'Courier New': ['cour', 'courbd', 'couri', 'courbi'], 'Comic Sans MS': ['comic', 'comicbd', 'comici', 'comicz'], 'Segoe Script': ['segoesc', 'segoescb'], 'Ink Free': ['Inkfree'] };
  document.head.append(h('style', Object.entries(F).flatMap(([n, l]) => l.map((f, i) => `@font-face{font-family:"${n}";src:url("${url(f + '.ttf')}");font-weight:${i % 2 ? 700 : 400};font-style:${i > 1 ? 'italic' : 'normal'}}`)).join('')));
}

/** En el móvil el sitio donde se guarda es fijo. */
export const SITIO = () => android ? `Descargas/${NOMBRE}` : `Archivos, en la carpeta ${NOMBRE}`;
/** Android: deja una copia en Descargas/PDFlamingo, donde la ven las demás aplicaciones. */
const publicos = new Map();
export function publicar(ruta) {
  if (!android || !Puente) return;
  const u = Puente.guardar(ruta, mime(ruta));
  if (!u) throw `No se ha podido guardar ${nombre(ruta)} en Descargas`;
  publicos.set(ruta, u);
}
export const abrirFuera = ruta => android ? Puente.abrir(publicos.get(ruta) || '', mime(ruta)) || aviso('No hay ninguna aplicación para abrir este archivo', true) : orden('abrir', { ruta, carpeta: false });
/** «Haz clic» con ratón, «Toca» con el dedo. */
export const CLIC = () => movil ? 'Toca' : 'Haz clic';
export const compartir = rutas => Puente.compartir(JSON.stringify(rutas.map(r => publicos.get(r)).filter(Boolean)), rutas.length === 1 ? mime(rutas[0]) : '*/*');
export const pendientes = async () => [...await orden('argumentos'), ...JSON.parse(Puente?.pendientes() || '[]')];

/** Ejecuta una herramienta o un flujo avisando del avance. */
export async function correr(nombreOrden, args, alAvanzar) {
  const c = new T.core.Channel();
  c.onmessage = alAvanzar;
  const r = await orden(nombreOrden, { ...args, salida: ajustes.salida || null, avance: c });
  r.archivos.forEach(publicar);
  return r;
}
