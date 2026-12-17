// Editor de elementos sobre el visor. Lo comparten editar, firmar, censurar, crear formularios y recortar.
import { h, vaciar } from './nucleo.js';
import { Visor } from './visor.js';

const CON_PUNTOS = ['linea', 'flecha', 'trazo'];
const svg = (et, at) => { const n = document.createElementNS('http://www.w3.org/2000/svg', et); for (const k in at) n.setAttribute(k, at[k]); return n; };
let serie = 1;

/** Las imágenes se guardan una sola vez y los elementos llevan su clave: así deshacer no copia megas. */
const almacen = new Map();
export const guardarImagen = src => { for (const [k, v] of almacen) if (v === src) return k; const k = 'img:' + (almacen.size + 1); almacen.set(k, src); return k; };
export const verImagen = v => almacen.get(v) || v;
/** Tipos que se mezclan con la página, como un rotulador de verdad. */
const mezclado = el => el.tipo === 'resaltado' || el.rotulador || el.tipo === 'marcatexto' && el.modo === 'resaltar';
const cajaCss = el => `left:${el.x}px;top:${el.y}px;width:${el.w}px;height:${el.h}px;transform:rotate(${el.giro || 0}deg)`;

export class Editor {
  /** Opciones: nuevo(tipo) → elemento base; dibujar(el) → nodo propio; alCambiar(); alSeleccionar(el); bloqueado(el);
   *  anclado(el) → se elige pero no se mueve; pulsar(e, n, modo) → true si la herramienta se encarga; alDoble(el) → true si lo abre;
   *  estado() y restaurar(x): datos propios que también se deshacen. */
  constructor(archivo, o = {}) {
    this.o = o; this.els = []; this.sel = null; this.modo = null; this.pasado = []; this.futuro = [];
    this.montar(archivo);
    this.foto = this.instantanea();
  }
  montar(archivo) {
    this.v = new Visor(archivo, { extra: this.o.barra, alMontar: (n, capa) => capa.addEventListener('pointerdown', e => this.pulsar(e, n)), alCambiar: n => this.o.alCambiarPagina?.(n) });
    this.a = archivo;
    this.nodo = this.v.nodo;
    this.v.zona.addEventListener('keydown', e => this.tecla(e));
    this.v.zona.addEventListener('pointerdown', e => { if (!e.target.closest('.capa')) this.elegir(null); });
  }
  /** Cambia el documento de fondo (páginas nuevas o eliminadas) y deja la vista donde estaba. */
  recargar(archivo, pagina) {
    const viejo = this.v, { nodo, zona, e, manual, actual } = viejo, y = zona.scrollTop;
    this.sel = null;
    this.montar(archivo);
    nodo.replaceWith(this.nodo);
    viejo.cerrar();
    if (manual) { this.v.manual = true; this.v.escala(e); } else this.v.ajustar();
    this.pintar();
    pagina && pagina !== actual ? this.v.ir(pagina) : this.v.zona.scrollTop = y;
  }
  instantanea() { return JSON.stringify({ els: this.els, x: this.o.estado?.() }); }
  pag(n) { return this.a.paginas[n - 1]; }
  herramienta(modo) { this.modo = modo; this.nodo.classList.toggle('colocando', !!modo); if (modo) this.elegir(null); this.o.alModo?.(modo); }

  // ---------- Historial ----------
  guardar() {
    const f = this.instantanea();
    if (f === this.foto) return;
    this.pasado.push(this.foto); if (this.pasado.length > 100) this.pasado.shift();
    this.futuro = []; this.foto = f;
    this.o.alCambiar?.();
  }
  volver(de, a) {
    if (!de.length) return;
    const { els, x } = JSON.parse(de.at(-1));
    a.push(this.foto); this.foto = de.pop(); this.els = els; this.sel = null;
    this.o.restaurar?.(x);
    this.pintar(); this.o.alSeleccionar?.(null); this.o.alCambiar?.();
  }
  deshacer() { this.volver(this.pasado, this.futuro); }
  rehacer() { this.volver(this.futuro, this.pasado); }

