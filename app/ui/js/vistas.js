// Espacios de trabajo sencillos: archivos, páginas, organizar, recortar, comparar, escanear, web y lector.
// Cada vista recibe la sesión S y devuelve {espacio, panel, opciones(), archivos?(), cerrar?()}.
import { NOMBRE, h, vaciar, boton, orden, miniatura, ordenable, mudar, paginas, mensaje, segura, icono, I, preparar, aviso, confirmar, guardarComo, ext, puede, movil, elegirMovil, IMAGENES, publicar, abrirFuera, SITIO } from './nucleo.js';
import { NOMBRES, destinoEnlace, reproductor } from './apuntes.js';
import { formulario, recoger, leerPaginas, escribirPaginas, botones, campo, numero, texto, casilla, lista } from './opciones.js';
import { Visor, marcar } from './visor.js';
import { Editor } from './editor.js';
const ORDENAR = () => movil ? ' · mantén pulsado para mover' : ' · arrastra para ordenar';

/** Única contraseña común a todos los archivos, que es lo que admite el motor. */
export function claveDe(archivos) {
  const c = [...new Set(archivos.map(a => a.clave).filter(Boolean))];
  if (c.length > 1) throw 'Los archivos tienen contraseñas distintas. Quítaselas antes con Desbloquear PDF';
  return c[0] || null;
}

// ---------- Tarjetas de archivos ----------
export function archivos(S) {
  const { t } = S;
  const rejilla = h('div.tarjetas' + (t.orden ? '.ordenables' : ''));
  const pintar = () => vaciar(rejilla, S.archivos.map((a, i) => h('div.tarjeta', { 'data-orden': t.orden ? i : null, tabIndex: t.orden ? 0 : -1, title: a.ruta },
    miniatura(a, 1, 150), h('strong', a.nombre), a.problema ? h('small.malo', a.problema) : a.paginas && h('small', paginas(a.paginas.length)),
    boton('cerrar', 'Quitar ' + a.nombre, () => S.quitar(a)))));
  pintar();
  if (t.orden) ordenable(rejilla, (a, b) => { mudar(S.archivos, a, b); pintar(); });
  const total = S.archivos.reduce((s, a) => s + (a.paginas?.length || 0), 0);
  const barra = h('div.barra', h('div.grupo', h('button', { onclick: () => S.anadir() }, icono(I.mas, 16), 'Añadir archivos'),
    t.orden && S.archivos.length > 1 && h('button', { onclick: () => { const n = S.archivos.map(a => a.nombre), as = [...n].sort((a, b) => a.localeCompare(b, 'es', { numeric: true })); S.archivos.sort((a, b) => a.nombre.localeCompare(b.nombre, 'es', { numeric: true })); if (n.join() === as.join()) S.archivos.reverse(); pintar(); } }, 'Ordenar por nombre')),
    h('span.suave', `${S.archivos.length} ${S.archivos.length === 1 ? 'archivo' : 'archivos'}${total ? ' · ' + paginas(total) : ''}${t.orden && S.archivos.length > 1 ? ORDENAR() : ''}`));
  const p = t.previa ? previa(S) : null;
  return {
    espacio: h('div.visor', barra, h('div.zona', rejilla, p?.nodo)),
    panel: formulario(t.op, S.op, () => p?.pedir()),
    opciones: () => recoger(t.op, S.op),
  };
}

