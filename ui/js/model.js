// Le document : pages et objets, toutes les mesures en millimètres.
import { post } from './api.js';
import { tr } from './lang.js';
import { SANS } from './platform.js';

export const uid = () => Math.random().toString(36).slice(2, 10);
export const PT = 25.4 / 72;
/** Largeur que la tête peut imprimer. */
const REACH = 206;

const COMMON = { x: 0, y: 0, w: 60, h: 40, r: 0 };
const KINDS = {
  text: { text: '', font: SANS, size: 16, bold: false, italic: false, underline: false, align: 'left', lh: 1.3, list: 'none', invert: false, white: false, fit: false },
  image: { asset: '', nw: 1, nh: 1, mode: 'auto', light: 0, contrast: 0, invert: false, crop: { x: 0, y: 0, w: 1, h: 1 } },
  shape: { shape: 'rect', stroke: 0.5, fill: 0, radius: 0, dash: false },
  draw: { strokes: [], stroke: 0.7 },
  code: { kind: 'qr', value: '', ssid: '', pass: '', label: true },
  table: { rows: 4, cols: 3, cells: [], font: SANS, size: 12, head: true, stroke: 0.25, align: 'left', valign: 'middle' },
};
export const make = (type, props = {}) => ({ id: uid(), type, ...COMMON, ...structuredClone(KINDS[type]), ...props });
export const newPage = (objects = [], bg = 'none') => ({ id: uid(), bg, objects });
export const newDoc = (props = {}) => ({
  id: uid() + uid(), name: tr('Sans titre'), paper: 'sheet', w: 210, h: 297, landscape: false, pages: [newPage()],
  created: Date.now(), updated: Date.now(), ...props,
});
/** Les documents d'avant le choix du format étaient en A4, ou sur un rouleau de même largeur. */
export function adopt(doc) {
  if (!doc.w) Object.assign(doc, doc.paper === 'roll' ? { w: 210, h: 0, landscape: false } : { w: 210, h: 297 });
  return doc;
}

/** Rectangle droit englobant un objet, rotation comprise. */
export function bounds(o) {
  const a = (o.r * Math.PI) / 180, c = Math.abs(Math.cos(a)), s = Math.abs(Math.sin(a));
  const w = o.w * c + o.h * s, h = o.w * s + o.h * c;
  return { x: o.x + (o.w - w) / 2, y: o.y + (o.h - h) / 2, w, h };
}
export function union(objects) {
  const b = objects.map(bounds);
  const x = Math.min(...b.map((r) => r.x)), y = Math.min(...b.map((r) => r.y));
  return { x, y, w: Math.max(...b.map((r) => r.x + r.w)) - x, h: Math.max(...b.map((r) => r.y + r.h)) - y };
}

/** `w` et `h` sont ceux du papier tel qu'il sort ; `h` vaut 0 quand la longueur suit le contenu. */
const sheet = (doc, long) => (doc.landscape ? { w: long, h: doc.w } : { w: doc.w, h: long });
const end = (doc, page) => Math.max(0, ...page.objects.map((o) => { const b = bounds(o); return doc.landscape ? b.x + b.w : b.y + b.h; }));

/** Taille d'une page, à l'endroit. Sans longueur fixée, elle s'arrête après son contenu. */
export function pageSize(doc, page) {
  return sheet(doc, doc.h || Math.min(2000, Math.max(Math.min(60, doc.w / 2), Math.ceil(end(doc, page) + Math.min(10, doc.w / 12)))));
}
/** Même chose avant tout contenu : la longueur libre est infinie. */
export const openSize = (doc) => sheet(doc, doc.h || Infinity);
/** Bande non imprimable de chaque côté. */
export const edge = (doc) => Math.max(0, doc.w - REACH) / 2;

export function scale(o, k) {
  for (const p of ['x', 'y', 'w', 'h', 'size', 'stroke', 'radius']) if (o[p]) o[p] *= k;
  return o;
}
/** Change le papier ; le contenu suit, à l'échelle et centré. */
export function resize(doc, to, grow = true) {
  const free = !doc.h, side = doc.landscape, from = doc.pages.map((p) => sheet(doc, doc.h || end(doc, p)));
  Object.assign(doc, to);
  const t = openSize(doc);
  doc.pages.forEach((p, i) => {
    const s = from[i], fit = Math.min(t.w / s.w, t.h / s.h), k = Number.isFinite(fit) ? Math.min(fit, grow ? Infinity : 1) : 1;
    const dx = free && side || t.w === Infinity ? 0 : (t.w - s.w * k) / 2, dy = free && !side || t.h === Infinity ? 0 : (t.h - s.h * k) / 2;
    if (k !== 1 || dx || dy) for (const o of p.objects) { scale(o, k); o.x += dx; o.y += dy; }
  });
  return doc;
}

export const wifi = (o) => {
  const esc = (s) => s.replace(/([\\;,:"])/g, '\\$1');
  return o.ssid ? `WIFI:T:${o.pass ? 'WPA' : 'nopass'};S:${esc(o.ssid)};${o.pass ? `P:${esc(o.pass)};` : ''};` : '';
};

/** Document ouvert : modifications, annulation, enregistrement automatique. */
export function openStore(doc) {
  const subs = new Set();
  const past = [], future = [], tables = new Map();
  let key = null, at = 0, timer = 0, saving = Promise.resolve();
  // Le tableau d'une série peut être long : l'historique ne retient que son identifiant.
  const snap = () => {
    if (doc.data) tables.set(doc.data.id, doc.data);
    return JSON.stringify({ name: doc.name, paper: doc.paper, w: doc.w, h: doc.h, landscape: doc.landscape, pages: doc.pages, data: doc.data?.id ?? null });
  };
  const emit = () => subs.forEach((f) => f());

  const save = () => {
    clearTimeout(timer);
    if (!timer) return saving;
    timer = 0;
    saving = post(`/api/doc/${doc.id}`, JSON.stringify(doc)).catch(() => {});
    return saving;
  };
  const touched = () => {
    doc.updated = Date.now();
    clearTimeout(timer);
    timer = setTimeout(save, 500);
    emit();
  };
  const travel = (from, to) => {
    if (!from.length) return false;
    to.push(snap());
    const state = JSON.parse(from.pop());
    Object.assign(doc, state, { data: tables.get(state.data) });
    key = null;
    touched();
    return true;
  };

  return {
    doc,
    /** Ligne de la série montrée dans la page. */
    at: 0,
    on: (f) => { subs.add(f); return () => subs.delete(f); },
    emit,
    save,
    snap,
    /** Applique `fn`. Deux appels rapprochés avec la même clé forment une seule étape. */
    change(fn, group = null) {
      const now = Date.now();
      if (!group || group !== key || now - at > 900) this.push(snap());
      key = group; at = now;
      fn(doc);
      touched();
    },
    /** Enregistre une étape à partir d'un état pris avant un geste. */
    touch: touched,
    commit(before) {
      if (before === snap()) return emit();
      this.push(before);
      key = null;
      touched();
    },
    push(state) {
      past.push(state);
      if (past.length > 200) past.shift();
      future.length = 0;
    },
    undo: () => travel(past, future),
    redo: () => travel(future, past),
    get canUndo() { return past.length > 0; },
    get canRedo() { return future.length > 0; },
  };
}
