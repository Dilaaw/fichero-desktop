// Choix du papier : un petit modèle en volume par type, aux proportions du format choisi.
import { tr } from './lang.js';
import { ease, grid, mix, smooth, solid } from './solid.js';
import { h } from './ui.js';

const NAMES = { sheet: tr('Feuille'), roll: tr('Rouleau'), tattoo: tr('Tatouage') };
const W = 192, H = 120, WHITE = [0.8, 0.81, 0.83], CARBON = [0.13, 0.05, 0.4];
const canvas = document.createElement('canvas');
let gl;

/** Feuille posée ; `lift` relève le coin du fond, `turn` la pivote sur la pile. */
const leaf = (w, l, y, lift, turn = 0) => grid(20, 28, (u, v) => {
  const x = (u - 0.5) * w, z = (v - 0.5) * l, a = Math.cos(turn), b = Math.sin(turn);
  const k = smooth(0.35, 1.15, (u + 1 - v) / 2 + 0.1), bow = 0.02 * Math.min(w, l) * Math.sin(v * Math.PI);
  return [x * a + z * b - lift * k * k * 0.5, y + bow + lift * k * k, z * a - x * b + lift * k * k * 0.5];
});
/** Feuille dont le coin proche s'enroule sur lui-même, à partir de `from` de la diagonale. */
const peel = (w, l, y, from) => grid(40, 56, (u, v) => {
  const x = (u - 0.5) * w, z = (v - 0.5) * l, d = Math.SQRT1_2, r = Math.min(w, l) * 0.13;
  const t = (x + z) * d - from * Math.min(w, l), a = Math.min(t / r, 3.6);
  const top = y + 0.02 * Math.min(w, l) * Math.sin(v * Math.PI);
  if (t <= 0) return [x, top, z];
  const k = r * Math.sin(a) - t + Math.max(0, t - 3.6 * r) * Math.cos(3.6);
  return [x + k * d, top + r * (1 - Math.cos(a)) + Math.max(0, t - 3.6 * r) * Math.sin(3.6) * 0.2, z + k * d];
});
function roll(w) {
  const R = 24, core = 6, n = 56, side = (s) => grid(n, 14, (u, v) => {
    const a = u * 2 * Math.PI, r = mix(core, R, v);
    return [(s * w) / 2, R + r * Math.sin(a), r * Math.cos(a), 0.8 + 0.14 * Math.cos(r * 2.1 + a)];
  }, true);
  const tube = (r, occ, width) => grid(n, 1, (u, v) => { const a = u * 2 * Math.PI; return [(v - 0.5) * width, R + r * Math.sin(a), r * Math.cos(a), occ]; }, true);
  // Le bout déroulé part sous le rouleau et se relève.
  const tail = grid(2, 30, (u, v) => { const k = Math.max(0, v - 0.5) / 0.5; return [(u - 0.5) * w, 0.5 + 9 * k * k, 104 * v - 1.5 * k]; });
  return [{ mesh: tube(R, 1, w), color: WHITE }, { mesh: tube(core, 0.35, w), color: [0.5, 0.42, 0.33] }, { mesh: side(-1), color: WHITE }, { mesh: side(1), color: WHITE }, { mesh: tail, color: WHITE }];
}
function parts(kind, s) {
  if (kind === 'roll') return { list: roll(s.w), size: Math.max(s.w, 100), points: [-1, 1].flatMap((x) => [[(x * s.w) / 2, 0, -24], [(x * s.w) / 2, 48, 0], [(x * s.w) / 2, 0, 104]]) };
  const { w, h: l } = s, m = Math.min(w, l), points = [-1, 1].flatMap((x) => [-1, 1].map((z) => [(x * w) / 2, 2, (z * l) / 2]));
  const list = kind === 'tattoo'
    ? [{ mesh: leaf(w, l, 0.6, 0, 0.05), color: WHITE }, { mesh: leaf(w * 0.99, l * 0.99, 2.4, 0), color: CARBON, gloss: 0.4 }, { mesh: peel(w, l, 6, 0.22), color: WHITE }]
    : [{ mesh: leaf(w, l, 0.6, 0, 0.09), color: WHITE }, { mesh: leaf(w, l, 2.2, 0, -0.05), color: WHITE }, { mesh: leaf(w, l, 3.8, m * 0.16), color: WHITE }];
  return { list, size: Math.max(w, l), points };
}

/* Tous les modèles partagent un seul rendu ; il ne tourne que pendant un mouvement. */
const poses = new Map(), shown = new Set();
let frame = 0, last = 0;
function render(t) {
  const { list, size, points } = parts(t.kind, t.pose);
  gl.draw(list, { yaw: (t.kind === 'roll' ? -0.62 : -0.5) + t.pose.turn, pitch: t.kind === 'roll' ? 0.56 : 0.72, points, zoom: 0.8 * Math.min(1, size / 210) ** 0.38, sun: [-0.62, 0.66, 0.42], reach: Math.max(170, size), base: [0, 0, 0, 0] });
  const c = t.canvas.getContext('2d');
  c.clearRect(0, 0, W, H);
  c.drawImage(canvas, 0, 0);
}
function tick(now) {
  frame = 0;
  const dt = Math.min(0.05, (now - last) / 1000);
  last = now;
  for (const t of shown) {
    if (!t.canvas.isConnected) { shown.delete(t); continue; }
    const { pose: p, goal: g } = t;
    if (p.w === g.w && p.h === g.h && p.turn === g.turn) continue;
    for (const k of ['w', 'h', 'turn']) p[k] = ease(p[k], g[k], dt, k === 'turn' ? 0.28 : 0.16);
    render(t);
    wake();
  }
}
function wake() { if (!frame) { last = last || performance.now(); frame = requestAnimationFrame((now) => { if (now - last > 100) last = now - 16; tick(now); }); } }

/** `place` garde la pose quand le panneau se redessine ; `sizeOf(kind)` donne le format, en millimètres. */
export function paperPicker(place, kinds, value, onChange, sizeOf) {
  gl ??= (() => { canvas.width = W; canvas.height = H; return solid(canvas); })();
  const calm = matchMedia('(prefers-reduced-motion: reduce)').matches, tiles = [];
  const goal = (kind) => { const s = sizeOf(kind); return { w: s.w, h: s.h || 297, turn: 0 }; };
  const el = h('div.papers', { role: 'radiogroup' }, kinds.map((kind) => {
    const face = h('canvas', { width: W, height: H }), key = `${place}:${kind}`;
    if (!poses.has(key) || calm) poses.set(key, goal(kind));
    const t = { kind, canvas: face, pose: poses.get(key), goal: goal(kind) };
    const b = h('button', { type: 'button', role: 'radio', 'aria-checked': String(kind === value), onClick: () => {
      if (kind === value) return;
      value = kind;
      tiles.forEach((x) => x.b.setAttribute('aria-checked', String(x.kind === value)));
      onChange(kind);
    } }, gl && face, h('span', {}, NAMES[kind]));
    if (gl) {
      render(t);
      shown.add(t);
      const turn = (a) => { if (!calm) { t.goal.turn = a; wake(); } };
      b.addEventListener('pointerenter', () => turn(0.5));
      b.addEventListener('pointerleave', () => turn(0));
    }
    tiles.push(Object.assign(t, { b }));
    return b;
  }));
  /** Le format a changé : les modèles prennent leurs nouvelles proportions. */
  el.refresh = () => { for (const t of tiles) { t.goal = { ...goal(t.kind), turn: t.goal.turn }; if (calm) Object.assign(t.pose, t.goal), gl && render(t); } if (gl) wake(); };
  if (gl) wake();
  return el;
}
