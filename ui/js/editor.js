// Éditeur de pages : sélection, gestes, saisie, zoom.
import { explain, post, pref, setPref } from './api.js';
import { inspector } from './inspector.js';
import { POINT, percent, tr } from './lang.js';
import { bounds, edge, make, newPage, openSize, openStore, pageSize, scale, uid, union } from './model.js';
import { mod } from './platform.js';
import { cellText, cellTop, codeText, drawPage, fill, filled, fontCss, rowBox, textBox, textHeight, trace, whenReady } from './render.js';
import { columns, filler, hasToken, records, retitle, series } from './series.js';
import { DOTS } from './raster.js';
import { closePopover, h, icon, iconButton, menu, toast } from './ui.js';

const RAD = Math.PI / 180;
const MIN = 2;
const spin = (x, y, deg) => { const c = Math.cos(deg * RAD), s = Math.sin(deg * RAD); return [x * c - y * s, x * s + y * c]; };
const isLine = (o) => o.type === 'shape' && (o.shape === 'line' || o.shape === 'arrow');
const isQr = (o) => o.type === 'code' && (o.kind === 'qr' || o.kind === 'wifi');
const CORNERS = ['nw', 'ne', 'se', 'sw'], SIDES = ['n', 'e', 's', 'w'];
const handlesOf = (o) => (isLine(o) ? ['w', 'e'] : o.type === 'text' ? ['e', 'w', ...CORNERS] : o.type === 'draw' || isQr(o) ? CORNERS : [...SIDES, ...CORNERS]);

let clipboard = null;

