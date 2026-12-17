// Vistas con editor visual: firmar, firma digital, censurar y formularios.
import { CLIC, h, vaciar, boton, orden, aviso, mensaje, segura, elegir, nombre, preguntar, IMAGENES, ajustes, guardarAjustes, puede } from './nucleo.js';
import { botones, campo, casilla, color, lista, numero, texto, historial, leerPaginas } from './opciones.js';
import { Editor } from './editor.js';
import { Visor } from './visor.js';
import { pedirTrazo } from './trazos.js';

export const limpiar = els => els.map(({ id, seguir, ...e }) => e);
export const acciones = (ed, el) => h('div.fila', h('button', { onclick: () => ed.duplicar(el) }, 'Duplicar'), h('button', { onclick: () => ed.quitar(el) }, 'Eliminar'));
export const repetir = (ed, el) => ed.a.paginas.length > 1 && h('details', h('summary', 'Repetir en otras páginas'), h('div.fila.envuelve',
  h('button', { onclick: () => { ed.repetir(el, ed.a.paginas.map((_, i) => i + 1)); aviso('Copiado en todas las páginas'); } }, 'Todas'),
  h('button', { onclick: () => { ed.repetir(el, [ed.a.paginas.length]); aviso('Copiado en la última página'); } }, 'Última'),
  h('button', { onclick: async () => { const t = await preguntar('Repetir en páginas', 'Por ejemplo: 2, 4-6'); if (t) { ed.repetir(el, leerPaginas(t, ed.a.paginas.length)); } } }, 'Elegir…')));

// ---------- Firmar (una o varias personas) ----------
const COLORES = ['#c8342c', '#2b6cb0', '#3a7d44', '#7b4bb3', '#b7791f', '#1f6f78'];
const CAMPOS = [['firma', 'Firma', 150, 50], ['iniciales', 'Iniciales', 60, 36], ['nombre', 'Nombre', 150, 18], ['fecha', 'Fecha', 90, 18], ['texto', 'Texto', 150, 18], ['entrada', 'Dato a rellenar', 150, 18], ['sello', 'Sello', 110, 110]];
const FECHAS = { 'dd/mm/aaaa': d => d.toLocaleDateString('es', { day: '2-digit', month: '2-digit', year: 'numeric' }), 'dd-mm-aaaa': d => FECHAS['dd/mm/aaaa'](d).replaceAll('/', '-'), 'aaaa-mm-dd': d => FECHAS['dd/mm/aaaa'](d).split('/').reverse().join('-'), 'mm/dd/aaaa': d => { const [a, b, c] = FECHAS['dd/mm/aaaa'](d).split('/'); return `${b}/${a}/${c}`; }, 'd de mes de aaaa': d => d.toLocaleDateString('es', { day: 'numeric', month: 'long', year: 'numeric' }) };
const enImagen = c => ['firma', 'iniciales', 'sello'].includes(c);

