// Ce qui change d'un système à l'autre : la touche des raccourcis et les polices présentes partout.
const MAC = /Mac/.test(navigator.platform);
document.documentElement.classList.toggle('windows', !MAC);

/** La touche des raccourcis est-elle enfoncée ? */
export const mod = (e) => (MAC ? e.metaKey : e.ctrlKey);
export const shortcut = (e) => mod(e) && !e.altKey && !(MAC ? e.ctrlKey : e.metaKey);

export const SANS = MAC ? 'Helvetica Neue' : 'Arial';
/** Titres et modèles. */
export const DISPLAY = MAC ? 'Avenir Next' : 'Segoe UI';
export const SERIF = MAC ? 'Didot' : 'Georgia';
export const FAVORITES = MAC
  ? [SANS, DISPLAY, 'Futura', 'Georgia', SERIF, 'Baskerville', 'American Typewriter', 'Courier New', 'Marker Felt', 'Snell Roundhand']
  : [SANS, DISPLAY, 'Bahnschrift', SERIF, 'Cambria', 'Times New Roman', 'Courier New', 'Segoe Print', 'Ink Free', 'Segoe Script'];
