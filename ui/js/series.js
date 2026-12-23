// Série : chaque ligne d'un tableau donne un exemplaire de la page. Dans le document, `{Nom}` cite une colonne.
import { LOCALE, tr } from './lang.js';
import { uid } from './model.js';

const TOKEN = /\{([^{}\n]+)\}/g;
const read = new WeakMap();
/** Un tableau n'est jamais modifié, seulement remplacé : son analyse est gardée. */
function parse(data) {
  let p = read.get(data);
  if (!p) {
    const index = new Map(), cols = (data.rows[0] ?? []).map((title, i) => {
      const base = (data.head && title.replace(/[{}]/g, '').replace(/\s+/g, ' ').trim()) || tr('Colonne {n}', { n: i + 1 });
      let name = base;
      for (let n = 2; index.has(name.toLowerCase()); n++) name = `${base} ${n}`;
      index.set(name.toLowerCase(), i);
      return name;
    });
    // Un document écrit dans l'autre langue garde ses colonnes sans titre.
    cols.forEach((_, i) => { for (const word of ['colonne', 'column']) if (!index.has(`${word} ${i + 1}`)) index.set(`${word} ${i + 1}`, i); });
    read.set(data, (p = { cols, index, rows: data.head ? data.rows.slice(1) : data.rows }));
  }
  return p;
}
export const columns = (data) => (data ? parse(data).cols : []);
export const records = (data) => (data ? parse(data).rows : []);

/** Tableau lu par le moteur → série. Une première ligne sans nombre est prise pour les titres. */
export function series({ name, rows }) {
  const value = (c) => /\d/.test(c) && /^[\d\s.,:/€$£%+-]+$/.test(c);
  return { id: uid(), name, head: rows.length > 1 && !rows[0].some(value), rows };
}

/** Remplace les colonnes, la date, l'heure et le numéro de copie. */
export function filler(doc, { at = 0, n = 1, now = new Date() } = {}) {
  const p = doc.data && parse(doc.data), record = p?.rows[at] ?? [];
  const fixed = {
    date: () => now.toLocaleDateString(LOCALE, { day: 'numeric', month: 'long', year: 'numeric' }),
    heure: () => now.toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' }),
    time: () => fixed.heure(),
    n: () => String(n),
  };
  return (text) => !text?.includes('{') ? text : text.split('\n').flatMap((line) => {
    let cited = false;
    const out = line.replace(TOKEN, (all, name) => {
      const i = p?.index.get(name.trim().toLowerCase());
      if (i === undefined) return fixed[name]?.() ?? all;
      cited = true;
      return record[i] ?? '';
    });
    // Une ligne d'adresse sans contenu ne laisse pas de trou.
    return cited && !out.trim() ? [] : [out];
  }).join('\n');
}

const FIELDS = ['text', 'value', 'ssid', 'pass'];
/** Applique `f` à tout ce qui peut citer une colonne. */
export function each(o, f) {
  for (const k of FIELDS) if (o[k]) o[k] = f(o[k]);
  if (o.cells) o.cells = o.cells.map((r) => r.map((c) => c && f(c)));
  return o;
}
const written = (o) => [...FIELDS.map((k) => o[k]), ...(o.cells ?? []).flat()].filter(Boolean);
export const hasToken = (o) => written(o).some((t) => t.includes('{'));
/** L'objet cite-t-il ce mot, ou une colonne de la série ? */
export function cites(o, data, word) {
  const p = data && parse(data);
  return written(o).some((t) => [...t.matchAll(TOKEN)].some(([, name]) => (word ? name === word && !p?.index.has(word) : p?.index.has(name.trim().toLowerCase()))));
}

/** Change le tableau ; les colonnes qui changent seulement de titre sont suivies dans la page. */
export function retitle(doc, data) {
  const from = parse(doc.data).index, to = parse(data).cols;
  const rename = (t) => t.replace(TOKEN, (all, name) => { const i = from.get(name.trim().toLowerCase()); return i === undefined ? all : `{${to[i]}}`; });
  doc.data = data;
  for (const p of doc.pages) p.objects.forEach((o) => each(o, rename));
}

/** Colonnes de petits nombres entiers : elles peuvent fixer le nombre d'exemplaires. */
export function amounts(data) {
  const rows = records(data);
  return columns(data).map((name, i) => [i, name]).filter(([i]) => rows.every((r) => /^\d{0,3}$/.test(r[i])) && rows.some((r) => +r[i] > 0));
}
