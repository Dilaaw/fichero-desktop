// Composants partagés.
import { icon } from './icons.js';
import { POINT, tr } from './lang.js';
export { icon };

/** Crée un élément. `class`, `style`, `dataset`, `onX` et attributs ; les enfants vides sont ignorés. */
export function h(tag, props = {}, ...children) {
  const [name, ...classes] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (classes.length) el.className = classes.join(' ');
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === 'class') el.className += ` ${v}`;
    else if (k === 'style') Object.assign(el.style, v);
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k in el && k !== 'list' && typeof v !== 'string') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

export const button = (label, onClick, props = {}) => h('button.btn', { type: 'button', onClick, ...props }, label);
export const iconButton = (name, label, onClick, props = {}) =>
  h('button.icon-btn', { type: 'button', 'aria-label': label, title: label, onClick, ...props }, icon(name));

export const section = (title, ...children) => h('section.section', {}, title && h('h3', {}, title), ...children);
export const row = (label, control) => h('div.row', {}, h('span', {}, label), control);

let moved = {};
/** Choix unique. options : [valeur, texte ou null, icône, nom accessible] */
export function segmented(options, value, onChange) {
  const el = h('div.segmented.slides', { role: 'radiogroup' }), key = JSON.stringify(options.map((o) => o[0]));
  const slide = (i) => { el.style.setProperty('--at', Math.max(0, i)); el.classList.toggle('none', i < 0); };
  const paint = (v) => {
    const i = options.findIndex((o) => o[0] === v), from = +el.style.getPropertyValue('--at');
    if (from !== i) moved = { key, from, at: performance.now() };
    [...el.children].forEach((b, k) => b.setAttribute('aria-checked', String(k === i)));
    slide(i);
  };
  el.append(...options.map(([v, text, ico, name]) =>
    h('button', { type: 'button', role: 'radio', 'aria-label': name, title: name, onClick: () => { paint(v); onChange(v); } },
      ico && icon(ico), text)));
  el.style.setProperty('--n', options.length);
  // Le panneau vient d'être redessiné par ce choix : le curseur repart d'où il était.
  const { from, at, key: same } = moved;
  paint(value);
  if (same === key && performance.now() - at < 150) { const i = +el.style.getPropertyValue('--at'); slide(from); requestAnimationFrame(() => requestAnimationFrame(() => slide(i))); }
  else el.classList.add('set'), requestAnimationFrame(() => el.classList.remove('set'));
  el.set = paint;
  return el;
}

export function toggleGroup(items) {
  return h('div.segmented', {}, items.map(([ico, name, on, change]) => {
    const b = h('button', { type: 'button', 'aria-label': name, title: name, 'aria-pressed': String(on) }, icon(ico));
    b.addEventListener('click', () => { on = !on; b.setAttribute('aria-pressed', String(on)); change(on); });
    return b;
  }));
}

export function toggle(value, onChange, label) {
  const el = h('button.toggle', { type: 'button', role: 'switch', 'aria-checked': String(!!value), 'aria-label': label });
  el.addEventListener('click', () => { value = !value; el.setAttribute('aria-checked', String(value)); onChange(value); });
  return el;
}

export function slider(value, { min, max, step = 1, neutral, label }, onInput) {
  const el = h('input.slider', { type: 'range', 'aria-label': label });
  Object.assign(el, { min, max, step, value });
  const paint = () => {
    const at = (v) => ((v - min) / (max - min)) * 100;
    const a = neutral === undefined ? 0 : at(neutral), b = at(+el.value);
    el.style.setProperty('--a', `${Math.min(a, b)}%`);
    el.style.setProperty('--b', `${Math.max(a, b)}%`);
  };
  el.addEventListener('input', () => { paint(); onInput(+el.value); });
  if (neutral !== undefined) el.addEventListener('dblclick', () => { el.value = neutral; paint(); onInput(neutral); });
  paint();
  return el;
}