/** Vista previa real: ejecuta la herramienta en una carpeta temporal y enseña la página. */
function previa(S) {
  let n = 1, reloj, vez = 0, url;
  const img = h('img', { alt: 'Vista previa' }), pie = h('span'), nota = h('small.suave');
  const caja = h('div.previa', h('div.grupo', boton('izq', 'Página anterior', () => mover(-1)), pie, boton('der', 'Página siguiente', () => mover(1)), nota), img);
  const a = () => S.archivos.find(x => x.paginas);
  const mover = d => { n = Math.max(1, Math.min(a()?.paginas.length || 1, n + d)); pedir(0); };
  const pedir = (ms = 350) => {
    clearTimeout(reloj);
    const f = a();
    caja.hidden = !f;
    if (!f) return;
    pie.textContent = `Vista previa · página ${n} de ${f.paginas.length}`;
    reloj = setTimeout(async () => {
      const yo = ++vez;
      caja.classList.add('cargando');
      try {
        const b = await orden('previa', { id: S.motor, rutas: [f.ruta], opciones: { ...recoger(S.t.op, S.op), clave: f.clave }, n, ppp: 110 });
        if (yo !== vez) return;
        URL.revokeObjectURL(url);
        img.src = url = URL.createObjectURL(new Blob([b], { type: 'image/jpeg' }));
        nota.textContent = '';
      } catch (e) { if (yo === vez) nota.textContent = mensaje(e); }
      if (yo === vez) caja.classList.remove('cargando');
    }, ms);
  };
  pedir(0);
  return { nodo: caja, pedir };
}

// ---------- Elegir páginas ----------
export function paginasVista(S) {
  const a = S.archivos[0], total = a.paginas.length, quita = S.t.id === 'eliminar';
  const sel = leerPaginas(S.op.paginas || '', total);
  let ultima = null;
  const rejilla = h('div.paginas' + (quita ? '.quita' : ''), a.paginas.map((_, i) => h('button.pagina', { type: 'button', 'aria-pressed': 'false', onclick: e => {
    const n = i + 1, poner = !sel.has(n);
    if (e.shiftKey && ultima) for (let k = Math.min(ultima, n); k <= Math.max(ultima, n); k++) poner ? sel.add(k) : sel.delete(k);
    else poner ? sel.add(n) : sel.delete(n);
    ultima = n; escribir();
  } }, miniatura(a, i + 1, 130), h('span.num', String(i + 1)))));
  const cuenta = h('span.suave');
  const form = formulario(S.t.op, S.op, () => { sel.clear(); leerPaginas(S.op.paginas, total).forEach(x => sel.add(x)); ver(); });
  const ver = () => { [...rejilla.children].forEach((b, i) => b.setAttribute('aria-pressed', String(sel.has(i + 1)))); cuenta.textContent = `${sel.size} de ${total} seleccionadas`; };
  const escribir = () => { S.op.paginas = escribirPaginas(sel); form.querySelector('input').value = S.op.paginas; ver(); };
  const marca = f => () => { sel.clear(); for (let i = 1; i <= total; i++) if (f(i)) sel.add(i); escribir(); };
  ver();
  return {
    espacio: h('div.visor', h('div.barra', h('div.grupo', h('button', { onclick: marca(() => true) }, 'Todas'), h('button', { onclick: marca(() => false) }, 'Ninguna'), h('button', { onclick: marca(i => i % 2) }, 'Impares'), h('button', { onclick: marca(i => i % 2 === 0) }, 'Pares')), cuenta), h('div.zona', rejilla)),
    panel: [h('p.suave', movil ? 'Toca las páginas que quieras.' : 'Haz clic en las páginas. Con Mayús eliges un tramo.'), form],
    opciones: () => recoger(S.t.op, S.op),
  };
}

