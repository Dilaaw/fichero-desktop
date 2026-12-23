// Dessin d'une page. Le même code sert à l'écran, aux vignettes et à l'impression.
import { post } from './api.js';
import { PT, pageSize, wifi } from './model.js';
import { SANS } from './platform.js';
import { DOTS, auto, diffuse, threshold, toGray, toneCurve } from './raster.js';
import { each, filler, hasToken } from './series.js';

const canvas = (w, h) => Object.assign(document.createElement('canvas'), { width: Math.max(1, w), height: Math.max(1, h) });
const measure = canvas(1, 1).getContext('2d');

/** Appelé quand une image ou un code devient disponible. */
let onReady = () => {};
export const whenReady = (f) => { onReady = f; };

/* ---------- Texte ---------- */

const FALLBACK = `"${SANS}", sans-serif`;
export const fontCss = (o, px) => `${o.italic ? 'italic ' : ''}${o.bold ? 700 : 400} ${px}px "${o.font}", ${FALLBACK}`;

/** Page telle qu'elle sort : les mots entre accolades sont remplacés, les textes prennent leur vraie hauteur. */
export function fill(doc, page, context) {
  if (!page.objects.some(hasToken)) return page;
  const put = filler(doc, context);
  return { ...page, objects: page.objects.map((o) => (o.id === context?.raw ? { ...o, fit: false } : filled(o, put))) };
}
/** Page prête à sortir. Sur une bannière sans longueur fixée, le papier s'arrête après le texte, pas après son cadre. */
export function ready(doc, page, context) {
  page = fill(doc, page, context);
  if (!doc.landscape || doc.h) return page;
  return { ...page, objects: page.objects.map((o) => (o.type === 'text' && !o.r && o.align === 'left' && !o.invert ? { ...o, w: Math.min(o.w, textWidth(o) + 1) } : o)) };
}
export function filled(o, put) {
  if (!hasToken(o)) return o;
  const x = each({ ...o }, put);
  if (x.type === 'text') x.h = textHeight(x);
  if (x.kind === 'ean') x.value = x.value.replace(/\s/g, '');
  return x;
}

/** Marges internes d'un bloc de texte, en points d'impression. */
export function textBox(o) {
  const px = o.size * PT * DOTS;
  const pad = o.invert ? px * 0.35 : 0;
  return { px, pad, indent: o.list && o.list !== 'none' ? px * 1.55 : 0 };
}

function wrap(line, max) {
  if (measure.measureText(line).width <= max) return [line];
  const out = [];
  let cur = '';
  // Une espace insécable retient le mot suivant.
  for (const word of line.split(/(?<=[ \t-])/)) {
    if (cur && measure.measureText((cur + word).trimEnd()).width > max) { out.push(cur); cur = ''; }
    cur += word;
    // Un mot plus long que la ligne est coupé.
    while (cur.length > 1 && measure.measureText(cur.trimEnd()).width > max) {
      let n = cur.length - 1;
      while (n > 1 && measure.measureText(cur.slice(0, n)).width > max) n--;
      out.push(cur.slice(0, n));
      cur = cur.slice(n);
    }
  }
  out.push(cur);
  return out;
}

/** Mise en lignes en points d'impression : le résultat ne dépend pas du zoom. */
export function layout(o) {
  const paragraphs = o.text.split('\n');
  let { px, pad, indent } = textBox(o);
  measure.font = fontCss(o, px);
  if (o.fit) {
    // Chaque paragraphe tient sur une ligne, sans descendre sous 4 points.
    const need = Math.max(...paragraphs.map((p) => measure.measureText(p).width)) * 1.005 + indent + 2 * pad, k = Math.max(4 / o.size, (o.w * DOTS) / need);
    if (k < 1) ({ px, pad, indent } = textBox({ ...o, size: o.size * k }));
    measure.font = fontCss(o, px);
  }
  const m = measure.measureText('Hg');
  const step = px * o.lh;
  const rise = (step + m.fontBoundingBoxAscent - m.fontBoundingBoxDescent) / 2;
  const max = Math.max(px, o.w * DOTS - indent - 2 * pad);
  const lines = [];
  paragraphs.forEach((para, i) => {
    wrap(para, max).forEach((text, j) => {
      lines.push({ text: text.trimEnd(), mark: j === 0 ? i + 1 : 0, y: pad + lines.length * step + rise });
    });
  });
  return { lines, px, pad, indent, max, height: lines.length * step + 2 * pad };
}
export const textHeight = (o) => layout(o).height / DOTS;
/** Largeur de la plus longue ligne. */
function textWidth(o) {
  const l = layout(o);
  return (Math.max(...l.lines.map((x) => measure.measureText(x.text).width)) + l.indent + 2 * l.pad) / DOTS;
}

