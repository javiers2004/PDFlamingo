// Navegación, sesión de cada herramienta, resultados, flujos y ajustes.
import { h, vaciar, poner, icono, I, boton, aviso, mensaje, segura, confirmar, preguntar, orden, alSoltarArchivos, elegir, elegirCarpeta, preparar, ext, nombre, esPdf, correr, alCerrarVentana, ajustes, cargarAjustes, guardarAjustes, ordenable, mudar, dialogo, entorno, cargarEntorno, puede, movil, android, abrirFuera, compartir, pendientes, alPedirArchivos, alVolver, version, NOMBRE, SITIO } from './nucleo.js';
import { CATEGORIAS, HERRAMIENTAS, porId, motorDe, acepta, inicial, ajustarCatalogo } from './catalogo.js';
import { formulario, recoger } from './opciones.js';
import * as V from './vistas.js';
import * as A from './avanzadas.js';
import { editar, cuaderno } from './apuntes.js';

const VISTAS = { archivos: V.archivos, paginas: V.paginasVista, organizar: V.organizar, recortar: V.recortar, comparar: V.comparar, escanear: V.escanear, web: V.web, lector: V.lector, editar, cuaderno, firmar: A.firmar, firma_digital: A.firmaDigital, censurar: A.censurar, form_rellenar: A.rellenar, form_crear: A.crearFormulario };
const LECTOR = { id: 'lector', cat: '', n: 'Lector', d: 'Lee, busca, copia texto y oye los audios', ent: ['pdf'], uno: true, vista: 'lector', op: [], ic: 'M3 5c3-1 6-1 9 1 3-2 6-2 9-1v14c-3-1-6-1-9 1-3-2-6-2-9-1zM12 6v14' };
const todas = { ...porId, lector: LECTOR };
const main = document.querySelector('main'), nav = document.querySelector('nav');
let S = null, ocupada = false;

