// L'imprimante en volume, d'après les plans du manuel Fichero, et la scène d'impression.
import { ease, grid, loft, mix, pebble, ring, smooth, solid } from './solid.js';

const PLASTIC = [0.86, 0.86, 0.85], DARK = [0.012, 0.013, 0.015], LED = [0.05, 0.3, 1];
export const PAPER = [0.93, 0.93, 0.92];
const kept = (m) => Object.assign(m, { kept: true });
const A = 134, B = 33, TOP = 42, SPLIT = 23, FRONT = B - 0.4;

function body() {
  // Coque du bas, bombée ; rainure ; capot aux bords doux et au dessus plat.
  const levels = [[1.5, 21, 0.5], [1.6, 16, 0.5]];
  for (let i = 1; i <= 10; i++) { const a = (i / 10) * Math.PI / 2; levels.push([1.6 + (SPLIT - 2.2) * (1 - Math.cos(a)), 15 * (1 - Math.sin(a)) ** 1.15, mix(0.55, 1, i / 10)]); }
  levels.push([SPLIT - 0.5, 0.05, 0.75], [SPLIT - 0.3, 0.7, 0.3], [SPLIT + 0.3, 0.7, 0.3], [SPLIT + 0.5, 0.05, 0.75]);
  for (let i = 0; i <= 3; i++) levels.push([mix(SPLIT + 0.6, TOP - 8, i / 3), mix(0, 0.5, i / 3)]);
  for (let i = 1; i <= 10; i++) { const a = (i / 10) * Math.PI / 2; levels.push([TOP - 8 + 8 * Math.sin(a), 0.5 + 8 * (1 - Math.cos(a))]); }
  levels.push([TOP, 12], [TOP, 22], [TOP, B]);
  const mesh = loft(A, B, 21, levels);
  for (let i = 0; i < mesh.v.length; i += 9) if (mesh.v[i + 1] > TOP - 0.01) mesh.v.set([0, 1, 0], i + 3);
  return mesh;
}
function word(gl) {
  const c = Object.assign(document.createElement('canvas'), { width: 512, height: 96 }), x = c.getContext('2d');
  x.fillStyle = '#fff'; x.fillRect(0, 0, 512, 96);
  x.fillStyle = '#000'; x.font = '500 68px "Avenir Next", "Segoe UI", sans-serif'; x.letterSpacing = '11px'; x.textAlign = 'center'; x.textBaseline = 'middle';
  x.fillText('FICHERO', 261, 51);
  return gl.texture(c);
}
/** Pièces de l'imprimante. La fente regarde vers +z. */
export function machine(gl) {
  const X = -104, Z = 0;
  const flat = (w, d, x, y, z) => kept(grid(1, 1, (u, v) => [x + (u - 0.5) * w, y, z + (v - 0.5) * d]));
  const box = (w, h, d, x, y, z) => kept(loft(w / 2, d / 2, Math.min(w, d) * 0.45, [[y, 0], [y, 0], [y + h, 0], [y + h, 0], [y + h, Math.min(w, d) * 0.45]], 32));
  return [
    { mesh: kept(body()), color: PLASTIC, gloss: 0.55 },
    { mesh: box(222, 2.6, 5, 0, SPLIT - 1.3, 0), color: DARK, gloss: 0.4, at: [0, 0, FRONT - 1.4] },
    { mesh: box(218, 2, 3, 0, SPLIT + 1.6, 0), color: DARK, at: [0, 0, 0.9 - B] },
    { mesh: kept(ring(X, TOP + 0.06, Z, 8.6, 11, 0.86)), color: [0.8, 0.8, 0.79], gloss: 0.3 },
    { mesh: kept(ring(X, TOP + 0.1, Z, 6.9, 8.6)), color: LED, glow: 1, led: true },
    { mesh: kept(pebble(X, TOP - 0.2, Z, 7, 1.1, 7)), color: PLASTIC, gloss: 0.5 },
    ...[-1, 1].map((s) => ({ mesh: kept(pebble(s * (A - 2.4), 14, 0, 3, 5.6, 10)), color: [0.78, 0.78, 0.77], gloss: 0.5 })),
    { mesh: kept(pebble(A - 0.6, 31, 0, 1, 1.7, 4.6)), color: DARK },
    { mesh: flat(48, 9, 88, TOP + 0.12, -17), flat: true, map: word(gl), ink: [0.24, 0.25, 0.27] },
  ].map(({ at, ...q }) => {
    if (at) for (let i = 0; i < q.mesh.v.length; i += 9) { q.mesh.v[i] += at[0]; q.mesh.v[i + 2] += at[2]; }
    return q;
  });
}

/** Courbe du papier : il sort de la fente, descend sur la table et se relève au bout. `d` : distance à la fente. */
function curve(out, curl) {
  const n = 120, step = Math.max(out, 0.01) / n, drop = smooth(0, 95, out), pts = [];
  let z = FRONT - 1, last = null;
  for (let i = 0; i <= n; i++) {
    const d = i * step, tip = Math.max(0, 1 - (out - d) / 85);
    const y = mix(SPLIT, 0.45, smooth(0, 120, d) * drop) + curl * tip * tip * smooth(40, 200, out);
    if (last !== null) z += Math.sqrt(Math.max(0, step * step - (y - last) ** 2));
    pts.push([y, z]); last = y;
  }
  return (d) => { const k = Math.min(n, Math.max(0, d / step)), i = Math.min(n - 1, Math.floor(k)); return [mix(pts[i][0], pts[i + 1][0], k - i), mix(pts[i][1], pts[i + 1][1], k - i)]; };
}

/**
 * Scène d'impression dans `host`. `pages(i)` → { length, image } en millimètres ; `count` pages en tout.
 * Renvoie null sans 3D. Le papier suit l'avancement réel, lissé.
 */
