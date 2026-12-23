// Moteur 3D minimal : maillages, lumière douce avec ombres portées, caméra qui cadre seule. Mesures en millimètres.
const VERTEX = `#version 300 es
layout(location=0) in vec3 pos; layout(location=1) in vec3 nrm; layout(location=2) in vec2 uv; layout(location=3) in float occ;
uniform mat4 view, light; out vec3 p, n; out vec2 t; out float o; out vec3 s;
void main() { p = pos; n = nrm; t = uv; o = occ; vec4 l = light * vec4(pos + nrm * .7, 1.); s = l.xyz * .5 + .5; gl_Position = view * vec4(pos, 1.); }`;
const DEPTH = `#version 300 es
layout(location=0) in vec3 pos; uniform mat4 light; void main() { gl_Position = light * vec4(pos, 1.); }`;
const FRAGMENT = `#version 300 es
precision highp float; precision highp sampler2DShadow;
in vec3 p, n, s; in vec2 t; in float o; out vec4 c;
uniform vec3 eye, sun, color, ink; uniform sampler2DShadow shade; uniform sampler2D map;
uniform float gloss, glow, spread, alpha; uniform int kind; uniform vec4 base;
float lit() {
  if (s.x < 0. || s.x > 1. || s.y < 0. || s.y > 1.) return 1.;
  // Spirale de 24 points, tournée d'un pixel à l'autre : une pénombre lisse, sans grain.
  float a = fract(52.98 * fract(dot(gl_FragCoord.xy, vec2(.0671, .00584)))) * 6.283, v = 0.;
  for (int i = 0; i < 24; i++) { float q = float(i) * 2.4 + a; v += texture(shade, vec3(s.xy + sqrt((float(i) + .5) / 24.) * spread * vec2(cos(q), sin(q)), s.z - .0012)); }
  return v / 24.;
}
void main() {
  if (kind == 1) { // Table : rien que l'ombre.
    vec2 d = max(abs(p.xz - base.xy) - base.zw, 0.);
    float near = exp(-length(d) / 14.) * .3, far = smoothstep(1., .55, length(s.xy - .5) * 2.);
    c = vec4(0., 0., 0., (1. - (1. - (1. - lit()) * .24 * far) * (1. - near)) * alpha); return;
  }
  vec3 N = normalize(n), V = normalize(eye - p); if (dot(N, V) < 0.) N = -N;
  vec3 k = color;
  if (kind == 2 && t.x > 0. && t.x < 1.) k = mix(ink, color, smoothstep(.12, .95, texture(map, t).r)); // Papier imprimé.
  if (kind == 3) { float a = texture(map, t).r; if (a > .98) discard; c = vec4(ink, 1.) * (1. - a) * alpha; return; }
  float d = max(dot(N, sun), 0.) * lit(), f = pow(1. - max(dot(N, V), 0.), 4.);
  vec3 h = normalize(sun + V), r = reflect(-V, N);
  vec3 l = vec3(.74, .73, .71) * d + mix(vec3(.3, .29, .28), vec3(.44, .46, .49), N.y * .5 + .5) * o;
  vec3 q = k * l + gloss * (pow(max(dot(N, h), 0.), 70.) * d * .5 + smoothstep(.5, .95, r.y) * (.05 + f * .4) * o) + color * glow;
  c = vec4(pow(min(q, 1.), vec3(1. / 2.2)), 1.) * alpha;
}`;

/* ---------- Vecteurs et matrices ---------- */

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (a) => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
function mul(a, b) {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return o;
}
function look(eye, at) {
  const z = unit(sub(eye, at)), x = unit(cross([0, 1, 0], z)), y = cross(z, x);
  return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1]);
}
export const mix = (a, b, t) => a + (b - a) * t;
export const smooth = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
/** Rapproche `a` de `b` en douceur, quelle que soit la cadence d'affichage. */
export const ease = (a, b, dt, time) => (Math.abs(b - a) < 1e-4 ? b : mix(a, b, 1 - Math.exp(-dt / time)));

/* ---------- Maillages ---------- */

