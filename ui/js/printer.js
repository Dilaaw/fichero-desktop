// État des imprimantes : pastille, choix et réglages.
import { post, pref, printer, setPref } from './api.js';
import { percent, tr } from './lang.js';
import { button, h, icon, openPopover, row, select } from './ui.js';

export const FAULTS = {
  cover: tr('Capot ouvert'), paper: tr('Plus de papier'), hot: tr('Trop chaude'), battery: tr('Batterie faible'),
  lost: tr('Connexion perdue'), silent: tr("L'imprimante ne répond plus"),
};
const LINKS = { off: tr('Bluetooth éteint'), denied: tr('Bluetooth refusé'), paused: tr('Déconnectée'), searching: tr('Recherche…'), choose: tr('Choisir une imprimante'), connecting: tr('Connexion…') };

/** Ce qui empêche d'imprimer, ou `null`. */
export function obstacle(s) {
  if (s.link === 'searching') return tr('Allumez une imprimante');
  if (s.link === 'choose') return tr('Choisissez une imprimante');
  if (s.link !== 'ready') return LINKS[s.link];
  return s.fault && s.fault !== 'battery' ? FAULTS[s.fault] : null;
}

export const usable = (s) => s.printers.filter((d) => d.supported);
export const connect = (id) => post(`/api/printer/connect?id=${encodeURIComponent(id)}`);

/** Imprimantes déjà utilisées, à portée ou non. */
export const known = () => Object.entries(pref('known', {})).map(([id, name]) => ({ id, name }));
/** Retient l'imprimante reliée : c'est elle qui sera reprise à la prochaine ouverture. */
export function remember(s) {
  if (s.link !== 'ready' || !s.id) return;
  if (pref('printer') !== s.id) setPref('printer', s.id);
  if (pref('known', {})[s.id] !== s.name) setPref('known', { ...pref('known', {}), [s.id]: s.name });
}
export function forget({ id }) {
  for (const key of ['known', 'names']) {
    const { [id]: _, ...rest } = pref(key, {});
    setPref(key, rest);
  }
  if (pref('printer') === id) setPref('printer', null);
  post(`/api/printer/forget?id=${encodeURIComponent(id)}`);
  // Coupée tout de suite à l'écran, sinon elle serait aussitôt retenue de nouveau.
  const s = printer.value;
  printer.value = s.id === id ? { ...s, link: 'paused', id: '' } : { ...s };
}

/** Nom choisi, sinon le modèle ; deux modèles identiques sont distingués par la fin de leur identifiant. */
export function nameOf(d) {
  const names = pref('names', {});
  const twin = [...printer.value.printers, ...known()].some((o) => o.id !== d.id && o.name === d.name && !names[o.id]);
  return names[d.id] ?? (twin ? `${d.name} · ${d.id.slice(-4)}` : d.name);
}
function rename(d, name) {
  const { [d.id]: _, ...names } = pref('names', {});
  if (name && name !== d.name) names[d.id] = name;
  setPref('names', names);
  printer.value = { ...printer.value };
}

export const nameField = (d) => h('input.printer-name', {
  value: nameOf(d), 'aria-label': tr("Nom de l'imprimante"), spellcheck: false, maxLength: 40,
  onKeydown: (e) => { if (e.key === 'Enter') e.target.blur(); },
  onBlur: (e) => { const v = e.target.value.trim(); if (v !== nameOf(d)) rename(d, v); },
});

let watchers = 0;
/** Tient la liste à jour tant qu'elle est affichée. Renvoie de quoi arrêter. */
export function watch() {
  if (!watchers++) post('/api/printer/watch?on=1');
  return () => { if (!--watchers) post('/api/printer/watch?on=0'); };
}

function battery(s) {
  const el = h('span.battery', { class: [s.battery <= 15 && 'low', s.charging && 'charging'].filter(Boolean).join(' ') }, h('i', { style: { width: `${s.battery}%` } }));
  return el;
}

export function chip() {
  const el = h('button.chip', { type: 'button', 'aria-label': tr('Imprimante') });
  printer.on((s) => {
    const blocked = obstacle(s), job = s.job;
    el.dataset.state = job ? 'busy' : s.link !== 'ready' ? 'away' : blocked ? 'fault' : 'ready';
    el.replaceChildren(...[
      icon('printer'),
      !job && s.link === 'ready' && !blocked && usable(s).length > 1 && h('span.which', {}, nameOf(s)),
      job ? h('span', {}, tr('Impression {done}', { done: percent(job.percent) })) : s.link !== 'ready' ? h('span', {}, LINKS[s.link]) : blocked ? h('span', {}, blocked) : s.battery !== null && battery(s),
      !job && s.link === 'ready' && !blocked && s.battery !== null && h('span', {}, percent(s.battery)),
    ].filter(Boolean));
  });
  el.addEventListener('click', () => { post('/api/printer/refresh'); const p = openPopover(el, panel()); if (p) p.onClose = watch(); });
  return el;
}

function panel() {
  const el = h('div.printer-panel');
  const item = (d, s) => h('button', { type: 'button', disabled: !d.supported || !!s.job || d.id === s.id, onClick: () => connect(d.id) },
    icon('printer'), h('span', {}, nameOf(d)), h('small', {}, !d.supported ? tr('Non compatible') : d.id === s.id ? LINKS.connecting : ''));
  const draw = (s) => {
    if (document.activeElement?.matches('.printer-name')) return;
    const ready = s.link === 'ready', on = ready || s.link === 'paused' || s.link === 'searching' || s.link === 'choose' || s.link === 'connecting';
    const list = s.printers.filter((d) => !ready || d.id !== s.id);
    const minutes = [5, 10, 20, 30, 60, 120];
    if (s.auto_off && !minutes.includes(s.auto_off)) minutes.push(s.auto_off);
    el.replaceChildren(...[
      ready
        ? h('header', {}, nameField({ id: s.id, name: s.name }), h('span', { class: s.fault ? 'fault' : '' }, s.fault ? FAULTS[s.fault] : s.job ? tr('Impression') : s.charging ? tr('En charge') : tr('Prête')))
        : h('header', {}, h('strong', {}, tr('Imprimantes')), h('span', {}, !on ? LINKS[s.link] : list.length ? '' : LINKS.searching)),
      ready && s.battery !== null && row(tr('Batterie'), h('span.value', {}, battery(s), percent(s.battery))),
      ready && s.auto_off && row(tr('Arrêt automatique'), select(minutes.sort((a, b) => a - b).map((m) => [String(m), m < 60 ? `${m} min` : `${m / 60} h`]), String(s.auto_off), (v) => post(`/api/printer/off?min=${v}`), tr('Arrêt automatique'))),
      !ready && list.length && h('div.printers', {}, list.map((d) => item(d, s))),
      ready && h('div.actions', {},
        button(tr('Avancer le papier'), () => post(`/api/printer/feed?paper=${pref('media', 'sheet')}`), { disabled: !!s.job }),
        button(tr('Déconnecter'), () => post('/api/printer/disconnect'), { disabled: !!s.job })),
      ready && list.length && h('div.printers.others', {}, h('h3', {}, tr('Autres imprimantes')), list.map((d) => item(d, s))),
    ].filter(Boolean));
  };
  const off = printer.on((s) => {
    if (el.isConnected || !el.childNodes.length) draw(s); else off();
  });
  return el;
}