// ---------- Organizar ----------
export function organizar(S) {
  // Se conserva al añadir otro PDF: sus páginas van al final.
  S.piezas ||= [];
  for (const a of S.archivos) if (!S.piezas.some(p => p.a === a) && a.paginas && !a.puesto) { a.puesto = true; a.paginas.forEach((_, i) => S.piezas.push({ a, pagina: i + 1, giro: 0 })); }
  S.piezas = S.piezas.filter(p => !p.a || S.archivos.includes(p.a));
  const colores = ['#c8342c', '#2b6cb0', '#3a7d44', '#7b4bb3', '#b7791f', '#1f6f78'];
  const rejilla = h('div.paginas.ordenables'), cuenta = h('span.suave');
  const pintar = () => {
    cuenta.textContent = paginas(S.piezas.length) + ORDENAR();
    vaciar(rejilla, S.piezas.map((p, i) => {
      const m = p.a ? miniatura(p.a, p.pagina, 130) : h('span.mini.blanca');
      if (p.giro) m.style.transform = `rotate(${p.giro}deg)` + (p.giro % 180 ? ' scale(.72)' : '');
      return h('div.pagina', { 'data-orden': i, tabIndex: 0 }, m, h('span.num', { style: S.archivos.length > 1 && p.a ? `border-bottom:3px solid ${colores[S.archivos.indexOf(p.a) % 6]}` : '', title: p.a?.nombre }, p.a ? String(p.pagina) : 'En blanco'),
        h('span.acciones', p.a && boton('girar', 'Girar', () => { p.giro = (p.giro + 90) % 360; pintar(); }), boton('copiar', 'Duplicar', () => { S.piezas.splice(i + 1, 0, { ...p }); pintar(); }), boton('papelera', 'Eliminar', () => { S.piezas.splice(i, 1); pintar(); })));
    }));
  };
  pintar();
  ordenable(rejilla, (a, b) => { mudar(S.piezas, a, b); pintar(); });
  return {
    espacio: h('div.visor', h('div.barra', h('div.grupo', h('button', { onclick: () => S.anadir() }, icono(I.mas, 16), 'Añadir PDF'), h('button', { onclick: () => { S.piezas.push({ blanco: true, giro: 0 }); pintar(); rejilla.lastChild.scrollIntoView(); } }, 'Página en blanco')), cuenta), h('div.zona', rejilla)),
    panel: h('div.columna', h('button', { onclick: () => { S.piezas.forEach(p => p.giro = (p.giro + 90) % 360); pintar(); } }, 'Girar todas'), h('button', { onclick: () => { S.piezas.reverse(); pintar(); } }, 'Invertir el orden'),
      h('button', { onclick: () => { S.archivos.forEach(a => a.puesto = false); S.piezas = null; S.montar(); } }, 'Restablecer'), S.archivos.length > 1 && h('ul.leyenda', S.archivos.map((a, i) => h('li', { style: `--c:${colores[i % 6]}` }, a.nombre, boton('cerrar', 'Quitar ' + a.nombre, () => S.quitar(a))))), !movil && h('p.suave', 'Con el teclado: elige una página y pulsa Ctrl + flechas para moverla.')),
    opciones: () => {
      if (!S.piezas.some(p => p.a)) throw 'El documento tiene que conservar alguna página';
      return { secuencia: S.piezas.map(p => p.a ? { archivo: S.archivos.indexOf(p.a), pagina: p.pagina, giro: p.giro } : { blanco: true }) };
    },
  };
}