  // ---------- Elementos ----------
  idNuevo() { let i; do i = 'e' + serie++; while (this.els.some(x => x.id === i)); return i; }
  /** Ajusta el alto de la caja a lo que ocupa el texto. */
  ajustarTexto(el) {
    const c = this.nodoDe(el)?.firstChild;
    if (!c) return;
    c.style.height = 'auto'; el.h = c.scrollHeight;
    this.pintarEl(el); this.guardar();
  }
  anadir(el, elegirlo = true) {
    if (!el.id || this.els.some(x => x.id === el.id)) el.id = this.idNuevo();
    this.els.push(el);
    this.pintarEl(el);
    if (elegirlo) this.elegir(el);
    this.guardar();
    return el;
  }
  /** Lo coloca centrado en la parte visible de la página actual. */
  anadirAlCentro(el) {
    const n = this.v.actual, p = this.pag(n), capa = this.v.capas[n].getBoundingClientRect(), z = this.v.zona.getBoundingClientRect();
    const y = ((Math.max(capa.top, z.top) + Math.min(capa.bottom, z.bottom)) / 2 - capa.top) / this.v.e;
    return this.anadir({ ...el, pagina: n, x: (p.w - el.w) / 2, y: Math.min(p.h - el.h, Math.max(0, y - el.h / 2)) });
  }
  quitar(el) {
    this.els = this.els.filter(x => x !== el);
    this.borrarNodo(el);
    if (this.sel === el) this.elegir(null);
    this.guardar();
  }
  cambiar(el, datos) { Object.assign(el, datos); this.pintarEl(el); this.guardar(); }
  borrarNodo(el) { this.nodoDe(el)?.remove(); this.v.zona.querySelector(`[data-mezcla="${el.id}"]`)?.remove(); }
  nodoDe(el) { return this.v.zona.querySelector(`[data-el="${el.id}"]`); }
  elegir(el) {
    if (this.sel === el) return;
    this.v.zona.querySelector('.el.sel')?.classList.remove('sel');
    this.sel = el;
    if (el) this.nodoDe(el)?.classList.add('sel');
    this.o.alSeleccionar?.(el);
  }
  pintar() { this.v.zona.querySelectorAll('.el,[data-mezcla]').forEach(n => n.remove()); this.els.forEach(e => this.pintarEl(e)); }

  pintarEl(el) {
    let n = this.nodoDe(el);
    if (!this.v.capas[el.pagina]) return;
    if (!n || n.parentNode !== this.v.capas[el.pagina]) {
      this.borrarNodo(el);
      n = h('div.el', { 'data-el': el.id });
      this.v.capas[el.pagina].append(n);
    }
    n.className = `el el-${el.tipo}` + (this.sel === el ? ' sel' : '');
    n.style.cssText = cajaCss(el);
    // Con el dedo, los tiradores de algo pequeño lo taparían entero y no se podría mover.
    n.classList.toggle('chico', Math.min(el.w, el.h) * this.v.e < 56);
    const c = this.o.dibujar?.(el) || contenido(el);
    c.style.opacity = (el.opacidad ?? 100) / 100;
    const fijo = this.o.bloqueado?.(el);
    n.classList.toggle('fijo', !!fijo);
    n.title = this.o.titulo?.(el) || '';
    if (mezclado(el)) {
      let m = this.v.zona.querySelector(`[data-mezcla="${el.id}"]`);
      if (!m) this.v.mezclas[el.pagina].append(m = h('div.el', { 'data-mezcla': el.id }));
      m.style.cssText = cajaCss(el);
      vaciar(m, c.cloneNode(true));
      c.style.opacity = 0;
    }
    const anclado = fijo || this.o.anclado?.(el);
    const tir = anclado ? [] : ['no', 'n', 'ne', 'e', 'se', 's', 'so', 'o'].map(t => h('i.tirador.t-' + t, { 'data-t': t }));
    if (!anclado && this.o.girar !== false && el.giro !== undefined) tir.push(h('i.tirador.t-giro', { 'data-t': 'giro', title: 'Girar' }));
    vaciar(n, c, this.o.insignia?.(el), tir);
    n.ondblclick = () => { if (!this.o.alDoble?.(el) && el.tipo === 'texto' && !this.o.dibujar?.(el)) this.escribir(el); };
    return n;
  }
  escribir(el) {
    const n = this.nodoDe(el), c = n.firstChild;
    this.elegir(el);
    c.contentEditable = 'plaintext-only';
    n.classList.add('escribiendo');
    c.focus();
    getSelection().selectAllChildren(c);
    const medir = () => { el.h = Math.max(el.tam * 1.2, c.scrollHeight); n.style.height = el.h + 'px'; };
    c.oninput = medir;
    c.onkeydown = e => { e.stopPropagation(); if (e.key === 'Escape') c.blur(); };
    c.onblur = () => {
      n.classList.remove('escribiendo');
      el.texto = c.innerText.replace(/\n$/, '');
      medir();
      if (!el.texto.trim()) return this.quitar(el);
      this.pintarEl(el); this.guardar(); this.o.alSeleccionar?.(this.sel);
    };
  }

