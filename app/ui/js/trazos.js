// Ventana para crear una firma, unas iniciales o un sello: dibujar, escribir o subir una imagen.
import { h, vaciar, dialogo, elegir, orden, aviso, segura, IMAGENES, puede } from './nucleo.js';
import { botones, casilla } from './opciones.js';

const LETRAS = ['Segoe Script', 'Ink Free', 'Lucida Handwriting', 'Brush Script MT', 'Freestyle Script', 'Comic Sans MS'];
const INCLUIDAS = ['Segoe Script', 'Ink Free', 'Comic Sans MS'];  // las que hay fuera de Windows
const TINTAS = [['#12275e', 'Azul'], ['#111111', 'Negro'], ['#b3211c', 'Rojo']];

/** Recorta los bordes transparentes. Devuelve {src, w, h} o null si está vacío. */
export function recortar(c) {
  const x = c.getContext('2d'), d = x.getImageData(0, 0, c.width, c.height).data;
  let a = c.width, b = c.height, e = -1, f = -1;
  for (let j = 0; j < c.height; j++) for (let i = 0; i < c.width; i++) if (d[(j * c.width + i) * 4 + 3] > 12) { if (i < a) a = i; if (i > e) e = i; if (j < b) b = j; if (j > f) f = j; }
  if (e < 0) return null;
  a = Math.max(0, a - 4); b = Math.max(0, b - 4); e = Math.min(c.width - 1, e + 4); f = Math.min(c.height - 1, f + 4);
  const r = h('canvas', { width: e - a + 1, height: f - b + 1 });
  r.getContext('2d').drawImage(c, -a, -b);
  return { src: r.toDataURL('image/png'), w: r.width, h: r.height };
}
const imagen = src => new Promise((ok, mal) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => mal('No se puede leer la imagen'); i.src = src; });

async function escrito(texto, letra, tinta) {
  await document.fonts.load(`40px "${letra}"`).catch(() => {});
  const c = h('canvas', { width: 1400, height: 420 }), x = c.getContext('2d');
  let t = 200;
  do { x.font = `${t}px "${letra}"`; t -= 10; } while (x.measureText(texto).width > 1300 && t > 30);
  x.fillStyle = tinta; x.textBaseline = 'middle'; x.fillText(texto, 40, 210);
  return recortar(c);
}