// ---------- Recortar ----------
export function recortar(S) {
  const a = S.archivos[0], mm = 72 / 25.4;
  const o = S.op.ambito ? S.op : Object.assign(S.op, { ambito: 'todas', paginas: '', m: { arriba: 0, abajo: 0, izquierda: 0, derecha: 0 } });
  const ed = new Editor(a, { girar: false, barra: h('span.suave', 'Arrastra sobre la página para elegir la zona'), nuevo: () => ({ tipo: 'recorte', seguir: true }), dibujar: () => h('div.lleno'), alCambiar: () => medir() });
  const nums = {};
  let mudo = false;
  const medir = () => {
    if (mudo) return;
    const z = ed.els.at(-1);
    if (ed.els.length > 1) { mudo = true; ed.els.slice(0, -1).forEach(e => ed.quitar(e)); mudo = false; }
    const p = ed.pag(z?.pagina || 1), r = v => Math.max(0, Math.round(v / mm * 10) / 10);
    Object.assign(o.m, z ? { arriba: r(z.y), izquierda: r(z.x), abajo: r(p.h - z.y - z.h), derecha: r(p.w - z.x - z.w) } : { arriba: 0, abajo: 0, izquierda: 0, derecha: 0 });
    for (const k in nums) nums[k].value = o.m[k];
    ed.herramienta(z ? null : 'recorte');
  };
  const mover = () => {
    mudo = true;
    ed.els.slice().forEach(e => ed.quitar(e));
    const n = ed.v.actual, p = ed.pag(n), { arriba, abajo, izquierda, derecha } = o.m;
    if (arriba + abajo + izquierda + derecha > 0) ed.anadir({ tipo: 'recorte', pagina: n, x: izquierda * mm, y: arriba * mm, w: Math.max(5, p.w - (izquierda + derecha) * mm), h: Math.max(5, p.h - (arriba + abajo) * mm) });
    ed.herramienta(ed.els.length ? null : 'recorte');
    mudo = false;
  };
  for (const k of ['arriba', 'abajo', 'izquierda', 'derecha']) nums[k] = numero(o.m[k], v => { o.m[k] = v; mover(); }, { min: 0, paso: 0.1 });
  mover();
  const cual = h('div');
  const ver = () => vaciar(cual, o.ambito === 'algunas' && campo('Páginas', texto(o.paginas, v => o.paginas = v, { placeholder: '1, 3-5' })));
  ver();
  return {
    espacio: ed.nodo,
    panel: [h('h3', 'Márgenes que se quitan (mm)'), h('div.dos', ['arriba', 'abajo', 'izquierda', 'derecha'].map(k => campo(k[0].toUpperCase() + k.slice(1), nums[k]))), h('button', { onclick: () => ed.els.slice().forEach(e => ed.quitar(e)) }, 'Restablecer'),
      campo('Aplicar a', lista([['todas', 'Todas las páginas'], ['actual', 'Solo la página actual'], ['algunas', 'Algunas páginas']], o.ambito, v => { o.ambito = v; ver(); })), cual,
      h('p.nota', 'Recortar oculta lo que queda fuera, pero no lo borra del archivo. Para eliminar datos de verdad, usa Censurar PDF.')],
    opciones: () => {
      const z = ed.els[0];
      if (!z) throw 'Elige la zona que quieres conservar';
      return { ...o.m, paginas: o.ambito === 'actual' ? String(z.pagina) : o.ambito === 'algunas' ? o.paginas : '' };
    },
    cerrar: () => ed.cerrar(),
  };
}