/** Surface f(u, v) → [x, y, z, occlusion, tu, tv], normales déduites des voisins. */
export function grid(nu, nv, f, closed = false) {
  const w = nu + 1, count = w * (nv + 1), v = new Float32Array(count * 9), id = [];
  for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) {
    const [x, y, z, occ = 1, tu = i / nu, tv = j / nv] = f(i / nu, j / nv);
    v.set([x, y, z, 0, 1, 0, tu, tv, occ], (j * w + i) * 9);
  }
  const at = (i, j) => { const k = (j * w + i) * 9; return [v[k], v[k + 1], v[k + 2]]; };
  for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) {
    const a = closed ? at((i - 1 + nu) % nu, j) : at(Math.max(0, i - 1), j), b = closed ? at((i + 1) % nu, j) : at(Math.min(nu, i + 1), j);
    const n = cross(sub(b, a), sub(at(i, Math.min(nv, j + 1)), at(i, Math.max(0, j - 1))));
    if (Math.hypot(...n) > 1e-9) v.set(unit(n), (j * w + i) * 9 + 3);
    if (i < nu && j < nv) { const k = j * w + i; id.push(k, k + 1, k + w, k + 1, k + w + 1, k + w); }
  }
  return { v, id: new Uint16Array(id) };
}
/** Contour rectangulaire aux coins ronds, parcouru régulièrement. */
export function outline(u, a, b, r) {
  const k = Math.min(3.9999, (u % 1) * 4), side = Math.floor(k), t = k - side, turn = (side * Math.PI) / 2;
  const [p, q] = side % 2 ? [b, a] : [a, b], straight = 0.62;
  // Chaque quart : une ligne droite, puis un coin.
  const [x, z] = t < straight ? [mix(-(p - r), p - r, t / straight), q] : [p - r + r * Math.sin(((t - straight) / (1 - straight)) * Math.PI / 2), q - r + r * Math.cos(((t - straight) / (1 - straight)) * Math.PI / 2)];
  return [x * Math.cos(turn) + z * Math.sin(turn), -x * Math.sin(turn) + z * Math.cos(turn)];
}
/** Volume empilé : à chaque hauteur, un contour en retrait. Niveaux : [y, retrait, occlusion]. */
export function loft(a, b, r, levels, n = 96) {
  const m = levels.length - 1;
  return grid(n, m, (u, v) => {
    const [y, inset, occ = 1] = levels[Math.round(v * m)], [x, z] = outline(u, a - inset, b - inset, Math.max(0.01, r - inset));
    return [x, y, z, occ];
  }, true);
}
export const ring = (x, y, z, r0, r1, occ = 1) => grid(48, 1, (u, v) => { const r = mix(r0, r1, v), a = u * 2 * Math.PI; return [x + r * Math.cos(a), y, z + r * Math.sin(a), occ]; }, true);
export const pebble = (x, y, z, rx, ry, rz) => grid(28, 14, (u, v) => { const a = u * 2 * Math.PI, b = v * Math.PI; return [x + rx * Math.sin(b) * Math.cos(a), y + ry * Math.cos(b), z + rz * Math.sin(b) * Math.sin(a)]; }, true);

/* ---------- Rendu ---------- */

