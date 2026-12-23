// Fenêtre d'impression : l'aperçu montre exactement les points envoyés à l'imprimante.
import { explain, post, pref, printer, setPref, signal } from './api.js';
import { percent, tr } from './lang.js';
import { pageSize, resize } from './model.js';
import { stage } from './machine.js';
import { formatFields, sheetOf, sizeOf } from './paper.js';
import { paperPicker } from './papers.js';
import { DOTS, HEAD, offset, pack, unpack } from './raster.js';
import { code, fill, loadCodes, ready as laidOut, renderPage } from './render.js';
import { amounts, cites, records } from './series.js';
import { FAULTS, connect, nameOf, obstacle, usable, watch } from './printer.js';
import { h, icon, iconButton, leave, number, row, section, segmented, select, slider, toast, toggle } from './ui.js';

const outcome = signal(null);
export const finished = (id, end) => { outcome.value = { id, end }; };

/** Page → lignes de la tête. En paysage, la page est tournée d'un quart de tour. */
async function bitsOf(doc, page, { mirror, side, ...context }) {
  let cv = await renderPage(doc, page, DOTS, context);
  if (doc.landscape) {
    const t = Object.assign(document.createElement('canvas'), { width: cv.height, height: cv.width });
    const c = t.getContext('2d', { willReadFrequently: true });
    c.translate(t.width, 0);
    c.rotate(Math.PI / 2);
    c.drawImage(cv, 0, 0);
    cv = t;
  }
  const { data } = cv.getContext('2d').getImageData(0, 0, cv.width, cv.height);
  return pack(data, cv.width, cv.height, { mirror, side });
}

