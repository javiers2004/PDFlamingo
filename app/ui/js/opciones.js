// Formularios de opciones a partir del catálogo.
import { h, vaciar, elegir, nombre, entorno, boton, puede } from './nucleo.js';

let serie = 0;
export const campo = (titulo, control, ayuda) => {
  const id = 'c' + ++serie;
  const c = control.matches?.('input,select,textarea') ? control : control.querySelector?.('input,select,textarea');
  if (c) c.id = id;
  return h('div.campo', h('label', { for: id }, titulo), control, ayuda && h('small', ayuda));
};
export const lista = (op, valor, f, extra = {}) => {
  const s = h('select', { onchange: () => f(s.value), ...extra }, op.map(([v, t]) => h('option', { value: v }, t)));
  s.value = valor ?? op[0]?.[0];
  return s;
};
export const casilla = (titulo, valor, f, ayuda) => h('label.si', h('input', { type: 'checkbox', checked: !!valor, onchange: e => f(e.target.checked) }), h('span', titulo, ayuda && h('small', ayuda)));
export const botones = (op, valor, f, titulo) => {
  const n = h('div.segmento', { role: 'group', 'aria-label': titulo });
  const b = op.map(([v, t]) => h('button', { type: 'button', 'aria-pressed': String(v === valor), onclick: () => { b.forEach((x, i) => x.setAttribute('aria-pressed', String(op[i][0] === v))); f(v); } }, t));
  n.append(...b);
  return n;
};
export const numero = (valor, f, { min, max, paso = 1 } = {}) => {
  const i = h('input', { type: 'number', value: String(valor), min, max, step: paso, oninput: () => { if (i.value !== '' && i.validity.valid) f(+i.value); }, onchange: () => { if (i.value === '' || !i.validity.valid) i.value = valor; else valor = +i.value; } });
  return i;
};
export const texto = (valor, f, extra = {}) => { const i = h('input', { type: 'text', value: valor || '', oninput: () => f(i.value), ...extra }); return i; };
export const color = (valor, f) => h('input', { type: 'color', value: valor, oninput: e => f(e.target.value) });

const CREAR = {
  texto: (o, v, f) => o.sug ? h('div', texto(v, f, { list: 'sug-' + o.k }), h('datalist', { id: 'sug-' + o.k }, o.sug.map(s => h('option', { value: s })))) : texto(v, f, { placeholder: o.pl || '' }),
  clave: (o, v, f) => texto(v, f, { type: 'password', autocomplete: 'new-password' }),
  paginas: (o, v, f) => texto(v, f, { placeholder: o.obl ? 'Por ejemplo: 1, 3-5' : 'Todas (o por ejemplo: 1, 3-5, fin)' }),
  num: (o, v, f) => numero(v, f, o),
  color: (o, v, f) => color(v, f),
  lista: (o, v, f) => lista(o.op, v, f),
  botones: (o, v, f) => botones(o.op, v, f, o.n),
  rango: (o, v, f) => { const s = h('output', v + o.ud); return h('div.fila', h('input', { type: 'range', min: o.min, max: o.max, value: String(v), oninput: e => { s.textContent = e.target.value + o.ud; f(+e.target.value); } }), s); },
  radio: (o, v, f) => h('div.radios', { role: 'radiogroup', 'aria-label': o.n }, o.op.map(([val, t, d]) => h('label', h('input', { type: 'radio', name: 'r' + o.k, value: val, checked: val === v, onchange: () => f(val) }), h('span', h('b', t), h('small', d))))),
  posicion: (o, v, f) => {
    const n = h('div.posiciones', { role: 'group', 'aria-label': o.n });
    for (const fila of o.filas) for (const col of ['izquierda', 'centro', 'derecha']) {
      const k = fila ? `${fila}-${col}` : col;
      n.append(h('button', { type: 'button', title: k.replace('-', ', '), 'aria-label': k.replace('-', ', '), 'aria-pressed': String(k === v), onclick: e => { n.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', 'false')); e.currentTarget.setAttribute('aria-pressed', 'true'); f(k); } }));
    }
    return n;
  },
  formato: (o, v, f) => {
    const t = texto(v, f);
    return h('div.columna', t, h('div.fichas', o.op.map(([val, e]) => h('button', { type: 'button', onclick: () => { t.value = val; f(val); } }, e))));
  },
  archivo: (o, v, f) => {
    const b = h('button', { type: 'button', onclick: async () => { const [r] = await elegir(o.exts, false); if (r) { b.textContent = nombre(r); b.title = r; f(r); } } }, v ? nombre(v) : 'Elegir archivo…');
    return b;
  },
  idioma: (o, v, f) => {
    const s = lista([['auto', 'Automático']], 'auto', f);
    entorno().then(e => { s.append(...e.idiomas.map(i => h('option', { value: i.valor }, i.texto))); s.value = v; });
    return h('div.columna', s, puede.sistema === 'windows' && h('small', 'Para añadir idiomas: Configuración de Windows > Hora e idioma > Idioma y región.'));
  },
};

/** Pinta las opciones y mantiene `op` al día. */
export function formulario(defs, op, alCambiar = () => {}) {
  const filas = defs.map(o => {
    const f = v => { op[o.k] = v; ver(); alCambiar(o.k); };
    const c = o.t === 'si' ? casilla(o.n, op[o.k], f, o.ayuda) : campo(o.n, CREAR[o.t](o, op[o.k], f), o.ayuda);
    c.dataset.k = o.k;
    return [o, c];
  });
  const ver = () => filas.forEach(([o, c]) => c.hidden = !!o.si && !o.si(op));
  ver();
  return h('div.opciones', filas.map(x => x[1]));
}

/** Opciones visibles, comprobadas. Lanza un mensaje claro si falta algo. */
export function recoger(defs, op) {
  const r = {};
  for (const o of defs) {
    if (o.si && !o.si(op)) continue;
    if (o.obl && !String(op[o.k] ?? '').trim()) throw `Falta completar «${o.n}»`;
    r[o.k] = op[o.k];
  }
  if ('repetida' in r) { if (r.repetida !== r.nueva_clave) throw 'Las dos contraseñas no coinciden'; delete r.repetida; }
  return r;
}

/** «1-3, 5» ↔ conjunto de páginas. */
export function leerPaginas(t, total) {
  const s = new Set();
  for (const p of String(t).toLowerCase().split(/[,;]/).map(x => x.trim()).filter(Boolean)) {
    if (p === 'pares' || p === 'impares') { for (let i = p === 'pares' ? 2 : 1; i <= total; i += 2) s.add(i); continue; }
    const [a, b = a] = p.split('-').map(x => /^(fin|última|ultima)$/.test(x.trim()) ? total : parseInt(x));
    if (a > 0 && b > 0) for (let i = Math.min(a, b); i <= Math.min(total, Math.max(a, b)); i++) s.add(i);
  }
  return s;
}
export function escribirPaginas(s) {
  const l = [...s].sort((a, b) => a - b), r = [];
  for (let i = 0; i < l.length; i++) { const a = l[i]; while (l[i + 1] === l[i] + 1) i++; r.push(a === l[i] ? a : `${a}-${l[i]}`); }
  return r.join(', ');
}
/** Botones de deshacer y rehacer de un editor. */
export const historial = ed => h('div.grupo', boton('deshacer', 'Deshacer (Ctrl+Z)', () => ed().deshacer()), boton('rehacer', 'Rehacer (Ctrl+Y)', () => ed().rehacer()));
