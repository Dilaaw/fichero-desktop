// Passage des niveaux de gris aux points noirs. Aucune dépendance au navigateur.

export const DOTS = 8;            // points par millimètre
export const HEAD = 1648;         // largeur de la tête, en points
const clamp = (v) => (v < 0 ? 0 : v > 255 ? 255 : v);

/** Table de correspondance luminosité/contraste. `light` et `contrast` vont de -100 à 100. */
export function toneCurve({ light = 0, contrast = 0, invert = false, gamma = 1 }) {
  const table = new Uint8Array(256);
  const k = Math.tan(((contrast / 100) * 0.9 + 1) * Math.PI / 4);
  for (let i = 0; i < 256; i++) {
    let v = invert ? 255 - i : i;
    v = 255 * (v / 255) ** gamma;
    table[i] = clamp(Math.round((v - 128) * k + 128 + light * 1.28));
  }
  return table;
}

/** Luminance sur fond blanc, courbe appliquée. */
export function toGray(rgba, curve) {
  const out = new Uint8Array(rgba.length / 4);
  for (let i = 0, p = 0; i < out.length; i++, p += 4) {
    const a = rgba[p + 3] / 255;
    const y = 0.299 * rgba[p] + 0.587 * rgba[p + 1] + 0.114 * rgba[p + 2];
    out[i] = curve[Math.round(y * a + 255 * (1 - a))];
  }
  return out;
}

/** Contour net : chaque point bascule selon un seuil. */
export function threshold(gray, limit = 150) {
  const out = new Uint8Array(gray.length);
  for (let i = 0; i < gray.length; i++) out[i] = gray[i] < limit ? 1 : 0;
  return out;
}

/** Diffusion d'erreur Floyd-Steinberg, en serpentin pour éviter les traînées. */
export function diffuse(gray, w, h) {
  const out = new Uint8Array(gray.length);
  let now = new Float32Array(w + 2), next = new Float32Array(w + 2);
  for (let y = 0; y < h; y++) {
    const dir = y & 1 ? -1 : 1;
    for (let n = 0, x = dir > 0 ? 0 : w - 1; n < w; n++, x += dir) {
      const v = gray[y * w + x] + now[x + 1];
      const black = v < 128;
      if (black) out[y * w + x] = 1;
      const e = (v - (black ? 0 : 255)) / 16;
      now[x + 1 + dir] += e * 7;
      next[x + 1 - dir] += e * 3;
      next[x + 1] += e * 5;
      next[x + 1 + dir] += e;
    }
    [now, next] = [next, now];
    next.fill(0);
  }
  return out;
}

/**
 * Repère les zones photographiques : des gris doux et continus. Le texte, lui, n'a du gris
 * que sur ses contours, où la variation est forte.
 */
export function photoMask(gray, w, h, radius = 12) {
  const sums = new Uint32Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) {
    let row = 0;
    for (let x = 0; x < w; x++) {
      const i = y * w + x, v = gray[i];
      const soft = v > 24 && v < 236
        && Math.abs(v - gray[x + 1 < w ? i + 1 : i]) < 26
        && Math.abs(v - gray[y + 1 < h ? i + w : i]) < 26;
      row += soft ? 1 : 0;
      sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
    }
  }
  const mask = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    const y0 = Math.max(0, y - radius), y1 = Math.min(h, y + radius + 1);
    for (let x = 0; x < w; x++) {
      const x0 = Math.max(0, x - radius), x1 = Math.min(w, x + radius + 1);
      const n = sums[y1 * (w + 1) + x1] - sums[y0 * (w + 1) + x1] - sums[y1 * (w + 1) + x0] + sums[y0 * (w + 1) + x0];
      mask[y * w + x] = n > (y1 - y0) * (x1 - x0) * 0.4 ? 1 : 0;
    }
  }
  return mask;
}

/** Texte net et photos tramées dans la même image. */
export function auto(gray, w, h) {
  const mask = photoMask(gray, w, h);
  const sharp = threshold(gray), soft = diffuse(gray, w, h);
  for (let i = 0; i < sharp.length; i++) if (mask[i]) sharp[i] = soft[i];
  return sharp;
}

/** Premier point de la tête au-dessus du papier. Un papier plus large que la tête est toujours centré. */
export const offset = (w, side = 'center') => (w < HEAD && side !== 'center' ? (side === 'left' ? 0 : HEAD - w) : Math.round((HEAD - w) / 2));

/** Page complète en RGBA vers les lignes de la tête, 1 bit par point, noir = 1. */
export function pack(rgba, w, h, { mirror = false, side } = {}) {
  const bytes = HEAD / 8;
  const out = new Uint8Array(bytes * h);
  const from = offset(w, side);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < HEAD; x++) {
      const sx = mirror ? w - 1 - x + from : x - from;
      if (sx < 0 || sx >= w) continue;
      const p = (y * w + sx) * 4;
      if (rgba[p] + rgba[p + 1] + rgba[p + 2] < 384) out[y * bytes + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  return out;
}

/** L'inverse, pour l'aperçu : exactement ce que reçoit l'imprimante. */
export function unpack(bits) {
  const h = bits.length / (HEAD / 8);
  const px = new Uint32Array(HEAD * h).fill(0xffffffff);
  for (let i = 0; i < px.length; i++) if (bits[i >> 3] & (0x80 >> (i & 7))) px[i] = 0xff1a1614;
  return { data: new Uint8ClampedArray(px.buffer), w: HEAD, h };
}