/** `at` : ligne de la série affichée dans la page. */
export function openPrint(doc, currentPage = 0, at = 0) {
  if (document.querySelector('.modal')) return;
  const rows = records(doc.data), series = rows.length > 0;
  let by = '', leaves = [], total = 0;
  /** Exemplaires d'une ligne : un, ou le nombre lu dans la colonne choisie. */
  const times = (i) => (by === '' ? 1 : +rows[i][by] || 0);
  /** Tout ce qui peut sortir : chaque page, pour chaque ligne de la série. */
  function spread() {
    leaves = (series ? rows.map((_, i) => i) : [0]).filter(times).flatMap((i) => doc.pages.map((_, page) => ({ page, at: i })));
    total = leaves.length;
  }
  spread();
  let shown = Math.min(at * doc.pages.length + currentPage, total - 1), copies = 1, scope = 'all', from = 1, to = total;
  let halted = false, media = doc.paper === 'roll' ? 'roll' : pref('media', 'sheet'), mirror = false, job = null, dead = false, over = false;
  const kind = () => (media === 'roll' ? 'roll' : 'sheet');
  const own = { w: doc.w, h: doc.h }, sizes = { roll: sizeOf('roll'), sheet: sizeOf('sheet'), [doc.paper]: own }, chosen = {}, custom = {};
  const side = () => (out.w * DOTS < HEAD ? pref('side', 'center') : 'center');

  /** Le document tel qu'il sort : au format du papier, sans toucher à l'original. */
  let out = doc;
  function lay() {
    const s = sizes[kind()], grow = !!chosen[kind()];
    if (s.w === doc.w && (kind() === 'roll' || s.h === doc.h)) { out = doc; return; }
    const k = grow ? s.w / doc.w : Math.min(1, s.w / doc.w);
    out = resize({ ...doc, pages: structuredClone(doc.pages) }, kind() === 'roll' ? { w: s.w, h: doc.h * k } : sheetOf(s, doc.landscape), grow);
  }

  const canvas = h('canvas');
  const paper = h('div.proof', {}, canvas), feed = h('div.feed', {}, paper);
  const count = h('span');
  const prev = iconButton('prev', tr('Page précédente'), () => flip(-1)), next = iconButton('next', tr('Page suivante'), () => flip(1));
  const flip = (d) => { shown = Math.max(0, Math.min(total - 1, shown + d)); preview(); };

  let ticket = 0;
  async function preview() {
    const mine = ++ticket;
    count.textContent = `${shown + 1} / ${total}`;
    prev.disabled = shown === 0; next.disabled = shown === total - 1;
    const leaf = leaves[shown], view = out, bits = await bitsOf(view, view.pages[leaf.page], { mirror, side: side(), at: leaf.at });
    if (mine !== ticket) return;
    const { data, w: head, h: rows } = unpack(bits), w = Math.min(head, Math.round(view.w * DOTS));
    canvas.width = w; canvas.height = rows;
    canvas.getContext('2d').putImageData(new ImageData(data, head, rows), -Math.max(0, offset(w, side())), 0);
    // Une page paysage sort de côté, mais se relit à l'endroit.
    if (view.landscape) {
      const flat = Object.assign(document.createElement('canvas'), { width: w, height: rows });
      flat.getContext('2d').drawImage(canvas, 0, 0);
      canvas.width = rows; canvas.height = w;
      const c = canvas.getContext('2d');
      c.translate(0, w);
      c.rotate(-Math.PI / 2);
      c.drawImage(flat, 0, 0);
    }
    fit();
  }
  /** La feuille entière tient dans le cadre ; un long rouleau défile. */
  function fit() {
    const ratio = canvas.width / canvas.height, W = feed.clientWidth - 52, H = feed.clientHeight - 26;
    const width = Math.max(Math.min(W, H * ratio), ratio < 0.62 ? W * 0.55 : 0);
    paper.style.width = `${width}px`;
    paper.style.height = `${width / ratio}px`;
    feed.classList.toggle('long', width / ratio > H + 1);
  }

  const picked = () => (scope === 'one' ? [leaves[shown]] : scope === 'range' ? leaves.slice(Math.min(from, to) - 1, Math.max(from, to)) : leaves);
  /** Nombre de pages qui sortiront. */
  const amount = () => copies * picked().reduce((sum, l) => sum + times(l.at), 0);
  const extent = h('div.fields');
  function drawExtent() {
    const bound = (v, label, set) => number(v, { min: 1, max: total, buttons: false, label }, (x) => { set(Math.round(x)); ready(); });
    const range = h('div.range', { hidden: scope !== 'range' },
      h('label', {}, tr('De'), bound(from, tr('Du numéro'), (v) => { from = v; })),
      h('label', {}, tr('à'), bound(to, tr('Au numéro'), (v) => { to = v; })));
    extent.replaceChildren(segmented([['all', tr('Toutes')], ['one', tr('Actuelle')], ['range', tr('Plage')]], scope, (v) => { scope = v; range.hidden = v !== 'range'; ready(); }), range, warn);
  }
  const warn = h('p.warn', { hidden: true });
  /** Un code impossible à encoder resterait blanc : on le dit avant d'imprimer. */
  async function verify() {
    const pages = doc.pages.map((p) => ({ ...p, objects: p.objects.filter((o) => o.type === 'code' && cites(o, doc.data)) })).filter((p) => p.objects.length);
    const wrong = [];
    for (let i = 0; pages.length && i < rows.length && !dead; i += 50) {
      const batch = rows.slice(i, i + 50).flatMap((_, k) => pages.map((p) => [i + k, fill(doc, p, { at: i + k })]));
      await Promise.all(batch.map(([, p]) => loadCodes(p)));
      for (const [k, p] of batch) if (p.objects.some((o) => o.value && code(o) === null) && wrong.at(-1) !== k + 1) wrong.push(k + 1);
    }
    warn.hidden = !wrong.length;
    const list = { rows: wrong.slice(0, 6).join(', ') + (wrong.length > 6 ? '…' : '') };
    warn.textContent = wrong.length > 1 ? tr('Code illisible : lignes {rows}', list) : tr('Code illisible : ligne {rows}', list);
  }
  const lists = amounts(doc.data);
  const share = lists.length ? select([['', tr('Autant pour tous')], ...lists.map(([i, name]) => [String(i), tr('Selon « {name} »', { name })])], by, (v) => {
    const leaf = leaves[shown];
    by = v;
    spread();
    shown = Math.max(0, leaves.findIndex((l) => l.at >= leaf.at && l.page === leaf.page));
    from = 1; to = total;
    drawExtent(); preview(); ready();
  }, tr('Exemplaires par ligne')) : null;
  const mirrorToggle = h('div');
  const drawMirror = () => mirrorToggle.replaceChildren(row(tr('Miroir'), toggle(mirror, (v) => { mirror = v; preview(); }, tr('Miroir'))));
  drawMirror();

  const papers = paperPicker('print', ['sheet', 'roll', 'tattoo'], media, (v) => { media = v; if (v !== 'tattoo') setPref('media', v); mirror = v === 'tattoo'; drawMirror(); drawFormat(); }, (k) => sizes[k === 'roll' ? 'roll' : 'sheet']);
  const format = h('div.fields'), place = h('div.fields');
  const drawPlace = () => place.replaceChildren(...(out.w * DOTS < HEAD
    ? [row('Position', segmented([['left', null, 'left', tr('À gauche')], ['center', null, 'center', tr('Au centre')], ['right', null, 'right', tr('À droite')]], side(), (v) => { setPref('side', v); preview(); }))] : []));
  const relay = () => { lay(); drawPlace(); preview(); };
  function drawFormat() {
    const k = kind();
    format.replaceChildren(formatFields(k, sizes[k], (size) => { sizes[k] = size; chosen[k] = true; relay(); papers.refresh(); }, custom, { length: false }), place);
    relay();
  }

  const go = h('button.primary.large', { type: 'button', onClick: () => start() }, tr('Imprimer'));
  const stop = h('button.btn.large', { type: 'button', hidden: true, onClick: () => { if (over) return close(); stop.disabled = halted = true; post('/api/printer/cancel'); } }, tr('Annuler|impression'));
  const bar = h('div.bar-track', { hidden: true }, h('i'));
  const chooser = h('div.chooser');
  let shape;
  function drawChooser(s) {
    const list = usable(s).map((d) => [d.id, nameOf(d)]);
    const shown = list.length > 1 || (list.length && ['choose', 'paused'].includes(s.link));
    if (shown && !s.id) list.unshift(['', tr('Choisir…')]);
    if (shape === (shape = JSON.stringify([shown, s.id, list]))) return;
    chooser.replaceChildren(...(shown ? [section(tr('Imprimante'), select(list, s.id, (id) => id && connect(id), tr('Imprimante')))] : []));
  }
  const settings = h('div.settings', {}, chooser,
    section('Copies', number(1, { min: 1, max: 99, label: 'Copies' }, (v) => { copies = Math.round(v); ready(); }), share),
    total > 1 && section(series && doc.pages.length === 1 ? tr('Série') : 'Pages', extent),
    section(tr('Papier'), papers, format, mirrorToggle),
    section(tr('Intensité'), slider(pref('density', 2), { min: 0, max: 4, step: 1, label: tr('Intensité') }, (v) => setPref('density', v))));
  const box = h('div.print', { role: 'dialog', 'aria-modal': 'true', 'aria-label': tr('Imprimer') },
    h('div.preview', {}, feed, h('div.slot'), total > 1 && h('div.pager', {}, prev, count, next)),
    h('div.side', {}, iconButton('close', tr('Fermer'), close, { class: 'close' }), settings, h('footer', {}, bar, stop, go)));
  const modal = h('div.modal', {}, box);
  modal.addEventListener('pointerdown', (e) => { if (e.target === modal) close(); });
  const onKey = (e) => {
    if (e.key === 'Escape') close();
    if (e.key === 'Enter' && !go.hidden && !go.disabled && !/^(INPUT|BUTTON)$/.test(document.activeElement?.tagName)) start();
    if (!/^INPUT$/.test(document.activeElement?.tagName) && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) flip(e.key === 'ArrowLeft' ? -1 : 1);
  };
  document.addEventListener('keydown', onKey);
  document.body.append(modal);
  const resized = new ResizeObserver(fit);
  resized.observe(feed);

  async function start() {
    const view = out, list = picked(), now = new Date(), id = (Date.now() % 1e9) | 0;
    // Un numéro de copie dans le texte oblige à composer chaque exemplaire.
    const numbered = list.some((l) => view.pages[l.page].objects.some((o) => cites(o, doc.data, 'n')));
    const sheets = [], order = [], made = new Map(), groups = new Map();
    for (const l of list) groups.set(l.at, [...groups.get(l.at) ?? [], l]);
    for (let r = 0; r < copies; r++) for (const [at, group] of groups) for (let t = 0; t < times(at); t++) for (const { page } of group) {
      const n = numbered ? r * times(at) + t + 1 : 1, key = `${page}:${at}:${n}`;
      if (!made.has(key)) {
        const context = { mirror, side: side(), at, n, now };
        made.set(key, sheets.length);
        sheets.push({ size: pageSize(view, laidOut(view, view.pages[page], context)), bits: () => bitsOf(view, view.pages[page], context) });
      }
      order.push(made.get(key));
    }
    if (!order.length) return;
    job = id;
    halted = false;
    perform(view, sheets, order);
    running(0);
    try {
      for (const [i, s] of sheets.entries()) {
        const bits = await s.bits();
        if (halted) break;
        await post(`/api/page/${id}`, bits);
        if (sheets.length > 20) count.textContent = tr('Préparation {done}', { done: percent(Math.round(((i + 1) / sheets.length) * 100)) });
      }
      if (halted) { job = null; await post(`/api/page/${id}/drop`); idle(); preview(); return; }
      await post('/api/print', JSON.stringify({ job: id, order, density: pref('density', 2), paper: media }));
    } catch (e) { job = null; post(`/api/page/${id}/drop`).catch(() => {}); idle(); toast(explain(e)); }
  }
  /** L'imprimante en volume sort les mêmes points que la vraie. */
  let show = null;
  function perform(view, sheets, order) {
    const w = Math.min(HEAD, Math.round(view.w * DOTS)), left = offset(w, side());
    const image = async (bits) => {
      const { data, w: head, h: rows } = unpack(bits), k = Math.min(1, 4096 / rows);
      const full = Object.assign(document.createElement('canvas'), { width: w, height: rows });
      full.getContext('2d').putImageData(new ImageData(data, head, rows), -Math.max(0, left), 0);
      if (k === 1) return full;
      const small = Object.assign(document.createElement('canvas'), { width: Math.round(w * k), height: Math.round(rows * k) });
      small.getContext('2d').drawImage(full, 0, 0, small.width, small.height);
      return small;
    };
    show = stage(feed.parentElement, {
      roll: media === 'roll', width: view.w, shift: (HEAD / 2 - (Math.max(0, left) + w / 2)) / DOTS, count: order.length,
      pages: (i) => { const s = sheets[order[i]]; return { length: view.landscape ? s.size.w : s.size.h, ink: w / DOTS, image: () => s.bits().then(image) }; },
    });
    box.classList.toggle('live', !!show);
  }
  function strike() { show?.close(); show = null; box.classList.remove('live'); }
  function running(percent, cancelling) {
    show?.progress(percent / 100);
    box.classList.add('running');
    go.hidden = true; stop.hidden = bar.hidden = false;
    stop.textContent = cancelling ? tr('Annulation…') : tr('Annuler|impression');
    box.style.setProperty('--done', percent / 100);
  }
  function idle() {
    strike();
    box.classList.remove('running');
    go.hidden = false; stop.hidden = bar.hidden = true; stop.disabled = false;
    const why = obstacle(printer.value);
    const n = amount();
    go.disabled = !!why || !n;
    go.textContent = why ?? (series ? tr('Imprimer ({n})', { n }) : tr('Imprimer'));
  }
  const ready = () => { if (!job && !over) idle(); };
  const offs = [
    watch(),
    printer.on(drawChooser),
    printer.on((s) => {
      if (s.job && s.job.id === job) {
        running(s.job.percent, s.job.cancelling);
        if (total > 1) count.textContent = `${s.job.page} / ${s.job.pages}`;
      } else if (!job && !over) idle();
    }),
    outcome.on((o) => {
      if (!o || o.id !== job) return;
      job = null;
      if (o.end === 'done') { over = true; running(100); stop.textContent = tr('Terminé'); show?.finish(); setTimeout(close, show ? 2200 : 700); } else { idle(); preview(); if (o.end !== 'cancelled') toast(FAULTS[o.end] ?? explain(o.end)); }
    }, false),
  ];
  function close() {
    if (dead) return;
    dead = true;
    // L'impression continue ; son avancement reste visible dans la barre d'outils.
    offs.forEach((f) => f());
    resized.disconnect();
    document.removeEventListener('keydown', onKey);
    leave(modal, strike);
  }
  post('/api/printer/refresh').catch(() => {});
  drawExtent();
  drawFormat();
  verify();
}

/* ---------- Export ---------- */

export async function exportPdf(doc) {
  const id = (Date.now() % 1e9) | 0, scale = 12, now = new Date();
  const leaves = Array.from({ length: records(doc.data).length || 1 }, (_, at) => doc.pages.map((p) => [p, at])).flat();
  for (const [p, at] of leaves) {
    const cv = await renderPage(doc, p, scale, { at, now });
    const { data } = cv.getContext('2d').getImageData(0, 0, cv.width, cv.height);
    const gray = new Uint8Array(cv.width * cv.height);
    for (let i = 0; i < gray.length; i++) gray[i] = 0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2];
    await post(`/api/export/page/${id}?w=${cv.width}&h=${cv.height}&mm=${cv.width / scale}`, gray);
  }
  return post(`/api/export/pdf/${id}?name=${encodeURIComponent(doc.name)}`);
}
export async function exportPng(doc, page, at) {
  const cv = await renderPage(doc, doc.pages[page], 12, { at });
  const blob = await new Promise((ok) => cv.toBlob(ok, 'image/png'));
  return post(`/api/export/png?name=${encodeURIComponent(doc.name)}`, blob);
}