export function firmar(S) {
  const g = ajustes.firma || {};
  const F = { modo: 'yo', fecha: 'dd/mm/aaaa', registro: false, turno: null, gente: [{ nombre: g.nombre || '', rol: 'Firmante', firma: g.firma, iniciales: g.iniciales, sello: g.sello }] };
  const prop = h('div.columna');
  const quien = el => F.gente[el.firmante] || F.gente[0];
  const valor = el => enImagen(el.campo) ? quien(el)[el.campo] : el.campo === 'nombre' ? quien(el).nombre : el.campo === 'fecha' ? FECHAS[F.fecha](new Date()) : el.texto;
  const hecho = el => (F.modo === 'yo' || el.hecho || el.campo === 'texto') && !!valor(el);
  const titulo = c => CAMPOS.find(x => x[0] === c)[1];
  const tam = el => Math.min(el.h / 1.2, 40);
  const dibujar = el => {
    const v = valor(el);
    if (hecho(el)) return enImagen(el.campo) ? h('img', { src: v.src, alt: titulo(el.campo), draggable: false, style: 'object-fit:contain' }) : h('div.txt', { style: `font:${tam(el)}px/1.2 Arial;color:#111;white-space:pre` }, v);
    const c = COLORES[el.firmante % 6];
    return h('div.puesto', { style: `--c:${c};font-size:${Math.min(10, el.h * 0.55)}px` }, titulo(el.campo) + (F.modo === 'varios' ? ' · ' + (quien(el).nombre || `Persona ${el.firmante + 1}`) : ''));
  };
  let activo = 0;
  const ed = new Editor(S.archivos[0], {
    dibujar, girar: false, barra: historial(() => ed), bloqueado: () => F.turno !== null,
    nuevo: c => { const [, , w, al] = CAMPOS.find(x => x[0] === c); return { tipo: 'campo', campo: c, firmante: activo, clic: true, w, h: al, proporcion: enImagen(c) }; },
    alSeleccionar: el => F.turno !== null ? el && cumplir(el) : ver(), alCambiar: () => S.ocupado = ed.els.length > 0,
    alColocar: el => !hecho(el) && F.modo === 'yo' && completar(el),
  });
  /** Pide lo que falte para un campo: firma, nombre, texto... */
  const completar = async el => {
    const p = quien(el);
    if (enImagen(el.campo) && !p[el.campo]) { const r = await pedirTrazo(el.campo, p.nombre); if (!r) return false; p[el.campo] = r; }
    if (el.campo === 'nombre' && !p.nombre) { const r = await preguntar('Nombre y apellidos', ''); if (!r) return false; p.nombre = r.trim(); }
    if (['texto', 'entrada'].includes(el.campo) && !el.texto) { const r = await preguntar(titulo(el.campo), 'Escribe el contenido'); if (!r) { if (F.modo === 'yo') ed.quitar(el); return false; } el.texto = r; }
    ajustarAncho(el);
    ed.pintar(); ver();
    return true;
  };
  const ajustarAncho = el => { if (enImagen(el.campo)) return; const x = document.createElement('canvas').getContext('2d'); x.font = `${tam(el)}px Arial`; el.w = Math.max(el.w, x.measureText(valor(el) || '').width + 4); };
  const cumplir = async el => {
    ed.sel = null;
    if (el.firmante !== F.turno || hecho(el)) return;
    if (await completar(el)) { el.hecho = true; ed.pintar(); turno(); }
  };
  const miTrazo = (p, c) => h('button.trazo', { title: p[c] ? 'Cambiar' : 'Crear', onclick: async () => { const r = await pedirTrazo(c, p.nombre); if (r) { p[c] = r; ed.pintar(); ver(); } } }, p[c] ? h('img', { src: p[c].src, alt: titulo(c) }) : '+ ' + titulo(c));
  const paleta = () => h('div.paleta', CAMPOS.filter(c => F.modo === 'varios' || c[0] !== 'entrada').map(([c, t]) => h('button', { onclick: segura(async () => {
    if (F.modo === 'yo' && enImagen(c) && !F.gente[0][c]) { const r = await pedirTrazo(c, F.gente[0].nombre); if (!r) return; F.gente[0][c] = r; ver(); }
    ed.herramienta(c);
    aviso(`${CLIC()} en la página para colocar: ${t.toLowerCase()}`);
  }) }, t)));
  const ver = () => {
    if (F.turno !== null) return turno();
    const el = ed.sel, yo = F.modo === 'yo';
    vaciar(prop, botones([['yo', 'Solo yo'], ['varios', 'Varias personas']], F.modo, v => { F.modo = v; if (v === 'yo') { F.gente.length = 1; activo = 0; ed.els.forEach(e => e.firmante = 0); } else if (F.gente.length < 2) F.gente.push({ nombre: '', rol: 'Firmante' }); ed.pintar(); ver(); }, 'Quién firma'),
      yo ? [campo('Nombre y apellidos', texto(F.gente[0].nombre, v => { F.gente[0].nombre = v; ed.pintar(); })), h('div.dos', miTrazo(F.gente[0], 'firma'), miTrazo(F.gente[0], 'iniciales'))]
        : [h('h3', 'Personas, en orden de firma'), F.gente.map((p, i) => h('div.persona', { style: `--c:${COLORES[i % 6]}`, 'aria-current': String(i === activo), onclick: () => { if (activo !== i) { activo = i; ver(); } } },
          h('div.fila', texto(p.nombre, v => { p.nombre = v; ed.pintar(); }, { placeholder: `Persona ${i + 1}`, 'aria-label': `Nombre de la persona ${i + 1}`, onfocus: () => { activo = i; prop.querySelectorAll('.persona').forEach((n, k) => n.setAttribute('aria-current', String(k === i))); } }), i > 0 && boton('subir', 'Firma antes', e => { e.stopPropagation(); cambiar(i, i - 1); }), F.gente.length > 1 && boton('papelera', 'Quitar persona', e => { e.stopPropagation(); quitarPersona(i); })),
          lista([['Firmante', 'Firmante'], ['Testigo', 'Testigo'], ['Revisor', 'Revisor: da su visto bueno']], p.rol, v => p.rol = v, { 'aria-label': 'Papel' }))), h('button', { onclick: () => { F.gente.push({ nombre: '', rol: 'Firmante' }); activo = F.gente.length - 1; ver(); } }, 'Añadir persona')],
      h('h3', yo ? 'Añadir al documento' : `Campos de ${F.gente[activo].nombre || 'la persona ' + (activo + 1)}`), paleta(),
      campo('Formato de fecha', lista(Object.keys(FECHAS).map(k => [k, FECHAS[k](new Date())]), F.fecha, v => { F.fecha = v; ed.pintar(); })),
      el && [h('h3', titulo(el.campo)), ['texto', 'entrada'].includes(el.campo) && (yo || el.campo === 'texto') && campo('Contenido', texto(el.texto, v => { el.texto = v; ajustarAncho(el); ed.pintarEl(el); })), acciones(ed, el), repetir(ed, el)],
      casilla('Guardar un registro de la firma', F.registro || !yo, v => F.registro = v, 'PDF aparte con fecha, personas y huellas del archivo.'),
      yo && casilla('Recordar mi firma en este equipo', !!ajustes.firma, v => { ajustes.firma = v ? (({ nombre, firma, iniciales, sello }) => ({ nombre, firma, iniciales, sello }))(F.gente[0]) : undefined; guardarAjustes(); }),
      !yo && h('button.primario', { onclick: segura(empezar) }, 'Empezar a firmar'));
    S.boton(yo);
  };
  const cambiar = (a, b) => { [F.gente[a], F.gente[b]] = [F.gente[b], F.gente[a]]; ed.els.forEach(e => e.firmante = e.firmante === a ? b : e.firmante === b ? a : e.firmante); activo = b; ed.pintar(); ver(); };
  const quitarPersona = i => { F.gente.splice(i, 1); ed.els = ed.els.filter(e => e.firmante !== i).map(e => { if (e.firmante > i) e.firmante--; return e; }); activo = 0; ed.pintar(); ed.guardar(); ver(); };
  const empezar = () => {
    const sin = F.gente.findIndex((p, i) => p.rol !== 'Revisor' && !ed.els.some(e => e.firmante === i && e.campo !== 'texto'));
    if (F.gente.some(p => !p.nombre.trim())) throw 'Escribe el nombre de todas las personas';
    if (sin >= 0) throw `Coloca al menos un campo para ${F.gente[sin].nombre}`;
    F.turno = 0; ed.herramienta(null); ed.elegir(null); ed.pintar(); turno();
  };
  const turno = () => {
    const p = F.gente[F.turno], mios = ed.els.filter(e => e.firmante === F.turno && e.campo !== 'texto'), quedan = mios.filter(e => !hecho(e)), fin = F.turno === F.gente.length - 1;
    const listo = !quedan.length && (p.rol !== 'Revisor' || p.visto);
    ed.nodo.classList.add('turno');
    ed.els.forEach(e => ed.nodoDe(e)?.classList.toggle('ajeno', e.firmante !== F.turno));
    vaciar(prop, h('p.suave', `Turno ${F.turno + 1} de ${F.gente.length}`), h('h3', { style: `color:${COLORES[F.turno % 6]}` }, p.nombre, h('small', ' · ' + p.rol)), h('p', quedan.length ? `${quedan.length === 1 ? 'Queda 1 campo' : `Quedan ${quedan.length} campos`}. Pulsa sobre cada uno, o complétalos todos:` : listo ? 'Todo completo.' : 'Revisa el documento antes de dar tu visto bueno.'),
      quedan.length > 0 && h('button.primario', { onclick: segura(async () => { for (const e of quedan) { ed.v.ir(e.pagina, e.y); if (!await completar(e)) break; e.hecho = true; } ed.pintar(); turno(); }) }, 'Completar y firmar'),
      p.rol === 'Revisor' && casilla('He revisado el documento y doy mi visto bueno', p.visto, v => { p.visto = v; turno(); }),
      !fin && h('button.primario', { disabled: !listo, onclick: () => { F.turno++; turno(); const q = ed.els.find(e => e.firmante === F.turno); if (q) ed.v.ir(q.pagina, q.y); } }, 'Pasar a la siguiente persona'),
      h('button', { onclick: () => { F.turno = null; ed.els.forEach(e => delete e.hecho); F.gente.forEach(x => delete x.visto); ed.nodo.classList.remove('turno'); ed.pintar(); ver(); } }, 'Volver a preparar'));
    S.boton(fin && listo);
  };
  setTimeout(ver);
  return { espacio: ed.nodo, panel: prop, cerrar: () => ed.cerrar(), editor: ed,
    opciones: () => {
      if (!ed.els.length) throw 'Coloca al menos una firma en el documento';
      const falta = ed.els.find(e => !hecho(e));
      if (falta) { ed.v.ir(falta.pagina, falta.y); throw `Falta completar: ${titulo(falta.campo)}`; }
      if (ajustes.firma && F.modo === 'yo') { const { nombre, firma, iniciales, sello } = F.gente[0]; ajustes.firma = { nombre, firma, iniciales, sello }; guardarAjustes(); }
      const elementos = ed.els.map(e => {
        const v = valor(e);
        if (!enImagen(e.campo)) return { tipo: 'texto', pagina: e.pagina, x: e.x, y: e.y, w: 0, h: 0, texto: v, tam: tam(e), color: '#111111' };
        const k = Math.min(e.w / v.w, e.h / v.h), w = v.w * k, al = v.h * k;
        return { tipo: 'imagen', imagen: v.src, pagina: e.pagina, x: e.x + (e.w - w) / 2, y: e.y + (e.h - al) / 2, w, h: al };
      });
      return { elementos, registro: F.registro || F.modo === 'varios', firmantes: F.gente.filter(p => p.nombre).map(p => ({ nombre: F.modo === 'varios' ? `${p.nombre} (${p.rol})` : p.nombre })) };
    } };
}

