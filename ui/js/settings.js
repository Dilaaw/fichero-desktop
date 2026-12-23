// Réglages : ce qui vaut pour toute l'app, enregistré dès qu'on le change.
import { get, ipc, post, pref, printer, setPref } from './api.js';
import { fontPicker } from './inspector.js';
import { tr } from './lang.js';
import { formatFields, sizeOf } from './paper.js';
import { paperPicker } from './papers.js';
import { SANS } from './platform.js';
import { known, nameField, nameOf, forget, watch } from './printer.js';
import { closePopover, h, iconButton, leave, number, row, section, segmented, slider, toast, toggle } from './ui.js';

let shut = null;
export const closeSettings = () => shut?.();

export function openSettings({ speak }) {
  if (document.querySelector('.modal')) return;
  closePopover();

  const mac = h('div', { hidden: true });
  get('/api/service').then(({ on }) => {
    if (on === null) return;
    mac.replaceChildren(row(tr('Menu Imprimer du Mac'), toggle(on, (v) => post(`/api/service/${v ? 'on' : 'off'}`).then((r) => {
      if (r.on) toast(tr('Dans une app : Imprimer, puis PDF, puis Fichero'));
    }), tr('Menu Imprimer du Mac'))));
    mac.hidden = false;
  }, () => {});

  const text = (change) => setPref('text', { ...pref('text', {}), ...change });
  const list = h('div.known');
  const printers = section(tr('Imprimantes'), list);
  const drawPrinters = (s) => {
    if (list.contains(document.activeElement) && document.activeElement.matches('input')) return;
    const all = known();
    printers.hidden = !all.length;
    list.replaceChildren(...all.map((d) => h('div.row', {}, nameField(d),
      h('span.state', {}, d.id === s.id && s.link === 'ready' ? tr('Connectée') : s.printers.some((o) => o.id === d.id) ? tr('À portée') : tr('Hors de portée')),
      iconButton('trash', tr('Oublier {name}', { name: nameOf(d) }), () => forget(d), { class: 'danger', disabled: !!s.job }))));
  };

  const papers = paperPicker('prefs', ['sheet', 'roll'], pref('media', 'sheet'), (v) => { setPref('media', v); drawFormat(v); }, sizeOf);
  const format = h('div.fields');
  const drawFormat = (kind) => format.replaceChildren(formatFields(kind, sizeOf(kind), (size) => { setPref(kind, size); papers.refresh(); }));
  drawFormat(pref('media', 'sheet'));

  const box = h('div.prefs', { role: 'dialog', 'aria-modal': 'true', 'aria-label': tr('Réglages') },
    h('header', {}, h('h2', {}, tr('Réglages')), iconButton('close', tr('Fermer'), () => close())),
    h('div.prefs-body', {},
      section(tr('Général'),
        row(tr('Langue'), segmented([['auto', 'Auto'], ['fr', 'Français'], ['en', 'English']], pref('lang', 'auto'), speak)),
        row(tr('Apparence'), segmented([['auto', 'Auto'], ['light', tr('Clair')], ['dark', tr('Sombre')]], pref('theme', 'auto'), (v) => { setPref('theme', v); ipc(`theme-${v}`); })),
        mac),
      section(tr('Impression'),
        row(tr('Papier'), papers),
        format,
        row(tr('Intensité'), slider(pref('density', 2), { min: 0, max: 4, label: tr('Intensité') }, (v) => setPref('density', v)))),
      section(tr('Texte'),
        row(tr('Police'), fontPicker(pref('text', {}).font ?? SANS, (font) => text({ font }))),
        row(tr('Taille'), number(pref('text', {}).size ?? 24, { min: 4, max: 400, unit: 'pt', label: tr('Taille') }, (size) => text({ size })))),
      printers));
  const modal = h('div.modal', {}, box);
  modal.addEventListener('pointerdown', (e) => { if (e.target === modal) close(); });
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  document.addEventListener('keydown', onKey);
  document.body.append(modal);
  const offs = [watch(), printer.on(drawPrinters)];

  function close() {
    if (!shut) return;
    shut = null;
    document.activeElement?.blur();
    offs.forEach((f) => f());
    document.removeEventListener('keydown', onKey);
    leave(modal);
  }
  shut = close;
}