function drawText(ctx, o, { editing } = {}) {
  const l = layout(o);
  if (o.invert) { ctx.fillStyle = '#000'; ctx.fillRect(0, 0, o.w * DOTS, l.height); }
  ctx.fillStyle = ctx.strokeStyle = o.invert || o.white ? '#fff' : '#000';
  ctx.font = fontCss(o, l.px);
  ctx.textBaseline = 'alphabetic';
  for (const line of l.lines) {
    if (line.mark && l.indent) mark(ctx, o, l, line);
    if (editing) continue;
    const w = ctx.measureText(line.text).width;
    const free = l.max - w;
    const x = l.pad + l.indent + (o.align === 'center' ? free / 2 : o.align === 'right' ? free : 0);
    ctx.fillText(line.text, x, line.y);
    if (o.underline && line.text) ctx.fillRect(x, line.y + l.px * 0.12, w, Math.max(1, l.px * 0.06));
  }
}

function mark(ctx, o, l, line) {
  const x = l.pad, s = l.px * 0.78;
  if (o.list === 'number') return ctx.fillText(`${line.mark}.`, x, line.y);
  if (o.list === 'bullet') {
    ctx.beginPath();
    ctx.arc(x + l.px * 0.45, line.y - l.px * 0.33, l.px * 0.13, 0, 7);
    return ctx.fill();
  }
  ctx.lineWidth = Math.max(2, l.px * 0.055);
  ctx.beginPath();
  ctx.roundRect(x + ctx.lineWidth / 2, line.y - s * 0.94, s, s, s * 0.16);
  ctx.stroke();
}

/* ---------- Images ---------- */

const sources = new Map();
/** Image source en niveaux de gris, chargée une fois. */
function source(asset) {
  let s = sources.get(asset);
  if (!s) {
    s = { img: null, used: 0 };
    sources.set(asset, s);
    const img = new Image();
    img.onload = () => { s.img = img; onReady(); };
    img.onerror = () => { s.failed = true; onReady(); };
    img.src = `/asset/${asset}`;
    // Les longs documents ne gardent que leurs dernières images décodées.
    if (sources.size > 24) {
      const oldest = [...sources].filter(([, v]) => v.img).sort((a, b) => a[1].used - b[1].used)[0];
      if (oldest) sources.delete(oldest[0]);
    }
  }
  s.used = performance.now();
  return s;
}
export async function loadImages(page) {
  await Promise.all(page.objects.filter((o) => o.type === 'image').map((o) => new Promise((ok) => {
    const s = source(o.asset);
    if (s.img || s.failed) return ok();
    const t = setInterval(() => { if (s.img || s.failed) { clearInterval(t); ok(); } }, 15);
  })));
}

const layers = new Map();
/** Image tramée à la résolution de la tête, rotation comprise : jamais rééchantillonnée ensuite. */
function layer(o, img) {
  const key = JSON.stringify([o.asset, o.w, o.h, o.r, o.mode, o.light, o.contrast, o.invert, o.crop]);
  const hit = layers.get(key);
  if (hit) { layers.delete(key); layers.set(key, hit); return hit; }
  const a = (o.r * Math.PI) / 180, c = Math.abs(Math.cos(a)), s = Math.abs(Math.sin(a));
  const iw = Math.round(o.w * DOTS), ih = Math.round(o.h * DOTS);
  const w = Math.min(4000, Math.ceil(iw * c + ih * s - 1e-6)), h = Math.min(6000, Math.ceil(iw * s + ih * c - 1e-6));
  const cv = canvas(w, h), ctx = cv.getContext('2d', { willReadFrequently: true });
  ctx.imageSmoothingQuality = 'high';
  if (o.r) { ctx.translate(w / 2, h / 2); ctx.rotate(a); ctx.translate(-iw / 2, -ih / 2); }
  drawCrop(ctx, img, o, iw, ih);
  const data = ctx.getImageData(0, 0, w, h);
  // Le papier thermique fonce les demi-teintes : on les éclaircit d'avance.
  const curve = toneCurve({ ...o, gamma: o.mode === 'line' ? 1 : 0.82 });
  const gray = toGray(data.data, curve);
  const dots = o.mode === 'photo' ? diffuse(gray, w, h) : o.mode === 'line' ? threshold(gray) : auto(gray, w, h);
  const px = new Uint32Array(data.data.buffer);
  for (let i = 0; i < px.length; i++) px[i] = data.data[i * 4 + 3] < 128 ? 0 : dots[i] ? 0xff000000 : 0xffffffff;
  ctx.putImageData(data, 0, 0);
  layers.set(key, cv);
  let area = 0;
  for (const [k, v] of [...layers].reverse()) {
    area += v.width * v.height;
    if (area > 48e6 && k !== key) layers.delete(k);
  }
  return cv;
}