/** Champ numérique : saisie, flèches du clavier et boutons. */
export function number(value, { min = 0, max = 9999, step = 1, unit = '', label, buttons = true }, onChange) {
  const show = (v) => String(+v.toFixed(1)).replace('.', POINT);
  const input = h('input', { type: 'text', inputmode: 'decimal', 'aria-label': label });
  input.value = show(value);
  const set = (v) => {
    if (Number.isNaN(v)) { input.value = show(value); return; }
    value = Math.min(max, Math.max(min, v));
    input.value = show(value);
    onChange(value);
  };
  input.addEventListener('change', () => set(parseFloat(input.value.replace(',', '.'))));
  input.addEventListener('focus', () => input.select());
  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); set(value + (e.key === 'ArrowUp' ? step : -step)); }
    if (e.key === 'Enter') input.blur();
  });
  const bump = (d, ico, name) => h('button', { type: 'button', tabindex: '-1', 'aria-label': name, onClick: () => set(value + d) }, icon(ico));
  const el = h('div.number', {}, buttons && bump(-step, 'minus', tr('Moins')), input, unit && h('span.unit', {}, unit), buttons && bump(step, 'plus', tr('Plus')));
  el.set = (v) => { value = v; if (document.activeElement !== input) input.value = show(v); };
  return el;
}

export function select(options, value, onChange, label) {
  const el = h('select.select', { 'aria-label': label }, options.map(([v, t, style]) => {
    const o = h('option', { style }, t);
    o.value = v;
    return o;
  }));
  el.value = value;
  el.addEventListener('change', () => onChange(el.value));
  return h('div.select-wrap', {}, el);
}

/* ---------- Surfaces flottantes ---------- */

let popover = null;
/** Efface une surface en douceur ; elle ne répond plus dès le début. */
export function leave(el, done) {
  if (!el) return;
  el.className = `${el.className.split(' ')[0]}-out`;
  el.inert = true;
  setTimeout(() => { el.remove(); done?.(); }, matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 200);
}
export function closePopover() { const p = popover; popover = null; leave(p); p?.onClose?.(); }
export function openPopover(anchor, content, { at } = {}) {
  const same = popover?.anchor === anchor && !at;
  closePopover();
  if (same) return;
  const el = h('div.popover', { role: 'dialog' }, content);
  document.body.append(el);
  const a = at ? { left: at.x, right: at.x, bottom: at.y, top: at.y } : anchor.getBoundingClientRect();
  const x = at ? a.left : a.right - el.offsetWidth;
  el.style.left = `${Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
  el.style.top = `${Math.max(8, Math.min(a.bottom + (at ? 2 : 8), innerHeight - el.offsetHeight - 8))}px`;
  el.anchor = anchor;
  popover = el;
  return el;
}
addEventListener('pointerdown', (e) => {
  if (popover && !popover.contains(e.target) && !popover.anchor?.contains(e.target)) closePopover();
}, true);
addEventListener('keydown', (e) => { if (e.key === 'Escape' && popover) { e.stopPropagation(); closePopover(); } }, true);

/** Menu : [texte, action, { danger, icon }] ou null pour un séparateur. */
export function menu(anchor, items, opts) {
  openPopover(anchor, h('div.menu', { role: 'menu' }, items.map((it) => it
    ? h('button', { type: 'button', role: 'menuitem', class: it[2]?.danger && 'danger', onClick: () => { closePopover(); it[1](); } }, it[2]?.icon && icon(it[2].icon), it[0])
    : h('hr'))), opts);
}

let toastTimer;
export function toast(text, action) {
  leave(document.querySelector('.toast'));
  const el = h('div.toast', { role: 'status' }, text, action && h('button', { type: 'button', onClick: () => { leave(el); action[1](); } }, action[0]));
  document.body.append(el);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => leave(el), action ? 6000 : 3500);
}