// ---------- Comparar ----------
export function comparar(S) {
  const [a, b] = S.archivos;
  S.op.modo ||= 'texto';
  const va = new Visor(a, { extra: h('span.suave', a.nombre) }), vb = new Visor(b, { extra: h('span.suave', b.nombre) });
  let junto = true, quien = null, soltar;
  const unir = (x, y) => x.zona.addEventListener('scroll', () => {
    if (!junto || quien === y) return;
    quien = x; clearTimeout(soltar); soltar = setTimeout(() => quien = null, 120);
    // Se alinea por página y altura, no por porcentaje: los documentos pueden tener distinta longitud.
    const q = x.pags[x.actual - 1], r = y.pags[Math.min(y.pags.length, x.actual) - 1];
    y.zona.scrollTop = r.nodo.offsetTop + (x.zona.scrollTop - q.nodo.offsetTop) * r.nodo.offsetHeight / q.nodo.offsetHeight;
  }, { passive: true });
  unir(va, vb); unir(vb, va);
  for (const [x, y] of [[va, vb], [vb, va]]) x.alZoom = e => { y.manual = true; y.escala(e); };
  const res = h('div.cambios'), doble = h('div.doble', va.nodo, vb.nodo), sobre = h('div.doble', { hidden: true });
  let marcas = [], vs = null;
  const mirar = async () => {
    vaciar(res, h('p.suave', 'Comparando…'));
    marcas.forEach(m => m.remove()); marcas = [];
    const sup = S.op.modo === 'superponer';
    doble.hidden = sup; sobre.hidden = !sup;
    if (sup) {
      vaciar(res, h('p', h('span.punto', { style: '--c:#d92626' }), 'Solo en ', h('b', a.nombre)), h('p', h('span.punto', { style: '--c:#1a5ad9' }), 'Solo en ', h('b', b.nombre)), h('p.suave', 'Lo que coincide se ve en gris.'));
      if (vs) return;
      vaciar(sobre, h('p.suave', 'Superponiendo las páginas…'));
      const f = await preparar(await orden('previa_pdf', { id: 'comparar', rutas: [a.ruta, b.ruta], opciones: { modo: 'superponer', clave: claveDe([a, b]) } }));
      vs = new Visor(f);
      vaciar(sobre, vs.nodo);
      return;
    }
    const d = await orden('diferencias', { a: a.ruta, b: b.ruta, opciones: { clave: claveDe([a, b]) } });
    if (d.sin_texto) return vaciar(res, h('p.nota', 'Alguno de los PDF no tiene texto seleccionable. Usa «Superponer» o pásale antes OCR PDF.'));
    const colores = { eliminado: 'rojo', añadido: 'verde', cambiado: 'ambar' };
    const l = d.cambios.map((c, i) => {
      const ma = marcar(va, c.a, colores[c.tipo]), mb = marcar(vb, c.b, colores[c.tipo]);
      marcas.push(...ma, ...mb);
      return h('button.cambio.' + colores[c.tipo], { type: 'button', onclick: () => {
        marcas.forEach(m => m.classList.remove('viva'));
        [...ma, ...mb].forEach(m => m.classList.add('viva'));
        const antes = junto; junto = false;
        if (c.a[0]) va.ir(c.a[0].pagina, c.a[0].y); if (c.b[0]) vb.ir(c.b[0].pagina, c.b[0].y);
        setTimeout(() => junto = antes, 200);
      } }, h('b', c.tipo[0].toUpperCase() + c.tipo.slice(1)), c.antes && h('del', corto(c.antes)), c.despues && h('ins', corto(c.despues)));
    });
    vaciar(res, h('p', h('b', d.cambios.length ? `${d.cambios.length} ${d.cambios.length === 1 ? 'cambio' : 'cambios'}` : 'El texto es idéntico')), l);
  };
  const lanzar = () => mirar().catch(e => vaciar(res, h('p.nota', mensaje(e))));
  setTimeout(lanzar);
  return {
    espacio: h('div.visor', doble, sobre),
    panel: [botones([['texto', 'Texto'], ['superponer', 'Superponer']], S.op.modo, v => { S.op.modo = v; lanzar(); }, 'Modo'), casilla('Desplazar los dos a la vez', true, v => junto = v), h('button', { onclick: () => { S.archivos.reverse(); S.montar(); } }, 'Intercambiar documentos'), res],
    opciones: () => ({ modo: S.op.modo }),
    cerrar: () => { va.cerrar(); vb.cerrar(); vs?.cerrar(); },
  };
}
const corto = t => t.length > 160 ? t.slice(0, 160) + '…' : t;

