// Langue de l'interface, choisie par le moteur et inscrite dans la page.
import { EN } from './en.js';

/** Étiquette complète, pour les dates : « fr-FR », « en-US »… */
export const LOCALE = document.documentElement.lang;
const french = LOCALE.startsWith('fr');
export const POINT = french ? ',' : '.';
export const percent = (n) => (french ? `${n} %` : `${n}%`);

/** Le texte dans la langue choisie ; `values` remplit les `{mots}`. */
export function tr(text, values) {
  const out = french ? text.split('|')[0] : EN[text] ?? text;
  return values ? out.replace(/\{(\w+)\}/g, (all, k) => values[k] ?? all) : out;
}