/** Renvoie null si l'ordinateur ne sait pas afficher la 3D ; l'appelant s'en passe. */
export function solid(canvas) {
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true });
  if (!gl) return null;
  const program = (vs, fs) => {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(p, s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    }
    gl.linkProgram(p);
    return { p, u: new Proxy({}, { get: (o, k) => (o[k] ??= gl.getUniformLocation(p, k)) }) };
  };
  const main = program(VERTEX, FRAGMENT), depth = program(DEPTH, '#version 300 es\nprecision lowp float; void main() {}');
  const SIZE = 2048, shadow = gl.createTexture(), buffer = gl.createFramebuffer();
  gl.bindTexture(gl.TEXTURE_2D, shadow);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT24, SIZE, SIZE, 0, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, null);
  for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, shadow, 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  const sharp = gl.getExtension('EXT_texture_filter_anisotropic');
  const floor = grid(1, 1, (u, v) => [(u - 0.5) * 3000, 0, (v - 0.5) * 3000]);
  const known = new WeakMap(), live = new Set();

  function load(mesh) {
    let m = known.get(mesh);
    if (!m) {
      m = { a: gl.createVertexArray(), v: gl.createBuffer(), i: gl.createBuffer(), n: mesh.id.length };
      gl.bindVertexArray(m.a);
      gl.bindBuffer(gl.ARRAY_BUFFER, m.v);
      gl.bufferData(gl.ARRAY_BUFFER, mesh.v, gl.STATIC_DRAW);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.i);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.id, gl.STATIC_DRAW);
      [[3, 0], [3, 12], [2, 24], [1, 32]].forEach(([n, at], k) => { gl.enableVertexAttribArray(k); gl.vertexAttribPointer(k, n, gl.FLOAT, false, 36, at); });
      known.set(mesh, m);
    }
    if (!mesh.kept) live.add(m);
    return m;
  }

  return {
    /** Image en niveaux de gris posée sur le papier. */
    texture(source) {
      const t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, source);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      if (sharp) gl.texParameteri(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
      return t;
    },
    forget: (t) => gl.deleteTexture(t),
    longest: gl.getParameter(gl.MAX_TEXTURE_SIZE),
    /**
     * Dessine `parts` ({ mesh, color, gloss, glow, map, ink, flat }) vues depuis `yaw` et `pitch`, cadrées sur `points`.
     * `zoom` : 1 pour toucher les bords. `keep` lisse le cadrage d'une image à l'autre.
     */
    draw(parts, { yaw, pitch, points, base = [0, 0, 0, 0], zoom = 0.9, reach = 330, keep, blend = 1, sun = [-0.42, 0.8, 0.36], fade = 1 }) {
      const W = canvas.width, H = canvas.height, aspect = W / H, tan = Math.tan(0.2);
      const back = [Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)], right = unit(cross([0, 1, 0], back)), up = cross(back, right);
      // Recentre deux fois, puis recule juste assez pour que tout tienne.
      let at = [0, 1, 2].map((i) => points.reduce((s, q) => s + q[i], 0) / points.length), far = 0;
      for (let pass = 0; pass < 3; pass++) {
        const edges = [1e9, -1e9, 1e9, -1e9];
        const seen = points.map((q) => { const e = sub(q, at); return [dot(e, right), dot(e, up), dot(e, back)]; });
        far = Math.max(...seen.map(([x, y, z]) => z + Math.max(Math.abs(x) / aspect, Math.abs(y)) / tan / zoom));
        for (const [x, y, z] of seen) { const k = far / (far - z); edges[0] = Math.min(edges[0], x * k); edges[1] = Math.max(edges[1], x * k); edges[2] = Math.min(edges[2], y * k); edges[3] = Math.max(edges[3], y * k); }
        if (pass < 2) at = at.map((v, i) => v + right[i] * (edges[0] + edges[1]) / 2 + up[i] * (edges[2] + edges[3]) / 2);
      }
      if (keep) {
        if (keep.at) { at = at.map((v, i) => mix(keep.at[i], v, blend)); far = mix(keep.far, far, blend); }
        keep.at = at; keep.far = far;
      }
      const eye = at.map((v, i) => v + back[i] * far), near = Math.max(1, far - 900), end = far + 1600;
      const lens = new Float32Array([1 / tan / aspect, 0, 0, 0, 0, 1 / tan, 0, 0, 0, 0, (end + near) / (near - end), -1, 0, 0, (2 * end * near) / (near - end), 0]);
      const view = mul(lens, look(eye, at));
      const ray = unit(sun), light = mul(new Float32Array([1 / reach, 0, 0, 0, 0, 1 / reach, 0, 0, 0, 0, -1 / 700, 0, 0, 0, -1, 1]), look(at.map((v, i) => (i === 1 ? 0 : v) + ray[i] * 700), [at[0], 0, at[2]]));
      const ready = parts.map((q) => ({ ...q, m: load(q.mesh) }));

      gl.enable(gl.DEPTH_TEST);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
      gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
      gl.viewport(0, 0, SIZE, SIZE);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.useProgram(depth.p);
      gl.uniformMatrix4fv(depth.u.light, false, light);
      for (const q of ready) if (!q.flat) { gl.bindVertexArray(q.m.a); gl.drawElements(gl.TRIANGLES, q.m.n, gl.UNSIGNED_SHORT, 0); }

      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, W, H);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(main.p);
      const u = main.u;
      gl.uniformMatrix4fv(u.view, false, view);
      gl.uniformMatrix4fv(u.light, false, light);
      gl.uniform3fv(u.eye, eye); gl.uniform3fv(u.sun, ray); gl.uniform4fv(u.base, base);
      gl.uniform1f(u.spread, 5 / reach / 2); gl.uniform1f(u.alpha, fade);
      gl.uniform1i(u.shade, 0); gl.uniform1i(u.map, 1);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, shadow);
      gl.activeTexture(gl.TEXTURE1);
      const paint = (m, kind, { color = [0, 0, 0], ink = [0.016, 0.016, 0.019], gloss = 0, glow = 0, map = null } = {}) => {
        gl.bindTexture(gl.TEXTURE_2D, map);
        gl.uniform1i(u.kind, kind); gl.uniform3fv(u.color, color); gl.uniform3fv(u.ink, ink); gl.uniform1f(u.gloss, gloss); gl.uniform1f(u.glow, glow);
        gl.bindVertexArray(m.a); gl.drawElements(gl.TRIANGLES, m.n, gl.UNSIGNED_SHORT, 0);
      };
      gl.depthMask(false);
      floor.kept = true;
      paint(load(floor), 1);
      gl.depthMask(true);
      for (const q of ready) paint(q.m, q.flat ? 3 : q.map ? 2 : 0, q);
      gl.bindVertexArray(null);
      // Les maillages animés ne servent qu'une image.
      for (const m of live) { gl.deleteVertexArray(m.a); gl.deleteBuffer(m.v); gl.deleteBuffer(m.i); }
      live.clear();
    },
    close: () => gl.getExtension('WEBGL_lose_context')?.loseContext(),
  };
}