  // ---------- Puntero ----------
  pulsar(e, n) {
    if (e.button) return;
    const nodo = e.target.closest('.el');
    if (nodo?.classList.contains('escribiendo')) return;
    if (!this.modo && nodo && e.target.closest('input,select,textarea,button')) return;
    this.v.zona.focus({ preventScroll: true });
    e.preventDefault();
    if (this.modo) return this.o.pulsar?.(e, n, this.modo) || this.crear(e, n);
    const el = nodo && this.els.find(x => x.id === nodo.dataset.el);
    this.elegir(el || null);
    if (!el || this.o.bloqueado?.(el) || this.o.anclado?.(el)) return;
    this.arrastrar(e, n, el, e.target.dataset.t || 'mover');
  }
  seguir(mover, fin) {
    const f = e => { removeEventListener('pointermove', mover); removeEventListener('pointerup', f); removeEventListener('pointercancel', f); fin(e); };
    addEventListener('pointermove', mover); addEventListener('pointerup', f); addEventListener('pointercancel', f);
  }
  crear(e, n) {
    const tipo = this.modo, base = this.o.nuevo?.(tipo) || { tipo }, [x0, y0] = this.v.punto(e, n), p = this.pag(n);
    if (base.clic) {  // tamaño fijo: se coloca con un clic
      delete base.clic;
      this.herramienta(null);
      const el = this.anadir({ ...base, pagina: n, x: Math.max(0, Math.min(p.w - base.w, x0 - base.w / 2)), y: Math.max(0, Math.min(p.h - base.h, y0 - base.h / 2)) });
      if (el.tipo === 'texto' && !this.o.dibujar?.(el)) this.escribir(el);
      return this.o.alColocar?.(el);
    }
    const el = { ...base, pagina: n, x: x0, y: y0, w: 0, h: 0, id: this.idNuevo() };
    if (CON_PUNTOS.includes(base.tipo)) el.puntos = [[x0, y0], [x0, y0]];
    this.pintarEl(el);
    this.seguir(ev => {
      let [x, y] = this.v.punto(ev, n);
      if (el.tipo === 'trazo') el.puntos.push([x, y]);
      else if (el.puntos) {
        if (ev.shiftKey) Math.abs(x - x0) > Math.abs(y - y0) ? y = y0 : x = x0;
        el.puntos[1] = [x, y];
      } else {
        let w = x - x0, al = y - y0;
        if (ev.shiftKey) { const l = Math.max(Math.abs(w), Math.abs(al)); w = Math.sign(w) * l; al = Math.sign(al) * l; }
        Object.assign(el, { x: Math.min(x0, x0 + w), y: Math.min(y0, y0 + al), w: Math.abs(w), h: Math.abs(al) });
      }
      if (el.puntos) caja(el);
      this.pintarEl(el);
    }, () => {
      this.borrarNodo(el);
      const minimo = el.puntos ? Math.max(el.w, el.h) < 2 : el.w < 3 || el.h < 3;
      if (el.tipo === 'trazo' && el.puntos.length > 3) el.puntos = suavizar(el.puntos);
      if (!minimo) {
        if (el.tipo !== 'trazo' && !base.seguir) this.herramienta(null);
        delete el.seguir;
        this.anadir(el, !base.seguir && el.tipo !== 'trazo');
        this.o.alColocar?.(el);
      }
    });
  }
  arrastrar(e, n, el, t) {
    const p = this.pag(n), [x0, y0] = this.v.punto(e, n), ini = structuredClone(el), ex = e.clientX, ey = e.clientY;
    const g = (el.giro || 0) * Math.PI / 180, razon = ini.w / (ini.h || 1);
    this.seguir(ev => {
      const dx = (ev.clientX - ex) / this.v.e, dy = (ev.clientY - ey) / this.v.e;
      if (t === 'mover') {
        el.x = Math.max(4 - ini.w, Math.min(p.w - 4, ini.x + dx)); el.y = Math.max(4 - ini.h, Math.min(p.h - 4, ini.y + dy));
        el.puntos = ini.puntos?.map(q => [q[0] + el.x - ini.x, q[1] + el.y - ini.y]);
      } else if (t === 'giro') {
        const r = this.nodoDe(el).getBoundingClientRect(), a = Math.atan2(ev.clientY - r.top - r.height / 2, ev.clientX - r.left - r.width / 2) * 180 / Math.PI + 90;
        el.giro = Math.round(ev.shiftKey ? Math.round(a / 15) * 15 : Math.abs(((a + 45) % 90 + 90) % 90 - 45) < 3 ? Math.round(a / 90) * 90 : a);
      } else {
        // Se estira en los ejes del propio elemento y se mantiene fijo el lado contrario.
        const lx = dx * Math.cos(g) + dy * Math.sin(g), ly = -dx * Math.sin(g) + dy * Math.cos(g);
        let w = ini.w, al = ini.h, sx = 0, sy = 0;
        if (t.includes('e') && t !== 'no') { w += lx; sx = 1; }
        if (t === 'o' || t === 'no' || t === 'so') { w -= lx; sx = -1; }
        if (t === 's' || t === 'se' || t === 'so') { al += ly; sy = 1; }
        if (t === 'n' || t === 'no' || t === 'ne') { al -= ly; sy = -1; }
        w = Math.max(6, w); al = Math.max(el.puntos ? 0 : 4, al);
        if (sx && sy && (el.tipo === 'imagen' || el.proporcion || ev.shiftKey)) { if (w / razon > al) al = w / razon; else w = al * razon; }
        const mx = sx * (w - ini.w) / 2, my = sy * (al - ini.h) / 2;
        const cx = ini.x + ini.w / 2 + mx * Math.cos(g) - my * Math.sin(g), cy = ini.y + ini.h / 2 + mx * Math.sin(g) + my * Math.cos(g);
        Object.assign(el, { w, h: al, x: cx - w / 2, y: cy - al / 2 });
        el.puntos = ini.puntos?.map(q => [el.x + (q[0] - ini.x) * w / (ini.w || 1), el.y + (q[1] - ini.y) * al / (ini.h || 1)]);
      }
      if (!el.puntos) delete el.puntos;
      this.pintarEl(el);
    }, () => {
      if (el.tipo === 'texto' && t !== 'mover' && t !== 'giro' && !this.o.dibujar?.(el)) { const c = this.nodoDe(el).firstChild; c.style.height = 'auto'; el.h = Math.max(el.h, c.scrollHeight); this.pintarEl(el); }
      this.guardar();
      this.o.alSeleccionar?.(this.sel);
    });
  }
  tecla(e) {
    if (e.target.closest('input,textarea,select,[contenteditable]')) return;
    const k = e.key.toLowerCase();
    if (e.ctrlKey && k === 'z') { e.preventDefault(); return e.shiftKey ? this.rehacer() : this.deshacer(); }
    if (e.ctrlKey && k === 'y') { e.preventDefault(); return this.rehacer(); }
    if (e.key === 'Escape') { this.herramienta(null); return this.elegir(null); }
    const el = this.sel;
    if (!el || this.o.bloqueado?.(el)) return;
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); return this.quitar(el); }
    if (e.ctrlKey && k === 'd') { e.preventDefault(); return this.duplicar(el); }
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (d && !this.o.anclado?.(el)) {
      e.preventDefault();
      const f = e.shiftKey ? 10 : 1;
      this.cambiar(el, { x: el.x + d[0] * f, y: el.y + d[1] * f, ...(el.puntos && { puntos: el.puntos.map(q => [q[0] + d[0] * f, q[1] + d[1] * f]) }) });
    }
    if (e.key === 'Enter' && this.o.alDoble?.(el)) return e.preventDefault();
    if (e.key === 'Enter' && el.tipo === 'texto' && !this.o.dibujar?.(el)) { e.preventDefault(); this.escribir(el); }
  }
  duplicar(el) {
    if (el.tipo === 'marcatexto') return;
    const c = structuredClone(el);
    delete c.id;
    c.x += 12; c.y += 12; c.puntos = c.puntos?.map(q => [q[0] + 12, q[1] + 12]);
    if (!c.puntos) delete c.puntos;
    this.anadir(c);
  }
  /** Copia el elemento a otras páginas, en la misma posición. */
  repetir(el, paginas) {
    for (const n of paginas) if (n !== el.pagina && n >= 1 && n <= this.a.paginas.length) { const c = structuredClone(el); delete c.id; this.anadir({ ...c, pagina: n }, false); }
  }
  /** Borra los trazos que toque el puntero. Todo el gesto cuenta como un solo paso al deshacer. */
  borrador(e, n) {
    const radio = 5 / this.v.e + 2;
    const pasar = ev => {
      const [x, y] = this.v.punto(ev, n);
      for (const el of this.els.filter(q => q.pagina === n && q.tipo === 'trazo' && toca(q, x, y, radio + q.grosor / 2))) { this.els = this.els.filter(q => q !== el); this.borrarNodo(el); }
    };
    pasar(e);
    this.seguir(pasar, () => this.guardar());
    return true;
  }
  cerrar() { this.v.cerrar(); }
}