// ---------- Firma digital con certificado ----------
export function firmaDigital(S) {
  const D = S.op.origen ? S.op : Object.assign(S.op, { origen: puede.almacen ? 'windows' : 'archivo', huella: '', certificado: '', clave_certificado: '', visible: true, motivo: '', lugar: '', imagen: null, sello: false, tsa: 'http://timestamp.digicert.com' });
  const ed = new Editor(S.archivos[0], { girar: false, barra: h('span.suave', 'Arrastra para colocar la firma visible'), nuevo: () => ({ tipo: 'sello' }), alCambiar: () => {
    if (ed.els.length > 1) ed.quitar(ed.els[0]);
    ed.herramienta(D.visible && !ed.els.length ? 'sello' : null);
  }, dibujar: () => h('div.firma-visible', D.imagen && h('img', { src: D.imagen.src, alt: '' }), h('span', `Firmado digitalmente por\n${D.titular || 'el titular del certificado'}\n${new Date().toLocaleDateString('es')}${D.motivo ? '\nMotivo: ' + D.motivo : ''}${D.lugar ? '\nLugar: ' + D.lugar : ''}`)) });
  const prop = h('div.columna'), cert = h('div.columna');
  const verCert = async () => {
    if (D.origen === 'archivo') return vaciar(cert, h('button', { onclick: segura(async () => { const [r] = await elegir(['pfx', 'p12'], false); if (r) { D.certificado = r; verCert(); } }) }, D.certificado ? nombre(D.certificado) : 'Elegir archivo .pfx o .p12…'), campo('Contraseña del certificado', texto(D.clave_certificado, v => D.clave_certificado = v, { type: 'password', autocomplete: 'off' })));
    vaciar(cert, h('p.suave', 'Buscando certificados…'));
    const l = await orden('certificados');
    if (!l.length) return vaciar(cert, h('p.nota', 'No hay certificados para firmar en Windows. Instala el tuyo (por ejemplo, el de la FNMT), conecta el DNIe o usa un archivo .pfx.'));
    vaciar(cert, h('div.radios', l.map(c => h('label', h('input', { type: 'radio', name: 'cert', disabled: !c.vigente, checked: c.huella === D.huella, onchange: () => { D.huella = c.huella; D.titular = c.nombre; ed.pintar(); } }), h('span', h('b', c.nombre), h('small', `${c.emisor} · ${c.vigente ? 'caduca el' : 'caducó el'} ${c.caduca}`))))));
  };
  const ver = () => vaciar(prop, puede.almacen && botones([['windows', 'De este equipo'], ['archivo', 'Desde archivo']], D.origen, v => { D.origen = v; D.titular = null; segura(verCert)(); }, 'Certificado'), cert,
    casilla('Firma visible en la página', D.visible, v => { D.visible = v; if (!v) ed.els.slice().forEach(e => ed.quitar(e)); ed.herramienta(v && !ed.els.length ? 'sello' : null); }),
    h('button', { onclick: async () => { const r = D.imagen ? null : await pedirTrazo('firma'); D.imagen = r || null; ed.pintar(); ver(); } }, D.imagen ? 'Quitar la imagen de la firma' : 'Añadir mi firma dibujada'),
    campo('Motivo (opcional)', texto(D.motivo, v => { D.motivo = v; ed.pintar(); })), campo('Lugar (opcional)', texto(D.lugar, v => { D.lugar = v; ed.pintar(); })),
    casilla('Añadir sello de tiempo', D.sello, v => { D.sello = v; ver(); }, 'Necesita internet. Solo se envía una huella de la firma, no el documento.'), D.sello && campo('Servidor de sellado', texto(D.tsa, v => D.tsa = v)));
  ver(); segura(verCert)();
  ed.herramienta('sello');
  return { espacio: ed.nodo, panel: prop, cerrar: () => ed.cerrar(), editor: ed,
    opciones: () => {
      const z = ed.els[0];
      if (D.visible && !z) throw 'Arrastra sobre la página para colocar la firma, o desactiva la firma visible';
      if (D.origen === 'windows' ? !D.huella : !D.certificado) throw 'Elige un certificado';
      return { ...(D.origen === 'windows' ? { huella: D.huella } : { certificado: D.certificado, clave_certificado: D.clave_certificado }), motivo: D.motivo, lugar: D.lugar, ...(D.visible && { zona: { pagina: z.pagina, x: z.x, y: z.y, w: z.w, h: z.h }, ...(D.imagen && { imagen: D.imagen.src }) }), ...(D.sello && { tsa: D.tsa }) };
    } };
}