function drawCrop(ctx, img, o, w, h) {
  const W = img.naturalWidth || o.nw, H = img.naturalHeight || o.nh, c = o.crop;
  ctx.drawImage(img, c.x * W, c.y * H, c.w * W, c.h * H, 0, 0, w, h);
}

/* ---------- Codes ---------- */

const codes = new Map();
export const codeText = (o) => (o.kind === 'wifi' ? wifi(o) : o.value);
/** `undefined` : en cours, `null` : contenu impossible à encoder. */
export function code(o) {
  const text = codeText(o), kind = o.kind === 'wifi' ? 'qr' : o.kind;
  if (!text) return null;
  const key = `${kind}:${text}`;
  if (!codes.has(key)) {
    codes.set(key, undefined);
    post(`/api/code/${kind}`, text).then((m) => codes.set(key, m), () => codes.set(key, null)).then(() => onReady());
  }
  return codes.get(key);
}
export async function loadCodes(page) {
  for (const o of page.objects) {
    while (o.type === 'code' && code(o) === undefined) await new Promise((r) => setTimeout(r, 10));
  }
}

function drawCode(ctx, o) {
  const W = Math.round(o.w * DOTS), H = Math.round(o.h * DOTS), m = code(o);
  if (!m) return m === null ? hollow(ctx, W, H) : undefined;
  ctx.fillStyle = '#fff';
  ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = '#000';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.beginPath(); // un seul tracé : pas de joint visible entre modules à l'écran
  if (m.h === 1) {
    const text = o.label ? Math.min(Math.max(28, H * 0.1), H * 0.25) : 0;
    const unit = Math.max(1, Math.floor(W / m.w)), x0 = Math.floor((W - unit * m.w) / 2);
    for (let i = 0; i < m.w; i++) if (m.bits[i] === '1') ctx.rect(x0 + i * unit, 0, unit, H - (text ? text * 1.35 : 0));
    ctx.fill();
    if (text) { ctx.font = `${text}px ${FALLBACK}`; ctx.fillText(m.label, W / 2, H - text * 0.12); }
  } else {
    const notes = o.kind === 'wifi' && o.label ? [o.ssid, o.pass].filter(Boolean) : [];
    const size = Math.min(W, H / (1 + notes.length * 0.13));
    const unit = Math.max(1, Math.floor(size / m.w)), x0 = Math.floor((W - unit * m.w) / 2);
    for (let i = 0; i < m.bits.length; i++) {
      if (m.bits[i] === '1') ctx.rect(x0 + (i % m.w) * unit, Math.floor(i / m.w) * unit, unit, unit);
    }
    ctx.fill();
    notes.forEach((t, i) => {
      let px = size * 0.085;
      ctx.font = `${i ? 400 : 700} ${px}px ${FALLBACK}`;
      px = Math.min(px, (px * W) / ctx.measureText(t).width);
      ctx.font = `${i ? 400 : 700} ${px}px ${FALLBACK}`;
      ctx.fillText(t, W / 2, unit * m.w + size * 0.13 * (i + 0.95));
    });
  }
  ctx.textAlign = 'left';
}

/** Repère d'un objet encore vide ; absent de l'impression. */
function hollow(ctx, W, H) {
  if (ctx.printing) return;
  ctx.fillStyle = '#e9ebee';
  ctx.fillRect(0, 0, W, H);
}

/* ---------- Formes, dessin, tableau ---------- */

const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const tints = {};
function tint(ctx, percent) {
  if (percent >= 100) return '#000';
  tints[percent] ??= (() => {
    const c = canvas(4, 4), x = c.getContext('2d');
    BAYER.forEach((v, i) => { x.fillStyle = v < percent * 0.16 ? '#000' : '#fff'; x.fillRect(i % 4, i >> 2, 1, 1); });
    return c;
  })();
  return ctx.createPattern(tints[percent], 'repeat');
}