export function openEditor(root, doc, { onPrint, onHome, chip }) {
  const store = openStore(doc);
  let zoom = 3, fitted = true, sel = new Set(), current = 0, pen = false;
  let gesture = null, edit = null, live = null, hover = null, guides = [], marquee = null;
  const views = new Map();

  /* ---------- Structure ---------- */

  const name = h('input.doc-name', { type: 'text', 'aria-label': tr('Nom du document'), spellcheck: 'false' });
  name.addEventListener('change', () => store.change((d) => { d.name = name.value.trim() || tr('Sans titre'); }));
  name.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === 'Escape') name.blur(); });
  const undo = iconButton('undo', tr('Annuler'), () => command('undo'));
  const redo = iconButton('redo', tr('Rétablir'), () => command('redo'));
  const tool = (ico, label, act) => h('button.tool', { type: 'button', onClick: act }, icon(ico), h('span', {}, label));
  const penTool = tool('draw', tr('Dessin'), () => setPen(!pen));
  const zoomLabel = h('button', { type: 'button', 'aria-label': tr('Page entière'), onClick: () => command('zoom-fit') });
  const sheets = h('div.sheets');
  // Lignes de la série : la page montre les vraies valeurs de chacune.
  const place = h('span'), before = iconButton('prev', tr('Ligne précédente'), () => goTo(store.at - 1)), after = iconButton('next', tr('Ligne suivante'), () => goTo(store.at + 1));
  const pager = h('div.records', { hidden: true }, before, place, after);
  const stage = h('div.stage', { tabindex: '-1' }, sheets);
  const side = h('aside.inspector');
  root.replaceChildren(h('div.editor', {},
    h('header.bar', {},
      iconButton('back', tr('Tous les documents'), onHome, { class: 'back' }), name,
      h('div.spacer'), undo, redo, chip,
      h('button.primary', { type: 'button', onClick: () => onPrint() }, tr('Imprimer'))),
    h('nav.tools', { 'aria-label': tr('Ajouter') },
      tool('text', tr('Texte'), () => insertText()),
      tool('image', 'Image', () => pick()),
      tool('shape', tr('Forme'), () => insert(make('shape', { w: 60, h: 40 }))),
      tool('table', tr('Tableau'), () => insert(make('table', { w: 150, h: 48, cells: [['', '', '']] }))),
      tool('code', 'Code', () => insert(make('code', { w: 40, h: 40, value: 'https://' }))),
      penTool),
    h('div.desk', {}, stage, pager,
      h('div.zoom', {}, iconButton('minus', tr('Réduire'), () => command('zoom-out')), zoomLabel, iconButton('plus', tr('Agrandir'), () => command('zoom-in')))),
    side));

  const page = () => doc.pages[current] ?? doc.pages[0];
  const find = (id) => { for (const p of doc.pages) { const o = p.objects.find((x) => x.id === id); if (o) return o; } return null; };
  const pageOf = (id) => doc.pages.findIndex((p) => p.objects.some((o) => o.id === id));
  const selected = () => [...sel].map(find).filter(Boolean);
  const viewOf = (p) => views.get(p.id);

  const addPage = h('button.add-page', { type: 'button', onClick: () => {
    store.change((d) => d.pages.push(newPage([], d.pages.at(-1).bg)));
    reveal(doc.pages.length - 1);
  } }, icon('plus'), 'Page');

  const seen = new IntersectionObserver((entries) => entries.forEach((e) => {
    const v = e.target.view;
    v.visible = e.isIntersecting;
    if (v.visible) schedule(); else { v.canvas.width = v.canvas.height = 1; v.dirty = true; }
  }), { root: stage, rootMargin: '500px' });

  function makeView(p) {
    const canvas = h('canvas'), overlay = h('div.overlay'), tools = h('div.page-tools');
    const el = h('div.sheet', {}, canvas, overlay, tools);
    const v = { id: p.id, el, canvas, overlay, tools, dirty: true, visible: false };
    el.view = v;
    seen.observe(el);
    return v;
  }

  function sync() {
    const ids = new Set(doc.pages.map((p) => p.id));
    for (const [id, v] of views) if (!ids.has(id)) { seen.unobserve(v.el); v.el.remove(); views.delete(id); }
    doc.pages.forEach((p, i) => {
      let v = views.get(p.id);
      if (!v) views.set(p.id, (v = makeView(p)));
      if (sheets.children[i] !== v.el) sheets.insertBefore(v.el, sheets.children[i] ?? null);
      const size = pageSize(doc, p);
      v.size = size;
      v.el.style.width = `${size.w * zoom}px`;
      v.el.style.height = `${size.h * zoom}px`;
      v.dirty = true;
    });
    if (sheets.lastChild !== addPage) sheets.append(addPage);
    sel = new Set([...sel].filter(find));
    current = Math.min(current, doc.pages.length - 1);
    if (document.activeElement !== name) name.value = doc.name;
    undo.disabled = !store.canUndo;
    redo.disabled = !store.canRedo;
    const lines = records(doc.data).length;
    pager.hidden = lines < 2;
    place.textContent = `${store.at + 1} / ${lines}`;
    before.disabled = store.at === 0; after.disabled = store.at >= lines - 1;
    zoomLabel.textContent = percent(Math.round((zoom / 3.78) * 100));
    pageTools();
    overlay();
    placeEditor();
    schedule();
  }

  function pageTools() {
    doc.pages.forEach((p, i) => {
      const many = doc.pages.length > 1;
      viewOf(p).tools.replaceChildren(...[
        many && iconButton('up', tr('Monter la page'), () => movePage(i, -1), { disabled: i === 0 }),
        many && iconButton('down', tr('Descendre la page'), () => movePage(i, 1), { disabled: i === doc.pages.length - 1 }),
        iconButton('copy', tr('Dupliquer la page'), () => {
          store.change((d) => d.pages.splice(i + 1, 0, { ...structuredClone(p), id: uid(), objects: p.objects.map((o) => ({ ...structuredClone(o), id: uid() })) }));
          reveal(i + 1);
        }),
        many && iconButton('trash', tr('Supprimer la page'), () => store.change((d) => d.pages.splice(i, 1))),
      ].filter(Boolean));
    });
  }
  const movePage = (i, d) => { store.change((x) => x.pages.splice(i + d, 0, x.pages.splice(i, 1)[0])); reveal(i + d); };
  const reveal = (i) => { current = i; viewOf(doc.pages[i])?.el.scrollIntoView({ block: 'center', behavior: 'smooth' }); };

  /* ---------- Dessin ---------- */

  let frame = 0;
  function schedule() { frame ||= requestAnimationFrame(paint); }
  function paint() {
    frame = 0;
    for (const p of doc.pages) {
      const v = viewOf(p);
      if (!v?.dirty || !v.visible) continue;
      v.dirty = false;
      const scale = Math.min(12, zoom * devicePixelRatio);
      const w = Math.round(v.size.w * scale), hh = Math.round(v.size.h * scale);
      if (v.canvas.width !== w || v.canvas.height !== hh) { v.canvas.width = w; v.canvas.height = hh; }
      drawPage(v.canvas.getContext('2d'), doc, fill(doc, p, { at: store.at, raw: edit && !edit.cell ? edit.id : null }), scale, { live, editing: edit?.id, cell: edit?.cell });
    }
  }
  function refresh() { for (const v of views.values()) v.dirty = true; schedule(); }
  whenReady(refresh);

  function overlay() {
    for (const p of doc.pages) {
      const v = viewOf(p), parts = [];
      const box = (o, cls, ...kids) => h(`div.${cls}`, { style: {
        left: `${o.x * zoom}px`, top: `${o.y * zoom}px`, width: `${o.w * zoom}px`, height: `${o.h * zoom}px`, transform: o.r ? `rotate(${o.r}deg)` : '',
      } }, kids);
      const chosen = p.objects.filter((o) => sel.has(o.id));
      if (hover && !sel.has(hover) && !gesture) { const o = p.objects.find((x) => x.id === hover); if (o) parts.push(box(o, 'hover')); }
      for (const o of chosen) {
        const single = chosen.length === 1 && sel.size === 1 && !edit;
        const tight = Math.min(o.w, o.h) * zoom < 30 && !isLine(o);
        if (edit?.id === o.id && !edit.cell) continue;
        parts.push(box(o, 'chosen',
          single && handlesOf(o).filter((k) => !tight || k.length === 2 || (o.type === 'text' && k.length === 1)).map((k) => {
            const i = h('i', { class: `handle ${k}`, dataset: { handle: k } });
            i.style.cursor = cursor(k, o.r);
            return i;
          }),
          single && !isLine(o) && h('i', { class: 'spin', dataset: { handle: 'spin' } })));
      }
      if (gesture?.page === p) {
        for (const g of guides) parts.push(h('div.guide', { style: g.axis === 'x' ? { left: `${g.at * zoom}px`, top: 0, bottom: 0, width: '1px' } : { top: `${g.at * zoom}px`, left: 0, right: 0, height: '1px' } }));
        if (gesture.angle !== undefined) parts.push(h('div.angle', { style: { left: `${gesture.px}px`, top: `${gesture.py}px` } }, `${Math.round(gesture.angle)}°`));
      }
      if (marquee?.page === p) parts.push(box({ ...marquee, r: 0 }, 'marquee'));
      v.overlay.replaceChildren(...parts);
    }
  }
  function cursor(k, r = 0) {
    const base = { n: 0, ne: 45, e: 90, se: 135, s: 180, sw: 225, w: 270, nw: 315 }[k];
    return ['ns-resize', 'nesw-resize', 'ew-resize', 'nwse-resize'][Math.round((base + r) / 45) % 4];
  }

  /* ---------- Sélection ---------- */

  const panel = inspector(side, {
    store, selected, page, change, select, command,
    align, order, duplicate, remove, replaceImage: () => pick((item) => replaceImage(item)),
    contain, recompose, cite, column, openTable, retitleTable, closeTable, shown: (o) => filled(o, filler(doc, { at: store.at })), cell: () => !!edit?.cell,
  });
  function select(ids) {
    sel = new Set(ids);
    if (sel.size) current = Math.max(0, pageOf([...sel][0]));
    overlay();
    panel.update(true);
  }
  /** Modifie les objets choisis ; la hauteur des textes suit leur contenu. */
  function change(fn, group) {
    store.change(() => selected().forEach((o) => { fn(o); fix(o); }), group);
  }
  function fix(o) {
    // Pendant la saisie on voit les noms des colonnes ; ensuite, leur contenu.
    if (o.type === 'text') o.h = textHeight(edit?.id === o.id ? { ...o, fit: false } : filled(o, filler(doc, { at: store.at })));
    if (isQr(o)) o.h = o.w * (o.kind === 'wifi' && o.label ? 1 + 0.13 * [o.ssid, o.pass].filter(Boolean).length : 1);
  }

  function hit(p, x, y) {
    const tol = 5 / zoom;
    for (const o of [...p.objects].reverse()) {
      let [dx, dy] = spin(x - o.x - o.w / 2, y - o.y - o.h / 2, -o.r);
      dx = Math.abs(dx) - o.w / 2; dy = Math.abs(dy) - o.h / 2;
      if (dx > tol || dy > tol) continue;
      // Un grand cadre vide laisse passer le clic en son centre.
      const hollow = (o.type === 'shape' && !o.fill && !isLine(o)) || o.type === 'draw';
      if (hollow && Math.min(o.w, o.h) > 40 && Math.max(dx, dy) < -Math.max(tol * 1.6, o.stroke * 2)) continue;
      return o;
    }
    return null;
  }

  /* ---------- Gestes ---------- */

  const locate = (e) => {
    const el = e.target.closest?.('.sheet') ?? [...views.values()].find((v) => { const r = v.el.getBoundingClientRect(); return e.clientY >= r.top && e.clientY <= r.bottom; })?.el;
    if (!el) return null;
    const r = el.getBoundingClientRect();
    const index = doc.pages.findIndex((p) => p.id === el.view.id);
    return { p: doc.pages[index], index, x: (e.clientX - r.left) / zoom, y: (e.clientY - r.top) / zoom, px: e.clientX - r.left, py: e.clientY - r.top };
  };

  stage.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.target.closest('button, .typing')) return;
    if (edit) endEdit();
    document.activeElement?.blur?.();
    const at = locate(e);
    if (!at) return select([]);
    current = at.index;
    stage.setPointerCapture(e.pointerId);
    const base = { page: at.p, sx: at.x, sy: at.y, before: store.snap(), moved: false };

    if (pen) {
      const pts = [at.x, at.y];
      gesture = { ...base, kind: 'pen', pts };
      return;
    }
    const handle = e.target.dataset?.handle;
    if (handle) {
      const o = selected()[0];
      gesture = { ...base, kind: handle === 'spin' ? 'spin' : 'size', handle, o, from: structuredClone(o) };
      return;
    }
    const o = hit(at.p, at.x, at.y);
    if (!o) {
      if (!e.shiftKey) select([]);
      gesture = { ...base, kind: 'marquee', keep: [...sel] };
      return;
    }
    const again = !e.shiftKey && sel.size === 1 && sel.has(o.id) ? o : null;
    if (e.shiftKey) select(sel.has(o.id) ? [...sel].filter((i) => i !== o.id) : [...sel, o.id]);
    else if (!sel.has(o.id)) select([o.id]);
    if (sel.has(o.id)) gesture = { ...base, kind: 'move', copy: e.altKey, again };
  });

  stage.addEventListener('pointermove', (e) => {
    const at = locate(e);
    if (!gesture) {
      const o = at && !pen && !edit && e.target.closest('.sheet') ? hit(at.p, at.x, at.y) : null;
      if ((o?.id ?? null) !== hover) { hover = o?.id ?? null; overlay(); }
      stage.classList.toggle('over', !!o);
      return;
    }
    const r = viewOf(gesture.page).el.getBoundingClientRect();
    const x = (e.clientX - r.left) / zoom, y = (e.clientY - r.top) / zoom;
    const dx = x - gesture.sx, dy = y - gesture.sy;
    if (!gesture.moved && gesture.kind !== 'pen' && Math.hypot(dx, dy) * zoom < 3) return;
    if (!gesture.moved) begin();
    gesture.px = e.clientX - r.left + 18; gesture.py = e.clientY - r.top + 18;
    ({ move, size, spin: turn, marquee: sweep, pen: ink })[gesture.kind](x, y, dx, dy, e);
    viewOf(gesture.page).dirty = true;
    if (!doc.h) sync(); else { overlay(); schedule(); }
    panel.live();
  });

  function begin() {
    gesture.moved = true;
    hover = null;
    if (gesture.kind === 'move') {
      if (gesture.copy) {
        const copies = selected().map((o) => ({ ...structuredClone(o), id: uid() }));
        gesture.page.objects.push(...copies);
        sel = new Set(copies.map((o) => o.id));
      }
      gesture.from = selected().map((o) => [o, o.x, o.y]);
      gesture.box = union(selected());
      gesture.lines = targets(gesture.page, sel);
    }
    if (gesture.kind === 'size') gesture.lines = targets(gesture.page, sel);
    if (gesture.kind === 'size' || gesture.kind === 'spin') live = new Set(sel);
  }

  /** Lignes d'accroche : bords et axes de la page, marges imprimables, autres objets. */
  function targets(p, skip) {
    const m = edge(doc), across = [0, m, doc.w / 2, doc.w - m, doc.w], along = doc.h ? [0, doc.h / 2, doc.h] : [0];
    const [xs, ys] = doc.landscape ? [along, across] : [across, along];
    for (const o of p.objects) {
      if (skip.has(o.id)) continue;
      const b = bounds(o);
      xs.push(b.x, b.x + b.w / 2, b.x + b.w);
      ys.push(b.y, b.y + b.h / 2, b.y + b.h);
    }
    return { xs, ys };
  }
  function snap(points, lines) {
    let best = null;
    for (const p of points) for (const l of lines) {
      const d = l - p;
      if (Math.abs(d) * zoom < 6 && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, at: l };
    }
    return best;
  }

  function move(x, y, dx, dy, e) {
    if (e.shiftKey) { if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0; }
    const b = gesture.box;
    guides = [];
    if (!mod(e)) {
      const gx = snap([b.x + dx, b.x + dx + b.w / 2, b.x + dx + b.w], gesture.lines.xs);
      const gy = snap([b.y + dy, b.y + dy + b.h / 2, b.y + dy + b.h], gesture.lines.ys);
      if (gx && !(e.shiftKey && !dx)) { dx += gx.d; guides.push({ axis: 'x', at: gx.at }); }
      if (gy && !(e.shiftKey && !dy)) { dy += gy.d; guides.push({ axis: 'y', at: gy.at }); }
    }
    for (const [o, ox, oy] of gesture.from) { o.x = ox + dx; o.y = oy + dy; }
  }

  function size(x, y, dx, dy, e) {
    const { o, from: f, handle: k } = gesture;
    guides = [];
    if (isLine(o)) {
      const [ax, ay] = spin(k === 'e' ? -f.w / 2 : f.w / 2, 0, f.r);
      const px = f.x + f.w / 2 + ax, py = f.y + f.h / 2 + ay;
      let a = Math.atan2(k === 'e' ? y - py : py - y, k === 'e' ? x - px : px - x) / RAD;
      const near = Math.round(a / 45) * 45;
      if (e.shiftKey) a = Math.round(a / 15) * 15; else if (Math.abs(a - near) < 3) a = near;
      o.w = Math.max(MIN, Math.hypot(x - px, y - py));
      o.r = a;
      const [bx, by] = spin(k === 'e' ? o.w / 2 : -o.w / 2, 0, a);
      o.x = px + bx - o.w / 2; o.y = py + by - o.h / 2;
      return;
    }
    let [lx, ly] = spin(dx, dy, -f.r);
    let l = -f.w / 2, r = f.w / 2, t = -f.h / 2, b = f.h / 2;
    const corner = k.length === 2;
    const locked = corner && (o.type !== 'shape' && o.type !== 'table' && !(o.type === 'code' && !isQr(o)) ? !e.shiftKey || o.type !== 'image' : e.shiftKey);
    if (!f.r && !locked && !mod(e)) {
      const cx = f.x + f.w / 2, cy = f.y + f.h / 2;
      if (/[ew]/.test(k)) { const g = snap([cx + (k.includes('e') ? r : l) + lx], gesture.lines.xs); if (g) { lx += g.d; guides.push({ axis: 'x', at: g.at }); } }
      if (/[ns]/.test(k)) { const g = snap([cy + (k.includes('s') ? b : t) + ly], gesture.lines.ys); if (g) { ly += g.d; guides.push({ axis: 'y', at: g.at }); } }
    }
    if (k.includes('e')) r = Math.max(l + MIN, r + lx);
    if (k.includes('w')) l = Math.min(r - MIN, l + lx);
    if (k.includes('s')) b = Math.max(t + MIN, b + ly);
    if (k.includes('n')) t = Math.min(b - MIN, t + ly);
    if (locked) {
      const s = Math.max((r - l) / f.w, (b - t) / f.h);
      if (k.includes('e')) r = l + f.w * s; else l = r - f.w * s;
      if (k.includes('s')) b = t + f.h * s; else t = b - f.h * s;
    }
    if (o.type === 'image' && !corner) [l, r, t, b] = trim(o, f, k, l, r, t, b);
    o.w = r - l;
    if (o.type === 'text') {
      // Un coin agrandit les lettres, un côté change la largeur du bloc.
      if (corner) o.size = Math.max(4, f.size * (o.w / f.w));
      o.h = textHeight(o);
      if (k.includes('n')) t = b - o.h; else b = t + o.h;
    } else o.h = b - t;
    const [cx, cy] = spin((l + r) / 2, (t + b) / 2, f.r);
    o.x = f.x + f.w / 2 + cx - o.w / 2;
    o.y = f.y + f.h / 2 + cy - o.h / 2;
  }

  /** Les côtés d'une image la recadrent, sans jamais la déformer. */
  function trim(o, f, k, l, r, t, b) {
    const c = f.crop, W = f.w / c.w, H = f.h / c.h;
    if (k === 'e') r = Math.min(r, l + W * (1 - c.x));
    if (k === 'w') l = Math.max(l, r - W * (c.x + c.w));
    if (k === 's') b = Math.min(b, t + H * (1 - c.y));
    if (k === 'n') t = Math.max(t, b - H * (c.y + c.h));
    const w = (r - l) / W, hh = (b - t) / H;
    o.crop = { x: k === 'w' ? c.x + c.w - w : c.x, y: k === 'n' ? c.y + c.h - hh : c.y, w, h: hh };
    return [l, r, t, b];
  }

  function turn(x, y, dx, dy, e) {
    const { o, from: f } = gesture;
    let a = Math.atan2(y - f.y - f.h / 2, x - f.x - f.w / 2) / RAD - 90;
    const near = Math.round(a / 45) * 45;
    if (e.shiftKey) a = Math.round(a / 15) * 15; else if (Math.abs(a - near) < 4) a = near;
    o.r = ((a % 360) + 360) % 360;
    gesture.angle = o.r;
  }

  function sweep(x, y) {
    marquee = { page: gesture.page, x: Math.min(x, gesture.sx), y: Math.min(y, gesture.sy), w: Math.abs(x - gesture.sx), h: Math.abs(y - gesture.sy) };
    const inside = gesture.page.objects.filter((o) => { const b = bounds(o); return b.x < marquee.x + marquee.w && b.x + b.w > marquee.x && b.y < marquee.y + marquee.h && b.y + b.h > marquee.y; });
    sel = new Set([...gesture.keep, ...inside.map((o) => o.id)]);
  }

  function ink(x, y) {
    const p = gesture.pts, n = p.length;
    if (Math.hypot(x - p[n - 2], y - p[n - 1]) * zoom < 2) return;
    p.push(x, y);
    // Le trait en cours est dessiné par-dessus la page, sans tout recalculer.
    const v = viewOf(gesture.page), ctx = v.canvas.getContext('2d'), k = v.canvas.width / v.size.w;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.lineWidth = pref('pen', 0.7) * k;
    ctx.lineCap = ctx.lineJoin = 'round';
    ctx.strokeStyle = '#000';
    trace(ctx, p.slice(-6), k, k);
  }

  function endPen() {
    const { pts, page: p } = gesture;
    const xs = pts.filter((_, i) => i % 2 === 0), ys = pts.filter((_, i) => i % 2), width = pref('pen', 0.7), m = width / 2;
    const last = p.objects.at(-1);
    let box = { x: Math.min(...xs) - m, y: Math.min(...ys) - m };
    box.w = Math.max(...xs) + m - box.x; box.h = Math.max(...ys) + m - box.y;
    const to = (s, from, b) => s.map((v, i) => (i % 2 ? (v * from.h + from.y - b.y) / b.h : (v * from.w + from.x - b.x) / b.w));
    const unit = { x: 0, y: 0, w: 1, h: 1 };
    // Les traits d'un même dessin forment un seul objet.
    if (last && last.id === penObject && !last.r && last.stroke === width) {
      const b = union([last, { ...box, r: 0 }]);
      last.strokes = [...last.strokes.map((s) => to(s, last, b)), to(pts, unit, b)];
      Object.assign(last, b);
    } else {
      const o = make('draw', { ...box, stroke: width, strokes: [to(pts, unit, box)] });
      p.objects.push(o);
      penObject = o.id;
    }
  }
  let penObject = null;

  const finish = (e) => {
    if (!gesture) return;
    const g = gesture;
    if (g.kind === 'pen') endPen();
    if (g.kind === 'move' && g.moved) {
      // Déposé sur une autre page : les objets y sont transférés.
      const at = locate(e);
      const box = at && viewOf(at.p).el.getBoundingClientRect();
      if (at && at.p !== g.page && e.clientX > box.left && e.clientX < box.right) {
        const a = viewOf(g.page).el.getBoundingClientRect();
        const moved = selected();
        g.page.objects = g.page.objects.filter((o) => !sel.has(o.id));
        moved.forEach((o) => { o.x += (a.left - box.left) / zoom; o.y += (a.top - box.top) / zoom; at.p.objects.push(o); });
        current = at.index;
      }
    }
    gesture = null; live = null; guides = []; marquee = null;
    if (g.kind !== 'marquee' && (g.moved || g.kind === 'pen')) store.commit(g.before);
    overlay();
    panel.update(true);
    if (g.again && !g.moved) enter(g.again, g.sx, g.sy);
  };
  stage.addEventListener('pointerup', finish);
  stage.addEventListener('pointercancel', finish);
  stage.addEventListener('pointerleave', () => { if (!gesture && hover) { hover = null; overlay(); } });

  /** Second clic sur un objet déjà choisi : on entre dedans. */
  function enter(o, x, y) {
    if (o.type === 'text') startEdit(o);
    if (o.type === 'code') side.querySelector('input, textarea')?.focus();
    if (o.type !== 'table') return;
    const [lx, ly] = spin(x - o.x - o.w / 2, y - o.y - o.h / 2, -o.r);
    let r = o.rows - 1;
    while (r > 0 && rowBox(o, r).y > ly + o.h / 2) r--;
    startEdit(o, [r, Math.max(0, Math.min(o.cols - 1, Math.floor(((lx + o.w / 2) / o.w) * o.cols)))]);
  }

  stage.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const at = locate(e), o = at && hit(at.p, at.x, at.y);
    if (!o) return;
    if (!sel.has(o.id)) select([o.id]);
    menu(null, [
      [tr('Dupliquer'), duplicate, { icon: 'copy' }],
      [tr('Premier plan'), () => order(1), { icon: 'front' }],
      [tr('Arrière-plan'), () => order(-1), { icon: 'behind' }],
      null,
      [tr('Supprimer'), remove, { icon: 'trash', danger: true }],
    ], { at: { x: e.clientX, y: e.clientY } });
  });

  /* ---------- Saisie de texte ---------- */

  function startEdit(o, cell = null, before = store.snap()) {
    if (edit) endEdit();
    setPen(false);
    const area = h('textarea.typing', { spellcheck: 'false', 'aria-label': tr('Texte'), placeholder: cell ? '' : tr('Texte') });
    area.value = cell ? o.cells[cell[0]]?.[cell[1]] ?? '' : o.text;
    edit = { id: o.id, cell, area, before };
    sel = new Set([o.id]);
    viewOf(doc.pages[pageOf(o.id)]).el.append(area);
    if (!cell) fix(o);
    area.addEventListener('input', () => {
      if (cell) {
        while (o.cells.length <= cell[0]) o.cells.push([]);
        while (o.cells[cell[0]].length <= cell[1]) o.cells[cell[0]].push('');
        o.cells[cell[0]][cell[1]] = area.value;
      } else { o.text = area.value; fix(o); }
      store.touch();
    });
    area.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') { e.preventDefault(); endEdit(); }
      if (e.key === 'Tab' && cell) {
        e.preventDefault();
        const n = cell[0] * o.cols + cell[1] + (e.shiftKey ? -1 : 1);
        endEdit();
        if (n >= 0 && n < o.rows * o.cols) startEdit(o, [Math.floor(n / o.cols), n % o.cols]);
      }
    });
    placeEditor();
    area.focus();
    area.select();
    overlay(); panel.update(true); refresh();
  }

  /** Superpose le champ de saisie au texte dessiné, au pixel près. */
  function placeEditor() {
    const o = edit && find(edit.id);
    if (!o) { edit?.area.remove(); edit = null; return; }
    const t = edit.cell ? cellText(o, ...edit.cell) : o, k = zoom / DOTS, box = textBox(t);
    let { x, y, w } = o, hh = o.h;
    if (edit.cell) {
      const [r, c] = edit.cell;
      x += (c * o.w) / o.cols + 1.5; y += cellTop(o, r, c); w = t.w; hh = textHeight(t);
    }
    Object.assign(edit.area.style, {
      left: `${x * zoom}px`, top: `${y * zoom}px`, width: `${w * zoom}px`, height: `${hh * zoom + 1}px`,
      font: fontCss(t, box.px * k), lineHeight: `${box.px * k * t.lh}px`, textAlign: t.align,
      padding: `${box.pad * k}px ${box.pad * k}px 0 ${(box.pad + box.indent) * k}px`,
      color: t.invert || t.white ? '#fff' : '#000', caretColor: t.invert || t.white ? '#fff' : '', textDecoration: t.underline ? 'underline' : '',
      transform: o.r ? `rotate(${o.r}deg)` : '',
      transformOrigin: `${(o.x + o.w / 2 - x) * zoom}px ${(o.y + o.h / 2 - y) * zoom}px`,
    });
  }

  function endEdit() {
    if (!edit) return;
    const { id, area, before, cell } = edit, o = find(id);
    edit = null;
    area.remove();
    if (o && !cell) fix(o);
    if (o && !cell && !o.text.trim()) { pageAt(id).objects = pageAt(id).objects.filter((x) => x !== o); sel.clear(); }
    store.commit(before);
    panel.update(true);
  }
  const pageAt = (id) => doc.pages[pageOf(id)];

  /* ---------- Ajouts ---------- */

  /** Ce qu'on voit d'un coup d'œil : la page, ou le début d'un long papier. */
  function room() {
    const long = Math.min(doc.h || doc.w * 1.414, doc.w * 1.7);
    return doc.landscape ? { w: long, h: doc.w } : { w: doc.w, h: long };
  }
  /** Un nouvel objet tient dans la page ; un texte peut continuer vers le bas. */
  function shrink(o) {
    const s = room(), k = Math.min(1, (s.w * 0.9) / o.w, o.type === 'text' ? 1 : (s.h * 0.9) / o.h);
    if (k < 1) scale(o, k);
    if (o.type === 'table') o.size = Math.max(8, o.size);
    fix(o);
  }
  /** Garde un objet redimensionné dans la page. */
  function contain(o) {
    const s = openSize(doc), k = Math.min(1, (s.w * 0.9) / o.w, (s.h * 0.9) / o.h);
    o.w *= k; o.h *= k;
    o.x = Math.max(0, Math.min(o.x, s.w - o.w)); o.y = Math.max(0, Math.min(o.y, s.h - o.h));
  }
  function middle() {
    const v = viewOf(page()), r = v.el.getBoundingClientRect(), s = stage.getBoundingClientRect();
    const mid = (a, b, c, d) => (Math.max(a, c) + Math.min(b, d)) / 2;
    return { x: (mid(r.left, r.right, s.left, s.right) - r.left) / zoom, y: Math.max(Math.min(20, r.height / zoom / 2), (mid(r.top, r.bottom, s.top, s.bottom) - r.top) / zoom) };
  }
  /** Un nouvel objet se pose là où l'on regarde ou, sur un rouleau, à la suite. Il reste dans la page. */
  function settle(o, at) {
    const list = page().objects, s = openSize(doc);
    if (!at && !doc.h) {
      const gap = Math.min(10, doc.w / 12), u = list.length && union(list);
      const next = u ? Math.max(0, doc.landscape ? u.x + u.w : u.y + u.h) + gap / 2 : gap;
      [o.x, o.y] = doc.landscape ? [next, (doc.w - o.h) / 2] : [(doc.w - o.w) / 2, next];
      return;
    }
    at ??= middle();
    o.x = at.x - o.w / 2; o.y = at.y - o.h / 2;
    while (list.some((p) => Math.abs(p.x - o.x) < 1 && Math.abs(p.y - o.y) < 1)) { o.x += 5; o.y += 5; }
    o.x = Math.max(0, Math.min(o.x, s.w - o.w)); o.y = Math.max(0, Math.min(o.y, s.h - o.h));
  }
  /** Fait défiler jusqu'à un objet posé hors de la vue. */
  function follow(o) {
    const v = viewOf(page()).el.getBoundingClientRect(), s = stage.getBoundingClientRect();
    stage.scrollTop += Math.max(0, v.top + (o.y + o.h) * zoom + 40 - s.bottom);
    stage.scrollLeft += Math.max(0, v.left + (o.x + o.w) * zoom + 40 - s.right);
  }
  function insert(o, at) {
    setPen(false);
    shrink(o);
    settle(o, at);
    store.change(() => page().objects.push(o));
    select([o.id]);
    follow(o);
    return o;
  }
  function insertText() {
    if (edit) endEdit();
    const before = store.snap(), o = make('text', { w: 120, size: 24, ...pref('text', {}) });
    shrink(o);
    settle(o);
    page().objects.push(o);
    sync();
    follow(o);
    startEdit(o, null, before);
  }

  async function pick(use = null) {
    const items = await post(`/api/pick?${laid(doc)}`).catch((e) => { toast(explain(e)); return []; });
    if (use) return items[0] && use(items[0]);
    await add(items);
  }
  async function replaceImage(item) {
    if (!item.image) return toast(explain('unreadable'));
    const img = await prepare(item.image).catch(() => null);
    if (!img) return toast(explain('unreadable'));
    change((o) => { Object.assign(o, img, { crop: { x: 0, y: 0, w: 1, h: 1 }, h: (o.w * img.nh) / img.nw }); });
  }

  async function add(items, at) {
    for (const item of items) {
      if (item.error) { toast(explain(item.error)); continue; }
      if (item.rows) { attach(item); continue; }
      if (item.pages) {
        const blank = doc.pages.length === 1 && !doc.pages[0].objects.length;
        store.change((d) => {
          const pages = item.pages.map((p) => newPage([sheetImage(d, p, blank && item.pages[0])]));
          d.pages = blank ? pages : [...d.pages, ...pages];
          if (blank && d.name === tr('Sans titre')) d.name = item.name;
        });
        if (blank) { command('zoom-fit'); stage.scrollTop = 0; }
        continue;
      }
      const img = await prepare(item.image).catch(() => null);
      if (!img) { toast(explain('unreadable')); continue; }
      const s = room(), fit = Math.min((s.w * 0.6) / img.nw, Math.min(120, s.h * 0.8) / img.nh);
      insert(make('image', { ...img, w: img.nw * fit, h: img.nh * fit }), at);
    }
  }

  /* ---------- Série ---------- */

  function goTo(i) {
    if (edit) endEdit();
    store.at = i;
    follows();
    sync(); panel.update();
  }
  /** Garde une ligne valable et des hauteurs de texte justes pour elle. */
  function follows() {
    store.at = Math.max(0, Math.min(store.at, records(doc.data).length - 1));
    for (const p of doc.pages) for (const o of p.objects) if (o.type === 'text' && hasToken(o)) fix(o);
  }
  async function openTable() {
    const item = await post('/api/table').catch((e) => ({ error: e.message }));
    if (item.error || item.rows) await add([item]);
  }
  function attach(item) {
    const blank = !doc.data && doc.pages.length === 1 && !doc.pages[0].objects.length;
    store.at = 0;
    store.change((d) => {
      d.data = series(item);
      if (!blank) return;
      if (d.name === tr('Sans titre')) d.name = item.name;
      compose();
    });
    if (blank) command('zoom-fit');
    select([]);
    if (item.more) toast(tr('Seules les 2 000 premières lignes sont gardées.'));
  }
  /** La page se remplit d'elle-même : il ne reste qu'à arranger. */
  function compose() {
    doc.pages[0].objects = [];
    columns(doc.data).slice(0, 4).forEach(line);
    composed = gist();
  }
  let composed = null;
  /** Tout sauf la hauteur des textes, qui change d'une ligne à l'autre. */
  const gist = () => JSON.stringify(doc.pages, (k, v) => (k === 'h' ? undefined : v));
  /** Tant qu'on n'y a pas touché, cette mise en page est refaite pour un autre papier au lieu d'être réduite. */
  function recompose(paper, group) {
    if (!composed || !doc.data || gist() !== composed) return false;
    store.change((d) => { Object.assign(d, paper); compose(); }, group);
    command('zoom-fit');
    return true;
  }
  /** Pose une colonne sous ce qui est déjà dans la page. */
  function line(title) {
    const s = room(), list = page().objects, u = list.length && union(list);
    const o = make('text', { ...pref('text', {}), text: `{${title}}`, fit: true, align: 'center', w: Math.min(160, s.w * 0.9), size: Math.min(28, Math.round(s.h * 0.39)) });
    fix(o);
    o.x = (s.w - o.w) / 2;
    o.y = u ? u.y + u.h : Math.min(10, s.h / 12);
    if (doc.h && o.y + o.h > s.h) settle(o);
    list.push(o);
    return o;
  }
  function column(title) { let o; store.change(() => { o = line(title); }); follow(o); }
  /** Écrit une colonne ou une date là où l'on tape, sinon à la fin du texte choisi. */
  function cite(token) {
    const field = edit?.area ?? (/^(INPUT|TEXTAREA)$/.test(document.activeElement?.tagName) && side.contains(document.activeElement) ? document.activeElement : null);
    if (field?.classList.contains('typing') || field?.classList.contains('input')) { field.focus(); return document.execCommand('insertText', false, token); }
    const text = selected()[0]?.type === 'text';
    change((o) => {
      if (o.type === 'text') o.text += (o.text && !/\s$/.test(o.text) ? ' ' : '') + token;
      if (o.type === 'code') o[o.kind === 'wifi' ? 'ssid' : 'value'] = token;
    });
    if (!text) panel.update(true);
  }
  function retitleTable(head) { store.change((d) => retitle(d, { ...d.data, id: uid(), head })); }
  function closeTable() { store.change((d) => { delete d.data; }); }

  /* ---------- Actions ---------- */

  function remove() {
    if (!sel.size) return;
    store.change((d) => d.pages.forEach((p) => { p.objects = p.objects.filter((o) => !sel.has(o.id)); }));
    select([]);
  }
  function put(objects, shift) {
    const copies = objects.map((o) => ({ ...structuredClone(o), id: uid(), x: o.x + shift, y: o.y + shift }));
    store.change(() => page().objects.push(...copies));
    select(copies.map((o) => o.id));
  }
  function duplicate() { if (sel.size) put(selected(), 5); }
  function order(dir) {
    store.change((d) => d.pages.forEach((p) => {
      const on = p.objects.filter((o) => sel.has(o.id)), off = p.objects.filter((o) => !sel.has(o.id));
      p.objects = dir > 0 ? [...off, ...on] : [...on, ...off];
    }));
  }
  function align(how) {
    const list = selected();
    const s = pageSize(doc, page()), all = list.length > 1 ? union(list) : { x: 0, y: 0, ...s };
    store.change(() => list.forEach((o) => {
      const b = bounds(o);
      if (how === 'L') o.x += all.x - b.x;
      if (how === 'C') o.x += all.x + all.w / 2 - b.x - b.w / 2;
      if (how === 'R') o.x += all.x + all.w - b.x - b.w;
      if (how === 'T') o.y += all.y - b.y;
      if (how === 'M') o.y += all.y + all.h / 2 - b.y - b.h / 2;
      if (how === 'B') o.y += all.y + all.h - b.y - b.h;
    }));
  }

  function setPen(on) {
    if (pen === on) return;
    pen = on;
    penObject = null;
    penTool.setAttribute('aria-pressed', String(on));
    stage.classList.toggle('pen', on);
    if (on) {
      if (edit) endEdit();
      select([]);
      const sizes = [0.35, 0.7, 1.4, 2.8];
      const dots = h('div.pens', {}, sizes.map((s) => {
        const b = h('button', { type: 'button', 'aria-label': tr('Trait {size} mm', { size: String(s).replace('.', POINT) }), 'aria-pressed': String(pref('pen', 0.7) === s) }, h('i', { style: { width: `${4 + s * 6}px`, height: `${4 + s * 6}px` } }));
        b.addEventListener('click', () => { setPref('pen', s); [...dots.children].forEach((c) => c.setAttribute('aria-pressed', String(c === b))); });
        return b;
      }));
      stage.parentElement.append(dots);
    } else stage.parentElement.querySelector('.pens')?.remove();
  }

  /* ---------- Zoom ---------- */

  function setZoom(z, cx, cy) {
    z = Math.min(18, Math.max(0.6, z));
    if (z === zoom) return;
    const s = stage.getBoundingClientRect();
    cx ??= s.left + s.width / 2; cy ??= s.top + s.height / 2;
    const v = [...views.values()].find((x) => x.el.getBoundingClientRect().bottom > cy) ?? viewOf(page());
    const a = v.el.getBoundingClientRect(), mx = (cx - a.left) / zoom, my = (cy - a.top) / zoom;
    zoom = z;
    sync();
    const b = v.el.getBoundingClientRect();
    stage.scrollLeft += b.left + mx * zoom - cx;
    stage.scrollTop += b.top + my * zoom - cy;
  }
  function fit() {
    const s = room();
    fitted = true;
    const z = Math.min(8, (stage.clientHeight - 64) / s.h, (stage.clientWidth - 130) / s.w);
    if (z > 0) { zoom = Math.max(0.6, z); sync(); }
  }
  const zoomBy = (k, x, y) => { fitted = false; setZoom(zoom * k, x, y); };
  stage.addEventListener('wheel', (e) => {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    zoomBy(Math.exp(-e.deltaY * 0.01), e.clientX, e.clientY);
  }, { passive: false });
  let pinch = 1;
  stage.addEventListener('gesturestart', (e) => { e.preventDefault(); pinch = 1; });
  stage.addEventListener('gesturechange', (e) => { e.preventDefault(); zoomBy(e.scale / pinch, e.clientX, e.clientY); pinch = e.scale; });
  const resized = new ResizeObserver(() => fitted && fit());
  resized.observe(stage);
  stage.addEventListener('scroll', () => {
    const mid = stage.getBoundingClientRect().top + stage.clientHeight / 2;
    const i = doc.pages.findIndex((p) => viewOf(p)?.el.getBoundingClientRect().bottom > mid);
    if (i >= 0 && !sel.size && i !== current) { current = i; panel.update(); }
  }, { passive: true });

  /* ---------- Commandes et clavier ---------- */

  /** Annuler peut changer de papier : la page reste entière à l'écran si elle l'était. */
  function restored() { if (fitted) fit(); panel.update(true); }
  const COMMANDS = {
    undo: () => (edit ? document.execCommand('undo') : store.undo() && restored()),
    redo: () => (edit ? document.execCommand('redo') : store.redo() && restored()),
    duplicate,
    all: () => (edit ? edit.area.select() : select(page().objects.map((o) => o.id))),
    'zoom-in': () => zoomBy(1.25),
    'zoom-out': () => zoomBy(0.8),
    'zoom-fit': fit,
    open: () => pick(),
    print: () => { endEdit(); onPrint(); },
  };
  function command(c) { if (!COMMANDS[c]) return false; COMMANDS[c](); return true; }

  const typing = () => /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName);
  function onKey(e) {
    if (typing() || document.querySelector('.modal')) return;
    const step = e.shiftKey ? 5 : 1, dir = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    if (dir && sel.size) { e.preventDefault(); change((o) => { o.x += dir[0]; o.y += dir[1]; }, 'nudge'); }
    if (e.key === 'Backspace' || e.key === 'Delete') { e.preventDefault(); remove(); }
    if (e.key === 'Escape') { if (pen) setPen(false); else select([]); }
    if (e.key === 'Enter' && sel.size === 1 && selected()[0].type === 'text') { e.preventDefault(); startEdit(selected()[0]); }
  }
  function onCopy(e) {
    if (typing() || !sel.size) return;
    e.preventDefault();
    clipboard = structuredClone(selected());
    e.clipboardData.setData('text/plain', clipboard.map((o) => (o.type === 'text' ? o.text : codeText(o) ?? '')).filter(Boolean).join('\n') || 'Fichero');
    clipboard.text = e.clipboardData.getData('text/plain');
    if (e.type === 'cut') remove();
  }
  async function onPaste(e) {
    if (typing()) return;
    e.preventDefault();
    const files = [...e.clipboardData.files], text = e.clipboardData.getData('text/plain');
    if (files.length) return add(await upload(files, doc));
    if (clipboard && text === clipboard.text) return put(clipboard, 5);
    if (text.trim()) insert(make('text', { w: 150, size: 14, text: text.replace(/\r\n?/g, '\n').trim() }));
  }
  // Sans texte sélectionné, WebKit n'active Copier et Coller que si on le lui demande.
  const enable = (e) => { if (!typing()) e.preventDefault(); };
  const events = { keydown: onKey, copy: onCopy, cut: onCopy, paste: onPaste, beforecopy: enable, beforecut: enable, beforepaste: enable };
  for (const [k, f] of Object.entries(events)) document.addEventListener(k, f);

  const off = store.on(() => { follows(); sync(); panel.update(); });
  follows();
  sync();
  fit();
  panel.update(true);

  return {
    store,
    command,
    add,
    drop: (e, items) => { const at = locate(e); if (at) current = at.index; return add(items, at && { x: at.x, y: at.y }); },
    get page() { return current; },
    flush: () => { endEdit(); return store.save(); },
    close() {
      endEdit();
      off();
      resized.disconnect(); seen.disconnect();
      for (const [k, f] of Object.entries(events)) document.removeEventListener(k, f);
      whenReady(() => {});
      closePopover();
      return store.save();
    },
  };
}