export function stage(host, { roll, width, shift = 0, count, pages }) {
  const canvas = document.createElement('canvas'), gl = solid(canvas);
  if (!gl) return null;
  canvas.className = 'scene';
  host.append(canvas);
  const printer = machine(gl), still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const starts = [0];
  for (let i = 0; i < count; i++) starts.push(starts[i] + pages(i).length);
  const total = starts[count], keep = {}, maps = new Map();
  let target = 0, out = 0, extra = 0, yaw = 0, pitch = 0, around = 0, dyaw = 0, dpitch = 0, held = null, last = 0, frame = 0, dead = false, time = 0;

  const map = (i) => {
    if (!maps.has(i)) {
      maps.set(i, null);
      pages(i).image().then((source) => { if (!dead) maps.set(i, gl.texture(source)); });
    }
    return maps.get(i);
  };
  const strip = (from, to, place, tex) => grid(2, Math.max(2, Math.ceil((to - from) / 4)), (u, v) => {
    const d = mix(from, to, v), [y, z] = place(d);
    return [shift + (0.5 - u) * width, y, z, 1, ...tex(u, d)];
  });

  function draw(now) {
    const dt = Math.min(0.05, (now - last) / 1000 || 0.016);
    last = now; time += dt;
    out = still ? target : ease(out, target, dt, 0.55);
    if (!held) { dyaw *= Math.exp(-dt * 4); dpitch *= Math.exp(-dt * 4); yaw += dyaw * dt; pitch += dpitch * dt; }
    // La caméra part de la fente et fait le tour : à la fin, le document se lit à l'endroit.
    around = still ? 1 : ease(around, smooth(0.04, 0.85, out / Math.min(total, 297)), dt, 1.1);
    const tilt = mix(0.42, 0.72, around);
    pitch = Math.max(0.1 - tilt, Math.min(1.45 - tilt, pitch));
    const place = curve(out, roll ? 13 : 4), parts = printer.map((q) => (q.led ? { ...q, glow: 0.75 + 0.25 * Math.cos(time * 2.4) } : q));
    // Papier imprimé, une bande par page : la première ligne est la plus loin de la fente.
    const shown = Math.min(out, 620);
    let low = 0, high = -1;
    for (let i = 0; i < count; i++) {
      const from = Math.max(0, out - starts[i + 1]), to = Math.min(shown, out - starts[i]);
      if (to - from < 0.05) continue;
      if (high < 0) low = i;
      high = i;
      const { length, ink = width } = pages(i);
      parts.push({ mesh: strip(from, to, place, (u, d) => [0.5 + ((u - 0.5) * width) / ink, (out - d - starts[i]) / length]), color: PAPER, map: map(i) });
    }
    if (out > total) parts.push({ mesh: strip(0, out - total, place, (u, d) => [u, 0]), color: PAPER });
    if (count > 1 && out < total) map(Math.min(count - 1, starts.findLastIndex((s) => s <= out) + 1));
    // Seules les pages visibles gardent leur image.
    for (const [k, t] of maps) if (t && (k < low - 1 || k > high + 2)) { gl.forget(t); maps.delete(k); }
    // Feuilles : le papier encore blanc entre par l'arrière.
    const rest = roll ? 0 : Math.min(300, total - out);
    if (rest > 2) parts.push({ mesh: strip(0, rest, (d) => [mix(SPLIT + 2.6, 0.45, smooth(0, 110, d)), -B + 1 - d * 0.985], () => [0, 0]), color: PAPER });

    const s = smooth(0, 1, out / 60), view = Math.min(out, 330), points = [[-A, 0, -B], [A, 0, -B], [-A, TOP, -B], [A, TOP, -B], [-A, 0, B], [A, 0, B], [-A, TOP, B], [A, TOP, B]];
    for (const x of [-width / 2, width / 2]) points.push([shift + x, 0, B + view * s + 14]);
    gl.draw(parts, { yaw: mix(0.72, 2.62, around) + yaw + (still ? 0 : Math.sin(time * 0.35) * 0.05), pitch: tilt + pitch, points, base: [0, 0, A - 16, B - 14], keep, blend: 1 - Math.exp(-dt / 0.5), reach: 420, zoom: 0.86 });
  }
  const loop = (now) => { if (dead) return; draw(now); frame = requestAnimationFrame(loop); };
  const fit = () => { const k = Math.min(2, devicePixelRatio); canvas.width = Math.max(1, host.clientWidth * k); canvas.height = Math.max(1, host.clientHeight * k); if (!dead) draw(last); };
  const sized = new ResizeObserver(fit);
  sized.observe(host);
  fit();
  frame = requestAnimationFrame(loop);

  // On peut faire tourner l'imprimante à la main.
  canvas.addEventListener('pointerdown', (e) => { held = [e.clientX, e.clientY, e.timeStamp]; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', (e) => {
    if (!held) return;
    const t = Math.max(0.008, (e.timeStamp - held[2]) / 1000), a = (held[0] - e.clientX) * 0.006, b = (e.clientY - held[1]) * 0.005;
    yaw += a; pitch += b; dyaw = a / t; dpitch = b / t;
    held = [e.clientX, e.clientY, e.timeStamp];
  });
  for (const k of ['pointerup', 'pointercancel']) canvas.addEventListener(k, () => { held = null; });

  return {
    canvas,
    /** Part imprimée, de 0 à 1. */
    progress(k) { target = Math.max(target, k * total + extra); },
    /** Un rouleau avance encore jusqu'au bord de coupe. */
    finish() { extra = roll ? 20 : 0; target = total + extra; },
    close() { dead = true; cancelAnimationFrame(frame); sized.disconnect(); gl.close(); canvas.remove(); },
  };
}