/** que: 'firma' | 'iniciales' | 'sello'. Devuelve {src, w, h} o undefined. */
export function pedirTrazo(que, nombre = '') {
  const titulos = { firma: 'Tu firma', iniciales: 'Tus iniciales', sello: 'Sello de empresa' };
  return dialogo(titulos[que], cerrar => {
    let modo = que === 'sello' ? 'subir' : 'dibujar', tinta = TINTAS[0][0], letra = LETRAS[0], subida = null, fondo = true;
    let texto = que === 'iniciales' ? nombre.split(/\s+/).map(p => p[0] || '').join('').toUpperCase() : nombre;
    const zona = h('div.lienzo'), pie = h('div.fila');
    let lienzo, trazos = [];
    const repintar = () => {
      const x = lienzo.getContext('2d');
      x.clearRect(0, 0, lienzo.width, lienzo.height);
      x.strokeStyle = x.fillStyle = tinta; x.lineCap = x.lineJoin = 'round';
      for (const t of trazos) {
        if (t.length < 3) { x.beginPath(); x.arc(t[0][0], t[0][1], 3, 0, 7); x.fill(); continue; }
        // Más rápido = más fino, como una pluma.
        for (let i = 1; i < t.length - 1; i++) {
          const v = Math.hypot(t[i][0] - t[i - 1][0], t[i][1] - t[i - 1][1]);
          t[i][2] ??= (t[i - 1][2] ?? 6) * 0.7 + Math.max(2.6, 7.5 - v * 0.09) * 0.3;
          x.lineWidth = t[i][2];
          x.beginPath();
          x.moveTo((t[i - 1][0] + t[i][0]) / 2, (t[i - 1][1] + t[i][1]) / 2);
          x.quadraticCurveTo(t[i][0], t[i][1], (t[i][0] + t[i + 1][0]) / 2, (t[i][1] + t[i + 1][1]) / 2);
          x.stroke();
        }
      }
    };
    const pintar = () => {
      vaciar(pie);
      if (modo === 'dibujar') {
        lienzo = h('canvas', { width: 1200, height: 400, 'aria-label': 'Zona para dibujar' });
        lienzo.onpointerdown = e => {
          lienzo.setPointerCapture(e.pointerId);
          const p = ev => { const r = lienzo.getBoundingClientRect(); return [(ev.clientX - r.left) * 1200 / r.width, (ev.clientY - r.top) * 400 / r.height]; };
          const t = [p(e)]; trazos.push(t); repintar();
          lienzo.onpointermove = ev => { for (const q of ev.getCoalescedEvents?.() || [ev]) t.push(p(q)); repintar(); };
          lienzo.onpointerup = lienzo.onpointercancel = () => lienzo.onpointermove = null;
        };
        vaciar(zona, lienzo, h('span.guia', 'Dibuja aquí con el ratón, el dedo o un lápiz'));
        repintar();
        pie.append(h('button', { type: 'button', onclick: () => { trazos.pop(); repintar(); } }, 'Quitar último trazo'), h('button', { type: 'button', onclick: () => { trazos = []; repintar(); } }, 'Borrar todo'));
      } else if (modo === 'escribir') {
        const l = h('div.letras', { role: 'radiogroup', 'aria-label': 'Tipo de letra' });
        const ver = () => vaciar(l, (puede.sistema === 'windows' ? LETRAS : INCLUIDAS).map(f => h('button', { type: 'button', role: 'radio', 'aria-checked': String(f === letra), style: `font-family:"${f}";color:${tinta}`, onclick: () => { letra = f; ver(); } }, texto || 'Escribe tu nombre')));
        vaciar(zona, h('input', { type: 'text', value: texto, placeholder: 'Escribe tu nombre', 'aria-label': 'Texto de la firma', autofocus: true, oninput: e => { texto = e.target.value; ver(); } }), l);
        ver();
      } else {
        const ver = async () => {
          vaciar(zona, subida ? h('img.subida', { src: subida.vista.src, alt: 'Imagen elegida' }) : h('p.guia', 'Una foto o un escaneo de la firma sobre papel blanco'));
        };
        const tratar = async () => {
          const i = await imagen(subida.orig), c = h('canvas', { width: i.naturalWidth, height: i.naturalHeight }), x = c.getContext('2d');
          x.drawImage(i, 0, 0);
          if (fondo) {
            const d = x.getImageData(0, 0, c.width, c.height), p = d.data;
            for (let k = 0; k < p.length; k += 4) { const m = Math.min(p[k], p[k + 1], p[k + 2]); p[k + 3] = Math.min(p[k + 3], Math.max(0, Math.min(255, (225 - m) * 4))); }
            x.putImageData(d, 0, 0);
          }
          subida.vista = recortar(c) || { src: subida.orig, w: i.naturalWidth, h: i.naturalHeight };
          ver();
        };
        pie.append(h('button', { type: 'button', onclick: segura(async () => { const [r] = await elegir(IMAGENES, false); if (r) { subida = { orig: await orden('leer_imagen', { ruta: r, max: 1400 }), vista: {} }; await tratar(); } }) }, 'Elegir imagen…'), casilla('Quitar el fondo blanco', fondo, v => { fondo = v; if (subida) tratar(); }));
        ver();
      }
      if (modo !== 'subir') pie.append(h('span.tintas', TINTAS.map(([c, t]) => h('button', { type: 'button', title: t, 'aria-label': 'Tinta: ' + t, 'aria-pressed': String(c === tinta), style: `background:${c}`, onclick: () => { tinta = c; pintar(); } }))));
    };
    pintar();
    const usar = async () => {
      const r = modo === 'dibujar' ? recortar(lienzo) : modo === 'escribir' ? texto.trim() && await escrito(texto.trim(), letra, tinta) : subida?.vista;
      r?.src ? cerrar(r) : aviso(modo === 'subir' ? 'Elige una imagen' : 'Todavía está en blanco', true);
    };
    return [botones([['dibujar', 'Dibujar'], ['escribir', 'Escribir'], ['subir', 'Subir imagen']], modo, v => { modo = v; pintar(); }, 'Modo'), zona, pie,
      h('footer', h('button', { onclick: () => cerrar() }, 'Cancelar'), h('button.primario', { onclick: usar }, 'Usar'))];
  }, 'ancho');
}