/* ---------- Fichiers ---------- */

/** Papier sur lequel mettre en page un texte importé ; sans document ouvert, celui des réglages. */
const laid = (doc) => { const s = doc && openSize(doc); return !s ? '' : doc.h ? `w=${s.w}&h=${s.h}` : `w=${doc.w}&h=0`; };
export const upload = (files, doc) => Promise.all([...files].map((f) =>
  post(`/api/import?name=${encodeURIComponent(f.name)}&${laid(doc)}`, f).catch((e) => ({ error: e.message }))));

/** Image prête à poser ; les très grandes photos sont ramenées à une taille utile. */
export async function prepare(asset) {
  const img = new Image();
  img.src = `/asset/${asset}`;
  await img.decode();
  let nw = img.naturalWidth || 1000, nh = img.naturalHeight || 1000;
  const max = 2600, k = max / Math.max(nw, nh);
  if (k < 1) {
    nw = Math.round(nw * k); nh = Math.round(nh * k);
    const cv = Object.assign(document.createElement('canvas'), { width: nw, height: nh });
    const ctx = cv.getContext('2d');
    ctx.imageSmoothingQuality = 'high';
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, nw, nh);
    ctx.drawImage(img, 0, 0, nw, nh);
    const blob = await new Promise((ok) => cv.toBlob(ok, 'image/jpeg', 0.92));
    asset = (await post('/api/asset', blob)).asset;
  }
  return { asset, nw, nh };
}