// ---------- Censurar ----------
export function censurar(S) {
  const a = S.archivos[0], PAT = [['email', 'Correos electrónicos'], ['telefono', 'Teléfonos'], ['tarjeta', 'Tarjetas bancarias'], ['iban', 'Cuentas (IBAN)'], ['dni', 'DNI, NIE y CIF'], ['fecha', 'Fechas']];
  const C = { patrones: new Set(), color: '#000000' };
  const res = h('div.cambios'), q = h('input', { type: 'text', placeholder: 'Palabra o frase', 'aria-label': 'Texto que quieres censurar', onkeydown: e => e.key === 'Enter' && buscar([], [q.value]) });
  const ed = new Editor(a, { girar: false, barra: [h('button', { onclick: () => ed.herramienta(ed.modo ? null : 'zona'), 'aria-pressed': 'true', class: 'alterna' }, 'Marcar zonas'), historial(() => ed)], nuevo: () => ({ tipo: 'zona', seguir: true }), dibujar: () => h('div.lleno', { style: `background:${C.color}` }), alCambiar: () => { S.ocupado = ed.els.length > 0; ver(); },
    alModo: m => ed?.nodo.querySelector('.alterna').setAttribute('aria-pressed', String(!!m)) });
  const ver = () => vaciar(res, h('p', h('b', ed.els.length === 1 ? '1 zona marcada' : `${ed.els.length} zonas marcadas`), ed.els.length > 0 && h('button.plano', { onclick: () => { ed.els = []; ed.pintar(); ed.elegir(null); ed.guardar(); } }, 'Quitar todas')),
    ed.els.map(e => h('div.cambio', h('button.plano', { onclick: () => { ed.herramienta(null); ed.v.ir(e.pagina, e.y); ed.elegir(e); } }, e.texto || 'Zona a mano', h('small', ` · pág. ${e.pagina}`)), boton('cerrar', 'No censurar', () => ed.quitar(e)))));
  const buscar = segura(async (patrones, textos) => {
    textos = textos.map(t => t.trim()).filter(Boolean);
    if (!patrones.length && !textos.length) throw 'Elige qué quieres buscar';
    const l = await orden('detectar_datos', { ruta: a.ruta, opciones: { patrones, buscar: textos, clave: a.clave } });
    const nuevas = l.filter(z => !ed.els.some(e => e.pagina === z.pagina && Math.abs(e.x - z.x) < 1 && Math.abs(e.y - z.y) < 1 && Math.abs(e.w - z.w) < 1));
    nuevas.forEach((z, i) => { const { tipo, ...r } = z; const e = { ...r, tipo: 'zona', id: `z${Date.now()}_${i}` }; ed.els.push(e); ed.pintarEl(e); });
    ed.guardar();
    aviso(l.length ? `${l.length} ${l.length === 1 ? 'coincidencia marcada' : 'coincidencias marcadas'}. Revísalas antes de censurar` : 'No se ha encontrado nada. Si es un escaneo, pásale antes OCR PDF');
    q.value = '';
  });
  ver(); ed.herramienta('zona');
  return { espacio: ed.nodo, cerrar: () => ed.cerrar(), editor: ed,
    panel: [h('h3', 'Buscar un texto'), h('div.fila', q, h('button', { onclick: () => buscar([], [q.value]) }, 'Marcar')), h('h3', 'Detectar datos personales'), PAT.map(([k, t]) => casilla(t, false, v => v ? C.patrones.add(k) : C.patrones.delete(k))), h('button', { onclick: () => buscar([...C.patrones], []) }, 'Detectar'),
      campo('Color', botones([['#000000', 'Negro'], ['#ffffff', 'Blanco'], ['#c8342c', 'Rojo']], C.color, v => { C.color = v; ed.pintar(); }, 'Color')), res],
    opciones: () => { if (!ed.els.length) throw 'Marca al menos una zona'; return { zonas: limpiar(ed.els).map(({ pagina, x, y, w, h }) => ({ pagina, x, y, w, h })), color: C.color }; } };
}

