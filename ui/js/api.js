// Liaison avec le moteur Rust.
import { tr } from './lang.js';

const read = async (r) => {
  const data = await r.json();
  if (!r.ok) throw new Error(data.error);
  return data;
};
export const get = (path) => fetch(path).then(read);
// WebKit ne transmet pas le contenu d'un fichier à un protocole d'app : on envoie ses octets.
export const post = async (path, body = '') =>
  read(await fetch(path, { method: 'POST', body: body instanceof Blob ? await body.arrayBuffer() : body }));
export const ipc = (message) => window.ipc?.postMessage(message);

/** Canal minimal : un état, des abonnés. */
export function signal(value) {
  const subs = new Set();
  return {
    get value() { return value; },
    set value(v) { value = v; subs.forEach((f) => f(v)); },
    on(f, now = true) { subs.add(f); if (now) f(value); return () => subs.delete(f); },
  };
}

export const printer = signal({ link: 'searching', id: '', name: '', printers: [], battery: null, fault: null, job: null });

let prefs = {};
export const loadPrefs = async () => { prefs = await get('/api/prefs').catch(() => ({})); };
export const pref = (key, fallback) => prefs[key] ?? fallback;
let saving = Promise.resolve(), waiting = false;
/** Une écriture à la fois, toujours avec les dernières valeurs. */
export function setPref(key, value) {
  prefs[key] = value;
  if (waiting) return;
  waiting = true;
  saving = saving.then(() => { waiting = false; return post('/api/prefs', JSON.stringify(prefs)); }).catch(() => {});
}
export const prefsSaved = () => saving;

const ERRORS = {
  locked: tr('Ce PDF est protégé par un mot de passe.'),
  unreadable: tr('Ce fichier ne peut pas être ouvert.'),
  word: tr('Enregistrez ce document en PDF, puis ouvrez-le.'),
  table: tr('Exportez ce tableau en Excel (.xlsx) ou en CSV.'),
  empty: tr('Ce tableau est vide.'),
  disk: tr("L'enregistrement a échoué. Vérifiez l'espace disque."),
};
export const explain = (e) => ERRORS[e?.message ?? e] ?? tr("L'opération a échoué.");