/** Page de PDF posée à sa taille exacte ; `first` fixe l'orientation d'un document neuf. */
export function sheetImage(doc, p, first) {
  if (first && doc.h && doc.w !== doc.h) doc.landscape = first.w > first.h !== doc.w > doc.h;
  const s = openSize(doc), [across, along] = doc.landscape ? [p.h, p.w] : [p.w, p.h];
  // Sur un rouleau, une page trop large se couche ; sur une feuille, elle prend le sens du papier.
  const turned = doc.h ? s.w !== s.h && p.w > p.h !== s.w > s.h : across > along && across > doc.w;
  const [bw, bh] = turned ? [s.h, s.w] : [s.w, s.h];
  // Une page déjà au format n'est pas redimensionnée : ses points tombent pile sur ceux de la tête.
  const k = Math.min(1, (bw + 0.5) / p.w, (bh + 0.5) / p.h);
  const w = Math.round(p.w * DOTS) / DOTS * k, hh = Math.round(p.h * DOTS) / DOTS * k;
  const [vw, vh] = turned ? [hh, w] : [w, hh], cx = (s.w === Infinity ? vw : s.w) / 2, cy = (s.h === Infinity ? vh : s.h) / 2;
  return make('image', { asset: p.asset, nw: p.w * DOTS, nh: p.h * DOTS, w, h: hh, x: cx - w / 2, y: cy - hh / 2, r: turned ? 90 : 0 });
}