function drawShape(ctx, o) {
  const W = o.w * DOTS, H = o.h * DOTS, s = o.stroke * DOTS;
  ctx.lineWidth = s;
  ctx.strokeStyle = '#000';
  ctx.lineCap = o.dash ? 'butt' : 'round';
  ctx.setLineDash(o.dash ? [Math.max(12, s * 3), Math.max(8, s * 2)] : []);
  ctx.beginPath();
  if (o.shape === 'line' || o.shape === 'arrow') {
    const head = o.shape === 'arrow' ? Math.max(14, s * 3.2) : 0;
    ctx.moveTo(s / 2, H / 2);
    ctx.lineTo(W - s / 2 - head * 0.6, H / 2);
    ctx.stroke();
    ctx.setLineDash([]);
    if (head) {
      ctx.fillStyle = '#000';
      ctx.beginPath();
      ctx.moveTo(W, H / 2);
      ctx.lineTo(W - head, H / 2 - head * 0.55);
      ctx.lineTo(W - head, H / 2 + head * 0.55);
      ctx.fill();
    }
    return;
  }
  const i = s / 2, w = Math.max(1, W - s), h = Math.max(1, H - s);
  if (o.shape === 'ellipse') ctx.ellipse(W / 2, H / 2, w / 2, h / 2, 0, 0, 7);
  else ctx.roundRect(i, i, w, h, Math.min(o.radius * DOTS, w / 2, h / 2));
  if (o.fill) { ctx.fillStyle = tint(ctx, o.fill); ctx.fill(); }
  if (s) ctx.stroke();
  ctx.setLineDash([]);
}

function drawInk(ctx, o) {
  const W = o.w * DOTS, H = o.h * DOTS;
  ctx.lineWidth = o.stroke * DOTS;
  ctx.lineCap = ctx.lineJoin = 'round';
  ctx.strokeStyle = '#000';
  for (const s of o.strokes) trace(ctx, s, W, H);
}
export function trace(ctx, s, W, H) {
  ctx.beginPath();
  ctx.moveTo(s[0] * W, s[1] * H);
  if (s.length === 2) ctx.lineTo(s[0] * W + 0.01, s[1] * H);
  for (let i = 2; i < s.length; i += 2) {
    const x = s[i] * W, y = s[i + 1] * H;
    const last = i + 2 >= s.length;
    ctx.quadraticCurveTo(x, y, last ? x : (x + s[i + 2] * W) / 2, last ? y : (y + s[i + 3] * H) / 2);
  }
  ctx.stroke();
}

export const cellText = (o, r, c) => ({
  type: 'text', text: o.cells[r]?.[c] ?? '', font: o.font, size: o.size, bold: o.head && r === 0, italic: false,
  underline: false, align: o.align, lh: 1.25, list: 'none', invert: false, w: Math.max(4, o.w / o.cols - 3),
});
/** Position et hauteur d'une ligne : l'en-tête se limite à son texte, le reste est partagé. */
export function rowBox(o, r) {
  const even = o.h / o.rows;
  if (!o.head || o.rows === 1) return { y: r * even, h: even };
  const head = Math.min(even, o.size * PT * 1.25 + 4), rest = (o.h - head) / (o.rows - 1);
  return r === 0 ? { y: 0, h: head } : { y: head + (r - 1) * rest, h: rest };
}
/** Haut du texte d'une cellule, depuis le haut du tableau. */
export const cellTop = (o, r, c) => {
  const row = rowBox(o, r), free = row.h - textHeight(cellText(o, r, c));
  return row.y + (o.valign === 'top' && !(o.head && r === 0) ? 1.5 : Math.max(0.5, free / 2));
};

function drawTable(ctx, o, opts) {
  const cw = (o.w * DOTS) / o.cols, s = Math.max(1, Math.round(o.stroke * DOTS));
  for (let r = 0; r < o.rows; r++) for (let c = 0; c < o.cols; c++) {
    if (!o.cells[r]?.[c] || (opts.editing && opts.cell?.[0] === r && opts.cell?.[1] === c)) continue;
    ctx.save();
    const row = rowBox(o, r);
    ctx.beginPath(); ctx.rect(c * cw, row.y * DOTS, cw, row.h * DOTS); ctx.clip();
    ctx.translate(c * cw + 1.5 * DOTS, cellTop(o, r, c) * DOTS);
    drawText(ctx, cellText(o, r, c));
    ctx.restore();
  }
  if (!o.stroke) return;
  ctx.fillStyle = '#000';
  const W = Math.round(o.w * DOTS), H = Math.round(o.h * DOTS);
  for (let c = 0; c <= o.cols; c++) ctx.fillRect(Math.min(W - s, Math.round(c * cw)), 0, s, H);
  for (let r = 0; r <= o.rows; r++) ctx.fillRect(0, r === o.rows ? H - s : Math.round(rowBox(o, r).y * DOTS), W, o.head && r === 1 ? s * 2 : s);
}

