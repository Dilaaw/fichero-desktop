// Papier : formats connus, choix par défaut et champs partagés par le panneau, l'impression et les réglages.
import { pref } from './api.js';
import { h, number, row, select, toggle } from './ui.js';

const SHEETS = [
  ['A4', 210, 297], ['A5', 148, 210], ['A6', 105, 148], ['Lettre', 216, 279], ['Légal', 216, 356],
  ['', 200, 200], ['', 150, 150], ['', 100, 150], ['', 100, 100], ['', 58, 40],
];
const ROLLS = [210, 148, 105, 102, 72, 58, 50, 48];
/** Ce que l'imprimante accepte, en millimètres. */
const WIDTH = { min: 13, max: 216, unit: 'mm' }, LENGTH = { min: 13, max: 2000, unit: 'mm' };

/** Taille choisie dans les réglages pour ce type de papier. */
export const sizeOf = (kind) => ({ w: 210, h: kind === 'roll' ? 0 : 297, ...pref(kind, {}) });
export const standard = () => { const paper = pref('media', 'sheet'); return { paper, ...sizeOf(paper) }; };

/** Un format déjà large, comme une étiquette, se présente dans le sens où il est écrit. */
export const sheetOf = ({ w, h: long }, landscape) => ({ paper: 'sheet', w, h: long, landscape: landscape && w <= long });

/** Format du papier : une liste, plus les mesures quand il est personnalisé. `state` garde ce choix d'un affichage à l'autre. */
export function formatFields(kind, size, onChange, state = {}, { length = true } = {}) {
  const el = h('div.fields'), roll = kind === 'roll';
  const set = (change) => { size = { ...size, ...change }; onChange(size); };
  const draw = () => {
    const known = roll ? ROLLS.includes(size.w) : SHEETS.some(([, w, l]) => w === size.w && l === size.h);
    const own = state.own === kind || !known;
    const list = roll
      ? ROLLS.map((w) => [String(w), `${w} mm`])
      : SHEETS.map(([name, w, l]) => [`${w}x${l}`, name ? `${name} · ${w} × ${l}` : `${w} × ${l} mm`]);
    const choose = (v) => {
      state.own = v === 'own' ? kind : null;
      const [w, l] = v.split('x').map(Number);
      if (v !== 'own') set(roll ? { w } : { w, h: l });
      draw();
    };
    el.replaceChildren(...[
      row(roll ? 'Largeur' : 'Format', select([...list, ['own', 'Personnalisé']], own ? 'own' : roll ? String(size.w) : `${size.w}x${size.h}`, choose, roll ? 'Largeur du rouleau' : 'Format')),
      own && row(roll ? '' : 'Largeur', number(size.w, { ...WIDTH, label: 'Largeur du papier' }, (w) => set({ w }))),
      own && !roll && row('Hauteur', number(size.h, { ...LENGTH, label: 'Hauteur du papier' }, (l) => set({ h: l }))),
      roll && length && row('Longueur fixe', toggle(!!size.h, (on) => { set({ h: on ? 100 : 0 }); draw(); }, 'Longueur fixe')),
      roll && length && !!size.h && row('Longueur', number(size.h, { ...LENGTH, label: 'Longueur du papier' }, (l) => set({ h: l }))),
    ].filter(Boolean));
  };
  draw();
  return el;
}
