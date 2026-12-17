// Visor de páginas: columna con desplazamiento, zoom y una capa por página en puntos del PDF.
import { h, boton, imagenPagina, vaciar } from './nucleo.js';

export class Visor {
  /** alMontar(n, capa, {w, h}) se llama una vez por página. La capa mide lo mismo que la página, en puntos. */
  constructor(archivo, { alMontar, alCambiar, extra } = {}) {
    this.a = archivo;
    this.e = 1; this.actual = 1; this.capas = {}; this.mezclas = {}; this.pags = [];
    this.alCambiar = alCambiar;
    this.zona = h('div.zona.hojas', { tabIndex: 0 });
    archivo.paginas.forEach((p, i) => {
      const img = h('img', { alt: `Página ${i + 1} de ${archivo.paginas.length}`, draggable: false });
      const capa = h('div.capa');
      const mezcla = h('div.mezcla');  // los subrayados: oscurecen la página en vez de taparla
      const nodo = h('div.hoja', img, mezcla, capa);
      nodo.dataset.n = i + 1;
      for (const x of [capa, mezcla]) { x.style.width = p.w + 'px'; x.style.height = p.h + 'px'; }
      this.pags.push({ nodo, img, capa, mezcla, p, ppp: 0 });
      this.capas[i + 1] = capa; this.mezclas[i + 1] = mezcla;
      this.zona.append(nodo);
      alMontar?.(i + 1, capa, p);
    });
    this.campo = h('input', { type: 'text', inputMode: 'numeric', 'aria-label': 'Página', onchange: () => this.ir(+this.campo.value || this.actual) });
    this.pct = h('button.plano', { type: 'button', title: 'Ajustar al ancho', onclick: () => this.ajustar() });
    this.barra = h('div.barra', h('div.grupo', boton('izq', 'Página anterior', () => this.ir(this.actual - 1)), this.campo, h('span', ` de ${archivo.paginas.length}`), boton('der', 'Página siguiente', () => this.ir(this.actual + 1))),
      extra, h('div.grupo', boton('menos', 'Alejar', () => this.zoom(1 / 1.2)), this.pct, boton('mas', 'Acercar', () => this.zoom(1.2))));
    this.nodo = h('div.visor', this.barra, this.zona);
    this.io = new IntersectionObserver(es => es.forEach(x => { const q = this.pags[x.target.dataset.n - 1]; q.visible = x.isIntersecting; q.visible ? this.pintar(q) : this.soltar(q); }), { root: this.zona, rootMargin: '600px' });
    this.pags.forEach(q => this.io.observe(q.nodo));
    this.zona.addEventListener('scroll', () => this.leerActual(), { passive: true });
    this.zona.addEventListener('wheel', e => { if (e.ctrlKey) { e.preventDefault(); this.zoom(e.deltaY < 0 ? 1.12 : 1 / 1.12); } }, { passive: false });
    this.ro = new ResizeObserver(() => requestAnimationFrame(() => { if (!this.manual) this.ajustar(); }));
    this.ro.observe(this.zona);
  }
  ajustar() {
    this.manual = false;
    const ancho = Math.max(...this.a.paginas.map(p => p.w));
    const hueco = this.zona.clientWidth - (this.zona.clientWidth < 600 ? 18 : 48);
    if (hueco > 50) this.escala(Math.min(hueco / ancho, 1.6));
  }
  zoom(f) { this.manual = true; this.escala(this.e * f); this.alZoom?.(this.e); }
  escala(e) {
    e = Math.min(5, Math.max(0.15, e));
    const z = this.zona, razon = (z.scrollTop + z.clientHeight / 2) / Math.max(1, z.scrollHeight);
    this.e = e;
    this.zona.style.setProperty('--inv', 1 / e);
    for (const q of this.pags) {
      q.nodo.style.width = q.p.w * e + 'px'; q.nodo.style.height = q.p.h * e + 'px';
      q.capa.style.transform = q.mezcla.style.transform = `scale(${e})`;
    }
    if (z.scrollTop) z.scrollTop = razon * z.scrollHeight - z.clientHeight / 2;
    this.pct.textContent = Math.round(e * 100) + ' %';
    clearTimeout(this.reloj);
    this.reloj = setTimeout(() => this.pags.filter(q => q.visible).forEach(q => this.pintar(q)), 120);
    this.leerActual();
  }
  async pintar(q) {
    const ppp = Math.min(320, Math.round(72 * this.e * devicePixelRatio));
    if (q.ppp && Math.abs(q.ppp - ppp) < ppp * 0.05) return;
    q.ppp = ppp;
    try {
      const u = await imagenPagina(this.a, +q.nodo.dataset.n, ppp, () => q.visible && q.ppp === ppp && q.nodo.isConnected);
      if (!u) { if (q.ppp === ppp) q.ppp = 0; return; }
      if (q.ppp !== ppp) return URL.revokeObjectURL(u);
      if (q.url) URL.revokeObjectURL(q.url);
      q.img.src = q.url = u;
    } catch { q.nodo.classList.add('rota'); }
  }
  soltar(q) { if (q.url) { URL.revokeObjectURL(q.url); q.img.removeAttribute('src'); } q.url = null; q.ppp = 0; }
  leerActual() {
    const c = this.zona.scrollTop + this.zona.clientHeight * 0.4;
    let n = 1;
    for (const q of this.pags) if (q.nodo.offsetTop <= c) n = +q.nodo.dataset.n; else break;
    this.campo.value = n;
    if (n !== this.actual) { this.actual = n; this.alCambiar?.(n); }
  }
  ir(n, y = 0) {
    n = Math.min(this.pags.length, Math.max(1, n));
    this.zona.scrollTop = this.pags[n - 1].nodo.offsetTop - 16 + Math.max(0, y * this.e - 120);
    this.leerActual();
  }
  /** Posición del puntero en puntos de la página. */
  punto(ev, n) {
    const r = this.capas[n].getBoundingClientRect(), p = this.a.paginas[n - 1];
    return [Math.min(p.w, Math.max(0, (ev.clientX - r.left) / this.e)), Math.min(p.h, Math.max(0, (ev.clientY - r.top) / this.e))];
  }
  cerrar() { this.io.disconnect(); this.ro.disconnect(); this.pags.forEach(q => this.soltar(q)); vaciar(this.nodo); }
}

/** Dibuja marcas de solo lectura (resultados de búsqueda, diferencias...). */
export function marcar(visor, zonas, clase) {
  return zonas.map(z => {
    const m = h('div.marca.' + clase, { style: `left:${z.x}px;top:${z.y}px;width:${z.w}px;height:${z.h}px` });
    visor.capas[z.pagina]?.append(m);
    return m;
  });
}