/* ---------- Page ---------- */

function background(ctx, bg, W, H) {
  ctx.fillStyle = '#000';
  // La marge de 10 mm se resserre sur les petits papiers.
  const m = Math.round(Math.min(80, W / 12, H / 12)), step = bg === 'lines' ? 64 : 40;
  if (bg === 'lines') for (let y = Math.min(200, m + step); y <= H - m; y += step) ctx.fillRect(m, y, W - 2 * m, 1);
  if (bg === 'grid') {
    const nx = Math.floor((W - m) / step), ny = Math.floor((H - m) / step);
    const x0 = Math.floor((W - nx * step) / 2), y0 = Math.floor((H - ny * step) / 2);
    for (let i = 0; i <= nx; i++) ctx.fillRect(x0 + i * step, y0, 1, ny * step + 1);
    for (let i = 0; i <= ny; i++) ctx.fillRect(x0, y0 + i * step, nx * step + 1, 1);
  }
  if (bg === 'dots') for (let y = m; y <= H - m; y += step) for (let x = m; x <= W - m; x += step) ctx.fillRect(x - 1, y - 1, 3, 3);
}

/**
 * Dessine la page à `scale` pixels par millimètre.
 * live : identifiants en cours de geste (rendu rapide). editing/cell : texte en cours de saisie.
 */
export function drawPage(ctx, doc, page, scale, { live, editing, cell, printing = false } = {}) {
  const size = pageSize(doc, page), k = scale / DOTS;
  ctx.printing = printing;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = '#fff';
  ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  ctx.imageSmoothingEnabled = k !== 1;
  ctx.imageSmoothingQuality = 'medium'; // dans WebKit, « high » ne filtre pas une trame réduite
  ctx.setTransform(k, 0, 0, k, 0, 0);
  background(ctx, page.bg, size.w * DOTS, size.h * DOTS);
  for (const o of page.objects) {
    ctx.save();
    if (o.type === 'image') {
      const { img } = source(o.asset);
      if (img && !live?.has(o.id)) {
        const cv = layer(o, img);
        ctx.drawImage(cv, Math.round((o.x + o.w / 2) * DOTS - cv.width / 2), Math.round((o.y + o.h / 2) * DOTS - cv.height / 2));
      } else {
        place(ctx, o);
        if (img) drawCrop(ctx, img, o, o.w * DOTS, o.h * DOTS); else hollow(ctx, o.w * DOTS, o.h * DOTS);
      }
    } else {
      place(ctx, o);
      const opts = { editing: editing === o.id, cell };
      if (o.type === 'text') drawText(ctx, o, opts);
      else if (o.type === 'shape') drawShape(ctx, o);
      else if (o.type === 'draw') drawInk(ctx, o);
      else if (o.type === 'code') drawCode(ctx, o);
      else if (o.type === 'table') drawTable(ctx, o, opts);
    }
    ctx.restore();
  }
}
function place(ctx, o) {
  if (!o.r) return ctx.translate(Math.round(o.x * DOTS), Math.round(o.y * DOTS));
  ctx.translate((o.x + o.w / 2) * DOTS, (o.y + o.h / 2) * DOTS);
  ctx.rotate((o.r * Math.PI) / 180);
  ctx.translate((-o.w / 2) * DOTS, (-o.h / 2) * DOTS);
}

/** Page à la résolution demandée, images et codes prêts. `context` : ligne de la série, copie, heure. */
export async function renderPage(doc, page, scale = DOTS, context) {
  page = ready(doc, page, context);
  await Promise.all([loadImages(page), loadCodes(page)]);
  const size = pageSize(doc, page);
  const cv = canvas(Math.round(size.w * scale), Math.round(size.h * scale));
  drawPage(cv.getContext('2d', { willReadFrequently: true }), doc, page, scale, { printing: true });
  return cv;
}

export function thumbnail(doc, page, width) {
  const size = pageSize(doc, page), dpr = 2;
  page = fill(doc, page);
  const cv = canvas(Math.round(width * dpr), Math.round((Math.min(size.h, size.w * 1.5) / size.w) * width * dpr));
  const draw = () => drawPage(cv.getContext('2d'), doc, page, (width * dpr) / size.w);
  draw();
  Promise.all([loadImages(page), loadCodes(page)]).then(draw);
  return cv;
}