// ---------- Escanear ----------
/** En el propio móvil la cámara está a mano: no hace falta servidor ni escáner. */
function camara(S, base) {
  const pedir = c => segura(async () => S.agregar(await elegirMovil({ exts: IMAGENES, multiple: !c, camara: c })));
  return { ...base, panel: [h('button.primario', { onclick: pedir(true) }, S.archivos.length ? 'Hacer otra foto' : 'Hacer una foto'), h('button', { onclick: pedir(false) }, 'Elegir fotos'), h('hr'), formulario(S.t.op, S.op)] };
}
export function escanear(S) {
  const base = S.archivos.length ? archivos(S) : { espacio: h('div.vacio', icono(S.t.ic, 44), h('p', 'Aquí aparecerán las páginas escaneadas'), !movil && h('button', { onclick: () => S.anadir() }, 'Añadir imágenes del equipo')), opciones: () => recoger(S.t.op, S.op) };
  if (movil) return camara(S, base);
  const caja = h('div.columna');
  const conMovil = async () => {
    S.movil ||= { datos: await orden('movil_iniciar'), vistas: 0 };
    vaciar(caja, h('img.qr', { src: S.movil.datos.qr, alt: 'Código QR' }), h('p', 'Escanea el código con la cámara del móvil. Los dos equipos tienen que estar en la misma red wifi.'), h('small.url', S.movil.datos.url), h('p.suave', 'Si el móvil no conecta, permite ' + NOMBRE + ' en el cortafuegos del ordenador. La conexión se cierra sola a los 20 minutos.'),
      h('button', { onclick: () => { parar(); inicio(); } }, 'Cerrar conexión'));
    clearInterval(S.reloj);
    S.reloj = setInterval(async () => {
      const r = await orden('movil_recibidas');
      if (r.length > S.movil?.vistas) { const n = r.slice(S.movil.vistas); S.movil.vistas = r.length; S.agregar(n); }
    }, 1200);
  };
  const parar = () => { clearInterval(S.reloj); if (S.movil) orden('movil_parar'); S.movil = null; };
  const inicio = () => vaciar(caja, h('button.primario', { onclick: segura(conMovil) }, 'Usar la cámara del móvil'), puede.escaner && h('button', { onclick: segura(async e => { const b = e.currentTarget; b.disabled = true; try { S.agregar([await orden('escanear')]); } finally { b.disabled = false; } }) }, 'Usar un escáner'));
  S.alSalir = parar;
  S.movil ? conMovil() : inicio();
  return { ...base, panel: [caja, h('hr'), formulario(S.t.op, S.op)] };
}