const figura = (t, tam = 24) => t.letra ? h('b.letra', { 'aria-hidden': 'true' }, t.letra) : icono(t.ic, tam);
const ICONOS_CAT = { organizar: 'M4 4h6v7H4zM14 4h6v7h-6zM4 14h6v6H4zM14 14h6v6h-6z', optimizar: 'M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5', a_pdf: 'M12 4v11M7.5 10.5L12 15l4.5-4.5M5 20h14', desde_pdf: 'M12 15V4M7.5 8.5L12 4l4.5 4.5M5 20h14', editar: 'M4 20l1-4L16 5l3 3L8 19zM14 7l3 3', seguridad: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z', estudio: 'M2 9l10-5 10 5-10 5zM6 11.5V17c3.5 2.5 8.5 2.5 12 0v-5.5M22 9v6' };

// ---------- Navegación ----------
async function salir() {
  if (ocupada) { aviso('Espera a que termine el trabajo en curso'); return false; }
  if (S?.ocupado && !await confirmar('¿Salir sin guardar?', 'Los cambios que has hecho en este documento se perderán.', 'Salir sin guardar')) return false;
  S?.alSalir?.(); S?.v?.cerrar?.(); S = null;
  return true;
}
function marcarNav(k) { nav.querySelectorAll('button').forEach(b => b.setAttribute('aria-current', String(b.dataset.k === k))); }
const enlace = (k, t, ic, f) => h('button', { type: 'button', 'data-k': k, onclick: f }, icono(ic, 18), t);

function pintarNav() {
  vaciar(nav, h('div.logo', h('img', { src: 'icono.png', alt: '', width: 26, height: 26 }), NOMBRE),
    enlace('inicio', 'Todas', I.casa, () => inicio()), CATEGORIAS.filter(([k]) => HERRAMIENTAS.some(t => t.cat === k)).map(([k, t]) => h('span.de-cat', enlace(k, t, ICONOS_CAT[k], () => inicio(k)))), h('hr'),
    enlace('flujos', 'Flujos', 'M4 5h6v5H4zM14 14h6v5h-6zM10 7.5h4a3 3 0 013 3V14', flujos), enlace('lector', 'Lector', LECTOR.ic, () => abrir('lector')), h('span.hueco-nav'), enlace('ajustes', 'Ajustes', I.ajustes, verAjustes));
}

async function inicio(cat, rutas) {
  if (!await salir()) return;
  marcarNav(cat || 'inicio');
  const q = h('input', { type: 'search', placeholder: 'Buscar herramienta', 'aria-label': 'Buscar herramienta', oninput: () => pintar() });
  const cuerpo = h('div');
  const plano = t => t.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
  const pintar = () => {
    const b = plano(q.value.trim());
    const exts = rutas && [...new Set(rutas.map(ext))];
    const vale = t => (!b || plano(t.n + ' ' + t.d).includes(b)) && (b || !cat || t.cat === cat) && (!rutas || exts.every(e => acepta(t, e)) && rutas.length >= (t.min || 1) && (!t.max || rutas.length <= t.max) && (!t.uno || rutas.length === 1));
    const bloques = CATEGORIAS.map(([k, n]) => [k, n, HERRAMIENTAS.filter(t => t.cat === k && vale(t))]).filter(x => x[2].length);
    vaciar(cuerpo, bloques.map(([k, n, l]) => h('section.cat-' + k, h('h2', n), h('div.catalogo', l.map(t => h('button.herramienta', { type: 'button', onclick: () => abrir(t.id, rutas || []) }, h('span.ic', figura(t)), h('span', h('strong', t.n), h('span', t.d))))))),
      !bloques.length && h('p.suave', rutas ? 'No hay herramientas para esa combinación de archivos.' : 'Ninguna herramienta coincide con la búsqueda.'));
  };
  pintar();
  vaciar(main, h('div.portada', h('header', h('div', h('h1', rutas ? '¿Qué quieres hacer?' : CATEGORIAS.find(c => c[0] === cat)?.[1] || 'Herramientas PDF'), h('p.suave', rutas ? rutas.map(nombre).slice(0, 3).join(', ') + (rutas.length > 3 ? ` y ${rutas.length - 3} más` : '') : movil ? 'Todo se hace en este dispositivo.' : 'Todo se hace en este equipo. Arrastra aquí tus archivos o elige una herramienta.')), q),
    rutas && rutas.length === 1 && esPdf(rutas[0]) && h('button', { onclick: () => abrir('lector', rutas) }, 'Abrir en el lector'), cuerpo));
  if (!movil) q.focus();
}

// ---------- Sesión de una herramienta ----------
async function abrir(id, rutas = []) {
  if (!await salir()) return;
  const t = todas[id];
  marcarNav(id === 'lector' ? 'lector' : t.cat);
  const yo = S = { t, motor: motorDe(t), op: inicial(t), archivos: [], montar, boton: v => { if (S === yo && yo.accion) yo.accion.hidden = !v; }, ir: async k => { const r = yo.archivos.map(a => a.ruta); yo.ocupado = false; await abrir(k, r); },
    anadir: segura(async () => agregar(await elegir(t.ent, !t.uno))), agregar, quitar: a => { yo.archivos = yo.archivos.filter(x => x !== a); montar(); } };
  if (id === 'pdf_word' && !puede.word_inverso) yo.op.motor = 'propio';
  await agregar(rutas, true);
}
async function agregar(rutas, primera = false) {
  const yo = S, t = yo.t;
  const buenas = rutas.filter(r => acepta(t, ext(r)));
  if (buenas.length < rutas.length) aviso(`${t.n} solo admite: ${t.ent.map(e => e.toUpperCase()).join(', ')}`, true);
  const nuevas = buenas.filter(r => !yo.archivos.some(a => a.ruta === r));
  if (!buenas.length && !primera) return;
  if (t.uno && nuevas.length && yo.ocupado && !await confirmar('¿Cambiar de documento?', 'Los cambios que has hecho se perderán.', 'Cambiar')) return;
  const listos = [];
  for (const r of t.uno ? nuevas.slice(0, 1) : nuevas) listos.push(await preparar(r));
  if (t.vista === 'editar' && listos[0]?.paginas) {
    const espera = setTimeout(() => S === yo && vaciar(main, h('div.portada', h('p.suave', 'Abriendo el documento…'))), 400);
    try { listos[0].taller = await orden('taller_abrir', { ruta: listos[0].ruta, clave: listos[0].clave }); } catch (e) { listos[0].paginas = null; listos[0].problema = mensaje(e); }
    clearTimeout(espera);
  }
  if (S !== yo) return;
  if (t.uno && listos.length) { yo.archivos = []; yo.ocupado = false; yo.op = inicial(t); }
  yo.archivos.push(...listos);
  if (t.max && yo.archivos.length > t.max) yo.archivos = yo.archivos.slice(-t.max);
  montar();
}
function montar() {
  const yo = S, { t } = yo;
  yo.v?.cerrar?.(); yo.v = null; yo.accion = null;
  const cab = h('header.titulo', boton('atras', 'Volver', () => inicio()), h('span.ic', figura(t)), h('div', h('h1', t.n), h('p.suave', yo.t.uno && yo.archivos[0] ? yo.archivos[0].nombre : t.d)), t.uno && yo.archivos[0] && h('button', { onclick: () => yo.anadir() }, 'Cambiar documento'));
  const banco = h('div.banco'), marco = vaciar(main, h('div.sesion.cat-' + t.cat, cab, banco)).firstChild;
  const libre = ['web', 'escanear', 'cuaderno'].includes(t.vista), min = t.min ?? 1;
  const sinVer = t.vista && !libre && yo.archivos.some(a => !a.paginas);
  if (!libre && (yo.archivos.length < (t.vista ? min : 1) || sinVer)) {
    const a = yo.archivos[0];
    if (sinVer) yo.archivos = yo.archivos.filter(x => x.paginas);
    banco.append(h('div.soltar', icono(I.bajar, 40), h('h2', sinVer ? a.problema : t.max && yo.archivos.length ? `Falta otro PDF para comparar con ${a.nombre}` : movil ? (t.uno ? 'Elige un archivo' : 'Elige los archivos') : t.uno ? 'Arrastra aquí tu archivo' : 'Arrastra aquí tus archivos'),
      h('button.primario', { onclick: () => yo.anadir() }, t.uno ? 'Elegir archivo' : 'Elegir archivos'), h('p.suave', t.ent.map(e => e.toUpperCase()).join(', ')), sinVer && /dañado/.test(a.problema) && h('button', { onclick: () => abrir('reparar', [a.ruta]) }, 'Intentar repararlo')));
    return;
  }
  let v;
  try { v = yo.v = VISTAS[t.vista || 'archivos'](yo); } catch (e) { banco.append(h('p.nota', mensaje(e))); throw e; }
  banco.append(v.espacio);
  if (!v.opciones) return;  // el lector no produce archivos
  const avance = h('div.avance', { hidden: true }, h('progress', { max: 1, value: 0, 'aria-label': 'Avance' }), h('small'));
  const accion = yo.accion = h('button.primario.grande', { type: 'button', onclick: () => { document.activeElement?.blur(); ejecutar(false); } }, t.ac);
  if (t.min > 1 && yo.archivos.length < t.min) { accion.disabled = true; accion.title = `Añade al menos ${t.min} archivos`; }
  const plegar = h('button.plano.plegar', { type: 'button', 'aria-expanded': 'true', onclick: () => plegar.setAttribute('aria-expanded', String(!plegar.parentNode.classList.toggle('plegado'))) }, 'Opciones', icono(I.bajar, 16));
  banco.append(h('aside', plegar, h('div.zona.opc', t.pasos ? h('ol.resumen-flujo', t.pasos.map(p => h('li', porId[p.id].n))) : v.panel), h('footer', yo.destino = destino(), avance, accion)));
  // rapido: guarda y deja seguir trabajando, sin enseñar la pantalla de resultado.
  yo.destino.hidden = !!v.enSuSitio?.();
  const ejecutar = yo.ejecutar = async rapido => {
    if (ocupada) return;
    let op;
    try { op = { ...v.opciones(), clave: V.claveDe(yo.archivos) }; } catch (e) { if (e instanceof Error) console.error(e); return aviso(mensaje(e), true); }
    let pasos;
    if (t.pasos) {
      pasos = structuredClone(t.pasos).map(p => ({ id: motorDe(porId[p.id]), opciones: p.opciones }));
      pasos[0].opciones.clave = op.clave;
      for (const p of pasos) if (p.id === 'proteger' && !(p.opciones.nueva_clave = await preguntar('Proteger PDF', 'Contraseña que tendrá el archivo', { tipo: 'password' }))) return;
    }
    ocupada = true; marco.classList.add('trabajando'); accion.disabled = true; avance.hidden = false;
    const [barra, txt] = avance.children;
    barra.removeAttribute('value'); txt.textContent = 'Preparando…';
    try {
      const r = await correr(pasos ? 'ejecutar_flujo' : 'ejecutar', { archivos: v.entradas?.() || yo.archivos.map(a => a.ruta), ...(pasos ? { pasos } : { id: yo.motor, opciones: op }) }, p => { barra.value = p.f; txt.textContent = p.t; });
      yo.ocupado = false;
      v.terminado?.(r);
      if (rapido) aviso([`Guardado en ${nombre(r.archivos[0])}`, ...r.avisos].join('. ')); else resultado(r, marco);
    } catch (e) { aviso(mensaje(e), true); }
    ocupada = false; marco.classList.remove('trabajando'); accion.disabled = false; avance.hidden = true;
  };
}
const destino = () => {
  if (movil) return h('p.destino.suave', 'Se guarda en ' + SITIO());
  const b = h('button.plano.destino', { type: 'button', title: ajustes.salida || '', onclick: segura(async () => {
    if (ajustes.salida && !await confirmar('Carpeta de destino', `Ahora se guarda en ${ajustes.salida}. ¿Quieres elegir otra? Para volver a guardar junto al original, ve a Ajustes.`, 'Elegir otra')) return;
    const r = await elegirCarpeta(); if (r) { ajustes.salida = r; await guardarAjustes(); poner(vaciar(b), texto()); }
  }) });
  const texto = () => [icono(I.carpeta, 16), h('span', 'Guardar en: ', h('b', ajustes.salida ? nombre(ajustes.salida) : 'la carpeta del original'))];
  return poner(b, texto());
};

function resultado(r, marco) {
  const l = r.archivos, exts = [...new Set(l.map(ext))];
  const otras = exts.length === 1 && l.length < 50 ? HERRAMIENTAS.filter(t => acepta(t, exts[0]) && t !== S?.t && (!t.uno || l.length === 1) && l.length >= (t.min || 1) && (!t.max || l.length <= t.max)).filter(t => ['comprimir', 'unir', 'proteger', 'firmar', 'marca', 'numerar', 'editar', 'organizar', 'extraer_notas', 'pdf_word', 'word_pdf', 'excel_pdf', 'ppt_pdf', 'imagen_pdf', 'ocr'].includes(t.id)).slice(0, 8) : [];
  const capa = h('div.resultado', { tabIndex: -1 }, h('div.caja', h('span.bien', icono(I.bien, 30)), h('h2', l.length === 1 ? 'Archivo listo' : `${l.length} archivos listos`),
    r.avisos.length > 0 && h('ul.avisos-res', r.avisos.map(a => h('li', a))),
    h('ul.salidas', l.slice(0, 200).map(f => h('li', h('span', { title: f }, nombre(f)), esPdf(f) && movil && h('button', { onclick: () => abrir('lector', [f]) }, 'Leer'), puede.sistema !== 'ios' && h('button', { onclick: segura(() => abrirFuera(f)) }, 'Abrir'), !movil && boton('carpeta', 'Mostrar en la carpeta', segura(() => orden('abrir', { ruta: f, carpeta: true })))))),
    movil && h('p.suave', 'Guardado en ' + SITIO()), android && h('button.primario', { onclick: segura(() => compartir(l)) }, 'Compartir'),
    h('div.fila.centro', h('button', { onclick: () => { capa.remove(); marco.classList.remove('con-resultado'); } }, 'Volver y cambiar algo'), h('button', { onclick: () => inicio() }, 'Todas las herramientas')),
    otras.length > 0 && [h('h3', 'Seguir con el resultado'), h('div.fila.envuelve.centro', otras.map(t => h('button', { onclick: () => abrir(t.id, l) }, t.n)))]));
  marco.classList.add('con-resultado');
  marco.append(capa);
  capa.focus();
}

// ---------- Flujos ----------
const porExt = t => t.sal || ['pdf'];
async function flujos() {
  if (!await salir()) return;
  marcarNav('flujos');
  const l = ajustes.flujos;
  vaciar(main, h('div.portada', h('header', h('div', h('h1', 'Flujos'), h('p.suave', 'Encadena herramientas y repite el proceso con un clic.')), h('button.primario', { onclick: () => editarFlujo({ nombre: '', pasos: [] }) }, 'Crear flujo')),
    l.length ? h('div.flujos', l.map((f, i) => h('article', h('div', h('h2', f.nombre), h('p.suave', f.pasos.map(p => porId[p.id].n).join(' → '))), h('button.primario', { onclick: () => lanzarFlujo(f) }, 'Usar'), h('button', { onclick: () => editarFlujo(structuredClone(f), i) }, 'Editar'), boton('papelera', 'Eliminar flujo', async () => { if (await confirmar('¿Eliminar el flujo?', f.nombre, 'Eliminar')) { l.splice(i, 1); await guardarAjustes(); flujos(); } })))) : h('p.vacio-flujos', 'Todavía no hay ninguno. Un ejemplo: OCR → Comprimir → Números de página.')));
}
function editarFlujo(f, i = -1) {
  const nom = h('input', { type: 'text', value: f.nombre, placeholder: 'Nombre del flujo', 'aria-label': 'Nombre del flujo', oninput: () => f.nombre = nom.value });
  const lista = h('div.pasos'), mas = h('div');
  const pintar = () => {
    vaciar(lista, f.pasos.map((p, k) => h('div.paso', { 'data-orden': k, tabIndex: 0 }, h('header', h('b', `${k + 1}. ${porId[p.id].n}`), boton('papelera', 'Quitar paso', () => { f.pasos.splice(k, 1); pintar(); })), porId[p.id].op.length ? formulario(porId[p.id].op.filter(o => o.t !== 'clave'), p.opciones) : h('p.suave', 'Sin opciones'))));
    // Solo se ofrecen pasos que admiten lo que produce el anterior.
    const ult = f.pasos.length && porId[f.pasos.at(-1).id], vale = HERRAMIENTAS.filter(t => t.flujo && (!ult || porExt(ult).some(e => acepta(t, e))));
    vaciar(mas, h('h3', f.pasos.length ? 'Añadir otro paso' : 'Elige el primer paso'), vale.length ? h('div.fila.envuelve', vale.map(t => h('button', { onclick: () => { f.pasos.push({ id: t.id, opciones: inicial(t) }); pintar(); lista.lastChild.scrollIntoView({ block: 'nearest' }); } }, t.n))) : h('p.suave', 'El último paso ya no produce un PDF, así que el flujo termina ahí.'));
  };
  pintar();
  ordenable(lista, (a, b) => { mudar(f.pasos, a, b); pintar(); });
  vaciar(main, h('div.portada', h('header', boton('atras', 'Volver', flujos), nom, h('button.primario', { onclick: segura(async () => {
    if (!f.nombre.trim()) throw 'Ponle un nombre al flujo';
    if (!f.pasos.length) throw 'Añade al menos un paso';
    f.pasos.forEach((p, k) => {
      const t = porId[p.id];
      if (k && !porExt(porId[f.pasos[k - 1].id]).some(e => acepta(t, e))) throw `«${t.n}» no puede ir después de «${porId[f.pasos[k - 1].id].n}»`;
      if (p.id !== 'proteger') try { recoger(t.op, p.opciones); } catch (e) { throw `Paso ${k + 1}: ${mensaje(e)}`; }
      // Las contraseñas no se guardan en disco: se piden al usar el flujo.
      else { p.opciones.nueva_clave = p.opciones.repetida = p.opciones.clave_propietario = ''; }
    });
    i < 0 ? ajustes.flujos.push(f) : ajustes.flujos[i] = f;
    await guardarAjustes(); flujos();
  }) }, 'Guardar')), f.pasos.some(p => p.id === 'proteger') && h('p.nota', 'La contraseña no se guarda: se pide cada vez.'), lista, mas));
}
async function lanzarFlujo(f) {
  const t0 = porId[f.pasos[0].id];
  const t = { id: 'flujo', cat: t0.cat, n: f.nombre, d: f.pasos.map(p => porId[p.id].n).join(' → '), ic: 'M4 5h6v5H4zM14 14h6v5h-6zM10 7.5h4a3 3 0 013 3V14', ent: t0.ent, orden: t0.orden, min: t0.min, pasos: f.pasos, op: [], ac: 'Ejecutar flujo' };
  if (!await salir()) return;
  todas.flujo = t;
  await abrir('flujo');
}

// ---------- Ajustes ----------
async function verAjustes() {
  if (!await salir()) return;
  marcarNav('ajustes');
  const e = h('div.columna', h('p.suave', 'Comprobando…')), ver = h('span');
  vaciar(main, h('div.portada.estrecha', h('header', h('h1', 'Ajustes')),
    movil ? h('section', h('h2', 'Dónde se guardan los archivos'), h('p', SITIO()), h('p.suave', 'El original no se toca.')) : h('section', h('h2', 'Dónde se guardan los archivos'), h('p', ajustes.salida || 'En la misma carpeta que el original'), h('div.fila', h('button', { onclick: segura(async () => { const r = await elegirCarpeta(); if (r) { ajustes.salida = r; await guardarAjustes(); verAjustes(); } }) }, 'Elegir carpeta…'), ajustes.salida && h('button', { onclick: segura(async () => { ajustes.salida = null; await guardarAjustes(); verAjustes(); }) }, 'Guardar junto al original')), h('p.suave', 'El original no se toca. La única excepción es el editor, y solo con la opción «Guardar en el mismo archivo».')),
    h('section', h('h2', 'Firma guardada'), ajustes.firma ? [ajustes.firma.firma && h('img.firma-guardada', { src: ajustes.firma.firma.src, alt: 'Firma guardada' }), h('button', { onclick: segura(async () => { delete ajustes.firma; await guardarAjustes(); verAjustes(); }) }, 'Borrar mi firma')] : h('p', 'No hay ninguna guardada. Puedes recordarla desde Firmar PDF.')),
    h('section', { hidden: movil && !puede.ocr }, h('h2', 'Programas que usa'), e),
    h('section', h('h2', 'Información'), h('p', NOMBRE + ' ', ver), h('div.fila.envuelve', h('button', { onclick: segura(() => legal('Política de privacidad', 'legal/privacidad.txt')) }, 'Política de privacidad'), h('button', { onclick: segura(() => legal('Licencias', 'legal/licencias.txt')) }, 'Licencias de terceros')))));
  version().then(v => ver.textContent = v).catch(() => {});
  try {
    const x = await entorno(true), win = puede.sistema === 'windows';
    const fila = (ok, t, d) => h('div.estado', h('span.' + (ok ? 'si' : 'no'), ok ? 'Disponible' : 'No disponible'), h('div', h('b', t), h('small', d)));
    vaciar(e, !movil && (win ? fila(x.puede.word, 'Microsoft Office', 'Convierte Word, Excel y PowerPoint a PDF' + (x.puede.word_inverso ? ', y PDF a Word con más fidelidad.' : '. Si no está, se usa LibreOffice.')) : fila(x.puede.word_pdf, 'LibreOffice', 'Convierte Word, Excel y PowerPoint a PDF.')), !movil && fila(x.puede.html_pdf, win ? 'Microsoft Edge o Google Chrome' : 'Google Chrome, Chromium o Edge', 'Convierte páginas web a PDF.'), fila(x.idiomas.length, win ? 'OCR de Windows' : puede.sistema === 'linux' ? 'Tesseract (OCR)' : 'OCR del sistema', x.idiomas.map(i => i.texto).join(', ') || (win ? 'Añade un idioma en la configuración de Windows.' : 'No está instalado.')));
  } catch (err) { vaciar(e, h('p.nota', mensaje(err))); }
}

/** Textos legales que viajan dentro de la aplicación: se leen sin conexión. */
async function legal(titulo, ruta) {
  const t = await (await fetch(ruta)).text();
  await dialogo(titulo, () => h('pre.legal', { tabIndex: 0 }, t), 'ancho');
}

// ---------- Arranque ----------
const velo = h('div.velo', { hidden: true }, h('p', 'Suelta los archivos'));
document.body.append(velo);
alSoltarArchivos(p => {
  if (p.type === 'enter') velo.hidden = !!document.querySelector('dialog[open]') || ocupada;
  else if (p.type === 'leave') velo.hidden = true;
  else if (p.type === 'drop') {
    const puede = !velo.hidden; velo.hidden = true;
    if (!puede || !p.paths.length) return;
    if (S) { const resto = S.v?.soltar ? p.paths.filter(r => !S.v.soltar(r)) : p.paths; return resto.length && segura(agregar)(resto); }
    inicio(null, p.paths);
  }
});
addEventListener('contextmenu', e => { if (!e.target.closest('input,textarea,.lector')) e.preventDefault(); });
addEventListener('keydown', e => { if (e.key === 'F5' || e.ctrlKey && ['r', 'p'].includes(e.key.toLowerCase())) e.preventDefault(); });
addEventListener('error', e => aviso(mensaje(e.error || e.message), true));
addEventListener('unhandledrejection', e => aviso(mensaje(e.reason), true));
await cargarEntorno().catch(e => aviso(mensaje(e), true));
ajustarCatalogo(puede);
await cargarAjustes().catch(e => aviso(mensaje(e), true));
pintarNav();
alCerrarVentana(async e => {
  if (!S?.ocupado && !ocupada) return;
  if (document.querySelector('dialog[open]')) return e.preventDefault();
  if (!await confirmar(`¿Cerrar ${NOMBRE}?`, ocupada ? 'Hay un trabajo en curso y se quedará a medias.' : 'Hay cambios sin guardar en el documento y se perderán.', 'Cerrar sin guardar')) e.preventDefault();
});
/** Con el teclado en pantalla, se esconde lo que no hace falta para escribir. */
if (movil) {
  let alto = innerHeight, ancho = innerWidth;
  addEventListener('resize', () => {
    if (innerWidth !== ancho) { ancho = innerWidth; alto = 0; }
    alto = Math.max(alto, innerHeight);
    const escribe = document.activeElement?.matches('input, textarea, [contenteditable]') && innerHeight < alto * .78;
    document.body.classList.toggle('tecleando', !!escribe);
    if (escribe) document.activeElement.scrollIntoView({ block: 'center' });
  });
}
/** Botón Atrás de Android: cierra lo que esté abierto antes de salir. */
if (android) alVolver(() => {
  const d = [...document.querySelectorAll('dialog[open]')].at(-1);
  if (d) return d.close();
  if (main.querySelector('.portada') && nav.querySelector('[data-k=inicio][aria-current=true]')) return window.Puente?.salir();
  inicio();
});
const recibir = l => l.length === 1 && esPdf(l[0]) ? abrir('lector', l) : inicio(null, l.length ? l : null);
alPedirArchivos(async () => { const l = await pendientes(); if (l.length) recibir(l); });
recibir(await pendientes());