function toca({ puntos: p }, x, y, r) {
  for (let i = 1; i < p.length; i++) {
    const [a, b] = p[i - 1], dx = p[i][0] - a, dy = p[i][1] - b, t = Math.max(0, Math.min(1, ((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy || 1)));
    if (Math.hypot(x - a - t * dx, y - b - t * dy) <= r) return true;
  }
}
function caja(el) {
  const x = el.puntos.map(q => q[0]), y = el.puntos.map(q => q[1]);
  el.x = Math.min(...x); el.y = Math.min(...y); el.w = Math.max(...x) - el.x; el.h = Math.max(...y) - el.y;
}
/** Media móvil: quita el temblor del ratón sin cambiar el dibujo. */
function suavizar(p) {
  return p.map((q, i) => i === 0 || i === p.length - 1 ? q : [0, 1].map(k => (p[i - 1][k] + 2 * q[k] + p[i + 1][k]) / 4)).map(q => q.map(v => Math.round(v * 100) / 100));
}

/** Iconos de audio, comentario y adjunto: los mismos que dibuja el motor (apuntes.rs). */
function figuraAnotacion({ tipo, w, h: al, color: c }) {
  const linea = (p, g, col) => svg('polyline', { points: p.map(q => `${q[0] * w},${(1 - q[1]) * al}`).join(' '), fill: 'none', stroke: col, 'stroke-width': g, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' });
  if (tipo === 'audio') return [svg('ellipse', { cx: w / 2, cy: al / 2, rx: w / 2 - 0.5, ry: al / 2 - 0.5, fill: c }), svg('polygon', { points: `${w * 0.38},${al * 0.28} ${w * 0.38},${al * 0.72} ${w * 0.74},${al / 2}`, fill: '#fff' })];
  if (tipo === 'nota') return [svg('rect', { x: 0.5, y: 0.5, width: w - 1, height: al - 1, fill: c, style: `stroke:color-mix(in srgb, ${c} 70%, #000)`, 'stroke-width': 0.8 }), ...[0.7, 0.5, 0.3].map(k => linea([[0.22, k], [k < 0.4 ? 0.58 : 0.78, k]], al * 0.06, '#262626'))];
  return [svg('rect', { x: w * 0.12, y: 0.5, width: w * 0.76, height: al - 1, fill: '#fff', stroke: c }), linea([[0.42, 0.62], [0.42, 0.3], [0.5, 0.22], [0.6, 0.3], [0.6, 0.7], [0.5, 0.8], [0.4, 0.76]], al * 0.07, c)];
}

/** Aspecto de cada tipo. Tiene que coincidir con lo que dibuja el motor (editar.rs). */
export function contenido(el) {
  const g = el.grosor ?? 1.5;
  if (el.tipo === 'texto') return h('div.txt', { style: `font:${el.cursiva ? 'italic ' : ''}${el.negrita ? 'bold ' : ''}${el.tam}px/1.2 "${el.familia || 'Arial'}",Arial;color:${el.color};text-decoration:${el.subrayado ? 'underline' : 'none'};text-align:${{ centro: 'center', derecha: 'right' }[el.alinear] || 'left'};background:${el.relleno || 'none'};padding:${el.margen || 0}px` }, el.texto);
  if (el.tipo === 'imagen') return h('img', { src: verImagen(el.imagen), alt: '', draggable: false });
  if (el.tipo === 'resaltado') return h('div.lleno', { style: `background:${el.color}` });
  if (el.tipo === 'enlace') return h('div.zona-enlace' + (el.borde ? '.con-borde' : ''));
  if (el.tipo === 'tabla') {
    const total = el.altos?.length === el.filas.length ? el.altos.reduce((a, b) => a + b, 0) : 0;
    return h('table.tabla', { style: `font:${el.tam}px/1.2 "${el.familia || 'Arial'}",Arial;color:${el.color}` }, el.filas.map((f, i) => h('tr', { style: total ? `height:${el.altos[i] * el.h / total}px` : '' }, f.map(t => h(i || el.cabecera === false ? 'td' : 'th', t)))));
  }
  const s = svg('svg', { width: Math.max(1, el.w), height: Math.max(1, el.h) });
  if (['audio', 'nota', 'adjunto'].includes(el.tipo)) { s.append(...figuraAnotacion(el)); return s; }
  if (el.tipo === 'marcatexto') {
    for (const z of el.zonas) {
      const x = z.x - el.x, y = z.y - el.y, gr = Math.max(0.6, z.h * 0.07), raya = v => svg('path', { d: `M${x} ${v}h${z.w}`, stroke: el.color, 'stroke-width': gr });
      s.append(svg('rect', { x, y, width: z.w, height: z.h, fill: el.modo === 'resaltar' ? el.color : 'transparent' }));
      if (el.modo === 'subrayar') s.append(raya(y + z.h * 0.92));
      if (el.modo === 'tachar') s.append(raya(y + z.h * 0.58));
      if (el.modo === 'ondulado') s.append(svg('polyline', { points: Array.from({ length: Math.floor(z.w / 2) + 1 }, (_, k) => `${x + k * 2},${y + z.h * 0.92 - (k % 2) * 1.4}`).join(' '), fill: 'none', stroke: el.color, 'stroke-width': gr * 0.8 }));
    }
    return s;
  }
  const r = { stroke: g > 0 ? el.color : 'none', 'stroke-width': g, fill: el.relleno || 'none', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' };
  if (el.tipo === 'rectangulo') s.append(svg('rect', { width: el.w, height: el.h, ...r, 'stroke-linejoin': 'miter' }));
  else if (el.tipo === 'elipse') s.append(svg('ellipse', { cx: el.w / 2, cy: el.h / 2, rx: el.w / 2, ry: el.h / 2, ...r }));
  else if (el.puntos) {
    const q = el.puntos.map(p => [p[0] - el.x, p[1] - el.y]);
    s.append(svg('polyline', { points: q.join(' '), ...r, fill: 'none' }), svg('polyline', { points: q.join(' '), stroke: 'transparent', 'stroke-width': 12, fill: 'none' }));
    if (el.tipo === 'flecha') {
      const [a, b] = q.slice(-2), an = Math.atan2(b[1] - a[1], b[0] - a[0]), l = 6 + g * 3, pt = k => [b[0] - l * Math.cos(an + k), b[1] - l * Math.sin(an + k)];
      s.append(svg('polyline', { points: [pt(0.45), b, pt(-0.45)].join(' '), ...r, fill: 'none' }));
    }
  }
  return s;
}