// ---------- Web ----------
export function web(S) {
  S.op.url ??= '';
  const t = h('textarea', { rows: 4, placeholder: 'https://ejemplo.com', spellcheck: false, oninput: () => S.op.url = t.value });
  t.value = S.op.url;
  const l = S.archivos.length ? h('ul.leyenda', S.archivos.map(a => h('li', a.nombre, boton('cerrar', 'Quitar ' + a.nombre, () => S.quitar(a))))) : h('p.suave', 'También puedes arrastrar aquí archivos HTML.');
  return {
    espacio: h('div.visor', h('div.zona', h('div.hoja-form', campo('Direcciones web, una por línea', t, 'Se abren con un navegador del equipo, sin tus sesiones iniciadas.'), l, h('button', { onclick: () => S.anadir() }, 'Elegir archivos HTML…')))),
    panel: formulario(S.t.op, S.op),
    opciones: () => {
      const u = S.op.url.split(/\s+/).filter(Boolean).map(x => /^https?:\/\//i.test(x) ? x : 'https://' + x);
      if (!u.length && !S.archivos.length) throw 'Escribe una dirección o añade un archivo HTML';
      return { ...recoger(S.t.op, S.op), ...(u.length && { url: u.join('\n') }) };
    },
  };
}

// ---------- Lector ----------
/** Enlaces, comentarios, audios y adjuntos del PDF, para usarlos mientras se lee. */
function lectura(a, v, alSaber) {
  const pedir = k => orden(k, { ruta: a.ruta, clave: a.clave }).catch(() => []);
  let abierta = null;
  const cerrar = () => { if (abierta?.sonido) abierta.sonido.soltar(); abierta?.remove(); abierta = null; };
  const enlace = segura(async e => {
    if (e.tipo === 'pagina') return v.ir(e.pagina);
    if (e.tipo === 'web') return orden('abrir_web', { url: e.url });
    if (await confirmar('¿Abrir este archivo?', e.ruta, 'Abrir')) await abrirFuera(e.ruta);
  });
  const guardar = x => segura(async () => {
    const destino = movil ? await orden('importar_abrir', { nombre: x.nombre, publico: true }) : await guardarComo(x.nombre);
    if (!destino) return;
    await orden('adjunto', { ruta: a.ruta, clave: a.clave, id: x.id, destino });
    publicar(destino);
    aviso(movil ? 'Guardado en ' + SITIO() : 'Guardado');
  });
  const mostrar = x => {
    const otra = abierta?.dataset.id !== x.id;
    cerrar();
    if (!otra) return;
    const p = a.paginas[x.pagina - 1], derecha = x.x > p.w / 2;
    const sonido = x.tipo === 'audio' && reproductor(() => orden('adjunto', { ruta: a.ruta, clave: a.clave, id: x.id, destino: null }), ext(x.nombre));
    abierta = h('div.ficha-nota', { 'data-id': x.id, style: `top:${x.y + x.h + 4}px;${derecha ? `right:${p.w - x.x - x.w}px;transform-origin:100% 0` : `left:${x.x}px`}` }, h('header', h('b', x.nombre || NOMBRES[x.tipo]), boton('cerrar', 'Cerrar', cerrar)), sonido, x.texto && x.texto !== x.nombre && h('p', x.texto), x.nombre && h('button', { type: 'button', onclick: guardar(x) }, 'Guardar una copia…'));
    abierta.sonido = sonido;
    v.capas[x.pagina].append(abierta);
  };
  Promise.all([pedir('anotaciones'), pedir('indice_leer')]).then(([l, indice]) => {
    for (const x of l) {
      if (x.tipo === 'marcatexto' && !x.texto || x.tipo === 'texto') continue;
      const c = x.tipo === 'marcatexto' ? { x: x.x + x.w - 4, y: x.y - 8, w: 12, h: 12 } : x;
      v.capas[x.pagina]?.append(h('button.ajena' + (x.tipo === 'marcatexto' ? '.globo' : ''), { type: 'button', title: x.enlace ? destinoEnlace(x.enlace) : x.texto || x.nombre, style: `left:${c.x}px;top:${c.y}px;width:${c.w}px;height:${c.h}px`, onclick: () => x.enlace ? enlace(x.enlace) : mostrar(x) }));
    }
    alSaber(l.filter(x => x.tipo !== 'enlace' && (x.texto || x.nombre)), indice);
  });
  return { cerrar };
}

export function lector(S) {
  const a = S.archivos[0], cache = {};
  const palabras = n => cache[n] ||= orden('palabras', { ruta: a.ruta, n, clave: a.clave });
  const medida = document.createElement('canvas').getContext('2d');
  medida.font = '10px Arial';
  const q = h('input', { type: 'search', placeholder: 'Buscar en el documento', 'aria-label': 'Buscar en el documento', onkeydown: e => { if (e.key === 'Enter') { e.preventDefault(); e.shiftKey ? mover(-1) : buscar(); } } }), cuenta = h('span.suave');
  const v = new Visor(a, { extra: h('div.grupo', q, cuenta, boton('izq', 'Resultado anterior', () => mover(-1)), boton('der', 'Resultado siguiente', () => mover(1)), h('button', { onclick: () => S.ir('editar') }, 'Añadir apuntes')), alCambiar: n => { resaltar(n); texto(n); texto(n + 1); } });
  // Texto invisible encima de la imagen: permite seleccionar y copiar.
  const puestas = new Set();
  const texto = async n => {
    if (puestas.has(n) || !v.capas[n]) return;
    puestas.add(n);
    const f = document.createDocumentFragment();
    for (const w of await palabras(n).catch(() => [])) {
      const an = medida.measureText(w.t).width || 1, tam = w.h * 0.85;
      f.append(h('span.palabra', { style: `left:${w.x}px;top:${w.y}px;font-size:${tam}px;transform:scaleX(${w.w / (an * tam / 10)})` }, w.t + ' '));
    }
    v.capas[n].append(f);
  };
  texto(1); texto(2);
  const hojas = h('div.indice', a.paginas.map((_, i) => h('button.pagina', { type: 'button', onclick: () => v.ir(i + 1) }, miniatura(a, i + 1, 100), h('span.num', String(i + 1)))));
  const resaltar = n => [...hojas.children].forEach((b, i) => { b.setAttribute('aria-current', String(i + 1 === n)); if (i + 1 === n) b.scrollIntoView({ block: 'nearest' }); });
  resaltar(1);
  const lateral = h('div.lateral', hojas);
  const extras = lectura(a, v, (notas, indice) => {
    const salto = (p, y, t, d, nivel = 1) => h('button.salto', { type: 'button', style: `padding-left:${nivel * 10}px`, onclick: () => v.ir(p, y) }, h('span', t), h('small', d));
    const tablas = { hojas, indice: h('div.indice.ancho', indice.map(x => salto(x.pagina, 0, x.titulo, x.pagina, x.nivel))), notas: h('div.indice.ancho.notas', notas.map(x => salto(x.pagina, x.y, x.texto || x.nombre, `${NOMBRES[x.tipo]} · pág. ${x.pagina}`))) };
    const op = [['hojas', 'Páginas'], ...(indice.length ? [['indice', 'Índice']] : []), ...(notas.length ? [['notas', 'Notas']] : [])];
    if (op.length > 1) vaciar(lateral, botones(op, 'hojas', k => { lateral.lastChild.replaceWith(tablas[k]); if (k === 'hojas') resaltar(v.actual); }, 'Panel lateral'), hojas);
  });
  let res = [], cual = -1, ultima = '', marcas = [];
  const plano = t => t.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
  const buscar = async () => {
    const b = plano(q.value.trim()).replace(/\s+/g, ' ');
    if (b && b === ultima) return mover(1);
    ultima = b; marcas.forEach(m => m.remove()); marcas = []; res = []; cual = -1;
    if (!b) return cuenta.textContent = '';
    cuenta.textContent = 'Buscando…';
    for (let n = 1; n <= a.paginas.length; n++) {
      const ws = await palabras(n);
      if (ultima !== b) return;
      let t = ''; const pos = [];
      for (const w of ws) { pos.push([t.length, w]); t += plano(w.t) + ' '; }
      for (let i = t.indexOf(b); i >= 0; i = t.indexOf(b, i + 1)) {
        const z = pos.filter(([p, w]) => p < i + b.length && p + plano(w.t).length > i).map(([, w]) => ({ pagina: n, x: w.x, y: w.y, w: w.w, h: w.h }));
        if (z.length) res.push(z);
      }
    }
    const nodos = res.map(z => marcar(v, z, 'ambar'));
    marcas = nodos.flat(); res.forEach((z, i) => z.nodos = nodos[i]);
    if (!res.length) return cuenta.textContent = 'Sin resultados';
    cual = res.findIndex(z => z[0].pagina >= v.actual) - 1; if (cual < -1) cual = -1;
    mover(1);
  };
  const mover = d => {
    if (!res.length) return;
    res[cual]?.nodos.forEach(m => m.classList.remove('viva'));
    cual = (cual + d + res.length) % res.length;
    res[cual].nodos.forEach(m => m.classList.add('viva'));
    cuenta.textContent = `${cual + 1} de ${res.length}`;
    v.ir(res[cual][0].pagina, res[cual][0].y);
  };
  const tecla = e => { if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); q.focus(); q.select(); } };
  addEventListener('keydown', tecla);
  return { espacio: h('div.doble.lector', lateral, v.nodo), cerrar: () => { extras.cerrar(); removeEventListener('keydown', tecla); v.cerrar(); } };
}