// ---------- Rellenar formulario ----------
export function rellenar(S) {
  const a = S.archivos[0], v = new Visor(a, { extra: h('span.suave', 'Escribe directamente en los campos') }), prop = h('div.columna', h('p.suave', 'Buscando campos…'));
  let campos = [], aplanar = false;
  const val = {}, pon = c => {
    for (const z of c.zonas) {
      const pos = `left:${z.x}px;top:${z.y}px;width:${z.w}px;height:${z.h}px;`, at = { style: pos + `font-size:${c.multilinea ? Math.min(10, z.h * 0.7) : Math.max(4, Math.min(12, z.h * 0.68))}px`, 'aria-label': c.nombre, title: c.nombre + (c.obligatorio ? ' (obligatorio)' : ''), disabled: c.bloqueado };
      const f = x => { val[c.nombre] = x; S.ocupado = true; };
      let n;
      if (c.tipo === 'casilla') n = h('input.relleno', { ...at, type: 'checkbox', checked: !!c.valor, onchange: e => f(e.target.checked) });
      else if (c.tipo === 'opciones') n = h('input.relleno', { ...at, type: 'radio', name: c.nombre, checked: c.valor === z.estado, onchange: () => f(z.estado) });
      else if (c.tipo === 'desplegable' || c.tipo === 'lista') n = h('select.relleno', { ...at, size: c.tipo === 'lista' ? Math.max(2, Math.min(c.opciones.length, 8)) : null, onchange: e => f(e.target.value) }, [c.tipo === 'desplegable' && h('option', { value: '' }, ''), ...c.opciones.map(o => h('option', { value: o.valor }, o.texto))]), n.value = c.valor;
      else if (c.tipo === 'texto') n = h((c.multilinea ? 'textarea' : 'input') + '.relleno', { ...at, value: c.valor || '', oninput: e => f(e.target.value) });
      if (n) { if (c.obligatorio) n.classList.add('obl'); v.capas[z.pagina]?.append(n); }
    }
  };
  orden('campos_leer', { ruta: a.ruta, clave: a.clave }).then(l => {
    campos = l;
    if (!l.length) return vaciar(prop, h('p.nota', 'Este PDF no tiene campos que rellenar. Puedes crearlos, o escribir encima con el editor.'), h('button', { onclick: () => S.ir('form_crear') }, 'Crear los campos'), h('button', { onclick: () => S.ir('editar') }, 'Escribir encima'));
    l.forEach(pon);
    const ob = l.filter(c => c.obligatorio).length;
    vaciar(prop, h('p', `${l.length} ${l.length === 1 ? 'campo' : 'campos'}${ob ? `, ${ob} obligatorios` : ''}.`), casilla('Fijar los datos', aplanar, x => aplanar = x, 'El formulario deja de poder cambiarse.'),
      h('button', { onclick: () => S.montar() }, 'Deshacer mis cambios'));
  }).catch(e => vaciar(prop, h('p.nota', mensaje(e))));
  return { espacio: v.nodo, panel: prop, cerrar: () => v.cerrar(),
    opciones: () => {
      const falta = campos.find(c => c.obligatorio && !(c.nombre in val ? val[c.nombre] : c.valor));
      if (falta) { if (falta.zonas[0]) v.ir(falta.zonas[0].pagina, falta.zonas[0].y); throw `Falta el campo obligatorio «${falta.nombre}»`; }
      if (!Object.keys(val).length && !aplanar) throw 'No has cambiado ningún campo';
      return { valores: val, aplanar };
    } };
}

// ---------- Crear formulario ----------
export function crearFormulario(S) {
  const a = S.archivos[0], TIPOS = [['texto', 'Texto', 160, 20], ['casilla', 'Casilla', 14, 14], ['opciones', 'Opción única', 120, 60], ['desplegable', 'Desplegable', 140, 20], ['lista', 'Lista', 140, 60]];
  const prop = h('div.columna');
  let n = 0;
  const ed = new Editor(a, { girar: false, barra: historial(() => ed), alSeleccionar: () => ver(), alCambiar: () => S.ocupado = ed.els.length > 0,
    nuevo: t => { const [, , w, al] = TIPOS.find(x => x[0] === t); return { tipo: t, clic: true, w, h: al, nombre: `${t} ${++n}`, borde: true, obligatorio: false, multilinea: false, valor: t === 'casilla' ? false : '', opciones: ['opciones', 'desplegable', 'lista'].includes(t) ? ['Opción 1', 'Opción 2', 'Opción 3'] : [] }; },
    dibujar: el => h('div.puesto' + (el.borde ? '' : '.sin'), { style: `--c:#2b6cb0;font-size:${Math.min(10, el.h * 0.6)}px;white-space:pre;align-items:${el.tipo === 'opciones' || el.tipo === 'lista' ? 'start' : 'center'}` }, el.tipo === 'opciones' ? el.opciones.map(o => '○ ' + o).join('\n') : el.tipo === 'lista' ? el.opciones.join('\n') : el.tipo === 'casilla' ? (el.valor ? '✓' : '') : el.nombre + (el.tipo === 'desplegable' ? ' ▾' : '')) });
  const ver = () => {
    const el = ed.sel, f = d => ed.cambiar(el, d);
    vaciar(prop, h('button', { onclick: segura(async () => {
      const l = await orden('campos_detectar', { ruta: a.ruta, clave: a.clave });
      l.forEach((c, i) => { const e = { obligatorio: false, opciones: [], valor: c.tipo === 'casilla' ? false : '', ...c, id: `d${Date.now()}_${i}` }; ed.els.push(e); ed.pintarEl(e); });
      ed.guardar();
      aviso(l.length ? `${l.length} campos detectados. Revisa los nombres` : 'No se han encontrado huecos. Añade los campos a mano');
    }) }, 'Detectar los huecos automáticamente'), h('h3', 'Añadir campo'), h('div.paleta', TIPOS.map(([k, t]) => h('button', { onclick: () => { ed.herramienta(k); aviso(CLIC() + ' en la página para colocarlo'); } }, t))),
      el ? [h('h3', TIPOS.find(x => x[0] === el.tipo)[1]), campo('Nombre', texto(el.nombre, v => f({ nombre: v }))), el.opciones.length > 0 && campo('Opciones, una por línea', h('textarea', { rows: 4, value: el.opciones.join('\n'), oninput: e => f({ opciones: e.target.value.split('\n').filter(x => x.trim()) }) })),
        el.tipo === 'casilla' ? casilla('Marcada al empezar', el.valor, v => f({ valor: v })) : ['texto', 'desplegable'].includes(el.tipo) && campo('Valor inicial', texto(el.valor, v => f({ valor: v }))), el.tipo === 'texto' && casilla('Varias líneas', el.multilinea, v => f({ multilinea: v })), casilla('Obligatorio', el.obligatorio, v => f({ obligatorio: v })), casilla('Con borde', el.borde, v => f({ borde: v })), acciones(ed, el)] : h('p.suave', 'Elige un campo para cambiar su nombre y sus opciones.'));
  };
  ver();
  return { espacio: ed.nodo, panel: prop, cerrar: () => ed.cerrar(), editor: ed, opciones: () => { if (!ed.els.length) throw 'Añade al menos un campo'; return { campos: limpiar(ed.els), detectar: false }; } };
}
