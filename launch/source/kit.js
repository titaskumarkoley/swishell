// What the film is drawn with: numbers and springs, type, light, the app's themes, the blades of the
// logo, and a space with depth. Everything is a function of time.

export const W = 1920, H = 1080, CX = W / 2, CY = H / 2, BEAT = 60 / 140;
export function hex(v) { return [v >> 16 & 255, v >> 8 & 255, v & 255].map(x => x / 255); }
export const BLACK = [0, 0, 0], WHITE = [1, 1, 1], PAPER = hex(0xF2F4F6);
export const SKY = [0x8be6ff, 0x18b0e8, 0x1238b8].map(hex), FIRE = [0xffb0a0, 0xff4c40, 0x7a0a1c].map(hex), LEAF = [0xe2ffc4, 0xa5f06b, 0x1f8a5a].map(hex);

// ---- numbers

export const sec = n => n * BEAT;
export const clamp = (x, a = 0, b = 1) => x < a ? a : x > b ? b : x;
export const mix = (a, b, t) => a + (b - a) * t;
export const mix3 = (a, b, t) => [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)];
export const smooth = t => { t = clamp(t); return t * t * (3 - 2 * t); };
export const inv = (a, b, x) => clamp((x - a) / (b - a));
export const inOut = (t, p = 3) => { t = clamp(t); return t < .5 ? .5 * (2 * t) ** p : 1 - .5 * (2 - 2 * t) ** p; };
export const col = (c, a = 1) => `color(srgb ${c[0].toFixed(4)} ${c[1].toFixed(4)} ${c[2].toFixed(4)} / ${clamp(a).toFixed(4)})`;
export const grey = (v, a = 1) => col([v, v, v], a);
/// The same number every time, 0 to 1, for a place in a series.
export const dice = n => { const x = Math.sin(n * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
/// A spring's way from 0 to 1, `t` seconds after it was let go.
export function spring(t, response = .36, damping = 1) {
  if (t <= 0) return 0;
  const w = 2 * Math.PI / response, left = Math.exp(-w * damping * t);
  if (damping >= 1) return 1 - (1 + w * t) * left;
  const turn = w * Math.sqrt(1 - damping * damping);
  return 1 - (Math.cos(turn * t) + damping * w / turn * Math.sin(turn * t)) * left;
}
/// `s` seconds after beat `n`, and a move that is let go there.
export const since = (t, n) => t - sec(n);
export const go = (t, n, r = .36, d = 1, late = 0) => spring(t - sec(n) - late, r, d);
/// A blow on beat `n` that dies away in about `long` seconds.
export const hit = (t, n, long = .25) => since(t, n) < 0 ? 0 : Math.exp(-since(t, n) / long);

// ---- the picture

export let S = 1;
export const setScale = s => { S = s; };
/// Draws `what` out of focus. `by` is in pixels of the film, whatever the scale is now.
export function soft(c, by, what) { if (by < .15) return what(c); c.save(); c.filter = `blur(${(by * S).toFixed(2)}px)`; what(c); c.restore(); }
export function fill(c, path, style, a = 1) { if (a <= .002) return; const g = c.globalAlpha; c.globalAlpha = g * clamp(a); c.fillStyle = style; c.fill(path); c.globalAlpha = g; }
export function stroke(c, path, style, wide, a = 1) { if (a <= .002) return; const g = c.globalAlpha; c.globalAlpha = g * clamp(a); c.strokeStyle = style; c.lineWidth = wide; c.stroke(path); c.globalAlpha = g; }
export function rr(x, y, w, h, r) { const p = new Path2D(); p.roundRect(x, y, Math.max(0, w), Math.max(0, h), Math.max(0, Math.min(r, w / 2, h / 2))); return p; }
export function poly(points) { const p = new Path2D(); points.forEach(([x, y], i) => i ? p.lineTo(x, y) : p.moveTo(x, y)); p.closePath(); return p; }
export function rect(c, x, y, w, h, style) { c.fillStyle = style; c.fillRect(x, y, w, h); }
export const at = (c, x, y, k, what, turn = 0) => { c.save(); c.translate(x, y); if (turn) c.rotate(turn); c.scale(...(Array.isArray(k) ? k : [k, k])); what(c); c.restore(); };
export const faded = (c, a, what) => { if (a <= .002) return; c.save(); c.globalAlpha *= clamp(a); what(c); c.restore(); };
export const clipped = (c, path, what) => { c.save(); c.clip(path); what(c); c.restore(); };

// ---- type

const FACES = { show: '"Segoe UI Variable Display"', text: '"Segoe UI Variable Text"', mono: 'Hack', icon: '"Segoe Fluent Icons"' };
const TRACK = { show: -.024, text: 0, mono: 0, icon: 0 };
const ruler = document.createElement('canvas').getContext('2d');
export function face(c, size, weight = 600, fam = 'show', track = TRACK[fam]) {
  c.font = `${weight} ${size}px ${FACES[fam]}`; c.letterSpacing = `${(track * size).toFixed(3)}px`;
  c.fontKerning = 'normal'; c.textRendering = 'geometricPrecision'; c.textBaseline = 'alphabetic'; c.textAlign = 'left';
}
const lines = new Map();
/// A line of type, measured once: its ink, and where each of its words stands.
export function line(str, size, weight = 600, fam = 'show', track = TRACK[fam]) {
  const key = [str, size, weight, fam, track].join('|');
  let l = lines.get(key);
  if (l) return l;
  face(ruler, size, weight, fam, track);
  const wide = s => ruler.measureText(s).width, m = ruler.measureText(str), words = [];
  for (const w of str.matchAll(/\S+/g)) words.push({ s: w[0], x: wide(str.slice(0, w.index)), w: wide(w[0]) - track * size });
  l = { str, size, weight, fam, track, w: m.width - track * size, left: -m.actualBoundingBoxLeft, right: m.actualBoundingBoxRight, words, upTo: n => wide(str.slice(0, n)) };
  lines.set(key, l);
  return l;
}
/// Where a line starts so that its ink stands in the middle of `cx`, and its baseline for `cy`.
export const mid = (l, cx) => cx - (l.left + l.right) / 2;
export const base = (size, cy) => cy + size * .352;
export function type(c, l, x, y, style, a = 1, str = l.str) {
  if (a <= .002) return;
  face(c, l.size, l.weight, l.fam, l.track); c.fillStyle = style;
  const g = c.globalAlpha; c.globalAlpha = g * clamp(a); c.fillText(str, x, y); c.globalAlpha = g;
}
/// Small words of an interface. `align` is 0 for left, .5 for the middle, 1 for right.
export function word(c, str, x, y, size, style, { weight = 400, fam = 'text', align = 0, a = 1 } = {}) { const l = line(str, size, weight, fam); type(c, l, x - l.w * align, y, style, a); return l.w; }
export const CELL = .60205;

// ---- light

export function tone(tint, t) { t = clamp(t) * 2; const i = t >= 1 ? 1 : 0; return mix3(tint[i], tint[i + 1], t - i); }
/// A light: strongest in its middle, its colours follow each other outwards.
export function glow(c, x, y, rx, ry, tint, a, far = .62) {
  if (a <= .002) return;
  c.save(); c.translate(x, y); c.scale(rx, ry);
  const g = c.createRadialGradient(0, 0, 0, 0, 0, 1);
  for (let i = 0; i <= 14; i++) { const t = i / 14, k = (Math.exp(-3.6 * t * t) - Math.exp(-3.6)) / (1 - Math.exp(-3.6)); g.addColorStop(t, col(tone(tint, t * far), a * k)); }
  c.fillStyle = g; c.fillRect(-1, -1, 2, 2); c.restore();
}
/// Dark behind words that stand on something busy.
export function shade(c, x, y, rx, ry, a) { glow(c, x, y, rx, ry, [BLACK, BLACK, BLACK], a); }

// ---- blades: every cut in the film leans like the cuts of the logo, along x + y = k

export const ALL = W + H;
/// What lies before the cut (`side` -1, towards the upper left) or behind it.
export const cutPath = (k, side = -1, far = 4000) => side < 0 ? poly([[k + far, -far], [k - ALL - far, ALL + far], [-far * 2, ALL + far], [-far * 2, -far]]) : poly([[k + far, -far], [k - ALL - far, ALL + far], [W + far * 2, ALL + far], [W + far * 2, -far]]);
/// The edge of light on a cut that moves or has just been made.
export function edge(c, k, a, tint = SKY, wide = 1) {
  if (a <= .002) return;
  c.save(); c.translate(k / 2, k / 2); c.rotate(-Math.PI / 4); c.globalAlpha *= clamp(a);
  const long = 1900;
  for (const [h, p] of [[150 * wide, .34], [34 * wide, .8]]) { const g = c.createLinearGradient(0, -h, 0, h); g.addColorStop(0, col(tone(tint, .7), 0)); g.addColorStop(.5, col(tone(tint, .3), p)); g.addColorStop(1, col(tone(tint, .7), 0)); c.fillStyle = g; c.fillRect(-long, -h, long * 2, h * 2); }
  c.fillStyle = '#fff'; c.fillRect(-long, -2.4 * wide, long * 2, 4.8 * wide); c.restore();
}
/// Draws `what` cut in two halves that have slid apart by `gap` and past each other by `slip`.
export function halves(c, k, gap, slip, what) {
  if (gap < .3 && Math.abs(slip) < .3) return what(c);
  const n = Math.SQRT1_2;
  [-1, 1].forEach(s => { c.save(); c.translate(s * (gap * n - slip * n), s * (gap * n + slip * n)); c.clip(cutPath(k, s)); what(c, s); c.restore(); });
}
/// Words that arrive as two blades: the upper half from the right, the lower one from the left. They
/// leave the same way. `from` and `to` are beats.
export function say(c, t, l, cy, from, to, { cx = CX, ink = PAPER, tint = SKY, reach = 900, x = mid(l, cx) } = {}) {
  const p = go(t, from, .30), q = go(t, to, .26); if (p <= 0 || q > .985) return;
  const y = base(l.size, cy), cut = y - l.size * .27, off = (1 - p) * reach - q * reach * 1.2, a = clamp(since(t, from) / .05) * (1 - q * 1.5), cool = inv(.06, .5, since(t, from));
  const style = cool >= 1 ? col(ink) : col(mix3(tone(tint, .2), ink, smooth(cool)));
  if (Math.abs(off) < .4) return type(c, l, x, y, style, a);
  [[off, 0, cut], [-off, cut, H * 2]].forEach(([d, top, end]) => clipped(c, rr(-W, top - (top ? 0 : H), W * 3, end - top + (top ? 0 : H), 0), c => type(c, l, x + d, y, style, a)));
}

// ---- the logo: two blades

const BLADE = [[83.31, 65.52], [212, 65.52], [212, 79.79], [178.36, 113.52], [106.19, 113.52], [77.43, 142.36], [44, 142.36], [44, 105.24]].map(([x, y]) => [x - 128, y - 128]);
/// The logo round 0, 0 in its own measure (168 wide). `p` 0 is a block `w` by `h`, 1 the logo.
export function blades(p, w = 60, h = 100) {
  const a = [-w / 2, -h / 2], b = [w / 2, -h / 2], d = [-w / 2, h / 2], on = u => [mix(b[0], d[0], u), mix(b[1], d[1], u)];
  const from = [a, b, b, on(.36), on(.5), on(.64), d, a], one = BLADE.map(([x, y], i) => [mix(from[i][0], x, p), mix(from[i][1], y, p)]);
  return [poly(one), poly(one.map(([x, y]) => [-x, -y]))];
}
export const inLogo = (() => { const hits = pts => (x, y) => { let c = false; for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) { const [a, b] = pts[i], [d, e] = pts[j]; if (b > y !== e > y && x < (d - a) * (y - b) / (e - b) + a) c = !c; } return c; }; const h = hits(BLADE); return (x, y) => h(x, y) || h(-x, -y); })();
/// The app's icon, `s` wide. `box` is how much of its black tile is there.
export function icon(c, x, y, s, p = 1, box = 1, ink = WHITE) {
  at(c, x, y, s / 256, c => {
    if (box > 0) { fill(c, rr(-118.5, -118.5, 237, 237, 56), '#000', box); stroke(c, rr(-118.5, -118.5, 237, 237, 56), col(hex(0x3A4048)), 3, box); }
    blades(p).forEach(b => fill(c, b, col(ink)));
  });
}

// ---- the app's themes, worked out as in src/theme.rs

const BUILT_IN = [
  ['Swishell Black', 0x000000, 0xE6E6E6, 0x18B0E8, 0xFF7B72, 0xCDFAA8, 0xFFF0BC, 0xBDE0FF], ['Swishell Night', 0x0E1318, 0xDCE3EA, 0x4CC2FF, 0xFF7F7A, 0xB3F0AD, 0xFFE7A8, 0xA9D3FF], ['Swishell Light', 0xFFFFFF, 0x1D2329, 0x0072B8, 0xC4262E, 0x1A7F37, 0x8A5A00, 0x0A5FC4], ['Ember', 0x14100E, 0xEDE3DA, 0xFF8A3D, 0xFF6B5E, 0xD0E495, 0xFFDA97, 0xB3CEE9],
  ['Moss', 0x0C120E, 0xDDE8DF, 0x5FD38D, 0xF2777A, 0xA8E8B0, 0xF2E0A2, 0xAAD0F0], ['High Contrast', 0x000000, 0xFFFFFF, 0x3FF2FF, 0xFF6A6A, 0x8CFF8C, 0xFFFF8C, 0xB2D1FF], ['Catppuccin Mocha', 0x1E1E2E, 0xCDD6F4, 0x89B4FA, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA], ['Catppuccin Latte', 0xEFF1F5, 0x4C4F69, 0x1E66F5, 0xD20F39, 0x307820, 0x8F5B13, 0x1E66F5],
  ['Dracula', 0x282A36, 0xF8F8F2, 0xBD93F9, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF], ['Gruvbox Dark', 0x282828, 0xEBDBB2, 0xFE8019, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598], ['Nord', 0x2E3440, 0xD8DEE9, 0x88C0D0, 0xD88B93, 0xA3BE8C, 0xEBCB8B, 0x9DB7D1], ['One Dark', 0x282C34, 0xABB2BF, 0x61AFEF, 0xE68991, 0x98C379, 0xE5C07B, 0x61AFEF],
  ['Rosé Pine', 0x191724, 0xE0DEF4, 0xC4A7E7, 0xEB6F92, 0x6497A9, 0xF6C177, 0x9CCFD8], ['Solarized Dark', 0x002B36, 0x93A1A1, 0x268BD2, 0xE97573, 0xA3B240, 0xCBAC40, 0x839496], ['Solarized Light', 0xFDF6E3, 0x586E75, 0x268BD2, 0xC72D2B, 0x657500, 0x886600, 0x1D6A9F], ['Tokyo Night', 0x1A1B26, 0xC0CAF5, 0x7AA2F7, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7],
];
export const THEMES = BUILT_IN.map(([name, back, text, accent, red, green, yellow, blue]) => {
  const [b, x, a, r, g, y, u] = [back, text, accent, red, green, yellow, blue].map(hex), light = c => .2126 * c[0] ** 2.2 + .7152 * c[1] ** 2.2 + .0722 * c[2] ** 2.2, dark = light(b) < .18;
  const contrast = (p, q) => { const [i, j] = [light(p) + .05, light(q) + .05]; return Math.max(i, j) / Math.min(i, j); }, tint = least => { for (let i = 1; i <= 16; i++) { const c = mix3(b, x, i / 16); if (contrast(c, b) >= least) return c; } return x; }, step = v => mix3(b, x, v / 256);
  return { name, dark, back: b, text: x, accent: a, red: r, green: g, yellow: y, blue: u, white: mix3(x, dark ? WHITE : BLACK, .78), grey: tint(6), faint: tint(4.2), line: step(dark ? 30 : 34), edge: step(dark ? 56 : 62), active: step(dark ? 28 : 22), card: step(dark ? 15 : 10), on: light(a) > .18 ? BLACK : WHITE, picked: mix3(b, a, .34), fail: mix3(b, r, .10), orange: hex(dark ? 0xFFA94D : 0xB4600A) };
});
export const T0 = THEMES[0];

// ---- a space with depth: pictures on planes and curves, seen by a camera

const FAR = 1500;
export const space = (() => {
  const cv = document.createElement('canvas'); let gl, prog, at_, buf, eye;
  function start() {
    cv.width = Math.round(W * S); cv.height = Math.round(H * S);
    gl = cv.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true, preserveDrawingBuffer: true });
    const sh = (k, s) => { const x = gl.createShader(k); gl.shaderSource(x, s); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw gl.getShaderInfoLog(x); return x; };
    prog = gl.createProgram();
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, `#version 300 es
in vec4 p;in vec2 q;in vec2 k;out vec2 uv;out vec2 ka;void main(){gl_Position=p;uv=q;ka=k;}`));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, `#version 300 es
precision highp float;uniform sampler2D t;uniform vec4 flat_;in vec2 uv;in vec2 ka;out vec4 o;
void main(){vec4 c=texture(t,uv);c.rgb=mix(c.rgb,flat_.rgb*c.a,flat_.a)*ka.x;o=c*ka.y;}`));
    ['p', 'q', 'k'].forEach((n, i) => gl.bindAttribLocation(prog, i, n)); gl.linkProgram(prog); gl.useProgram(prog); at_ = gl.getUniformLocation(prog, 'flat_');
    buf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buf); [[0, 4, 0], [1, 2, 16], [2, 2, 24]].forEach(([i, n, o]) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, n, gl.FLOAT, false, 32, o); });
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.viewport(0, 0, cv.width, cv.height);
  }
  function upload(p) {
    if (p.tex) return p.tex;
    const x = p.tex = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, x); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, p.canvas); gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, p.repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE);
    const e = gl.getExtension('EXT_texture_filter_anisotropic'); if (e) gl.texParameterf(gl.TEXTURE_2D, e.TEXTURE_MAX_ANISOTROPY_EXT, 16);
    p.canvas.width = p.canvas.height = 1; return x;
  }
  const turn = ([x, y, z], rx, ry, rz) => { let a = Math.cos(rz), b = Math.sin(rz); [x, y] = [x * a - y * b, x * b + y * a]; a = Math.cos(rx); b = Math.sin(rx); [y, z] = [y * a - z * b, y * b + z * a]; a = Math.cos(ry); b = Math.sin(ry); return [x * a + z * b, y, -x * b + z * a]; };
  /// `f(u, v)` tells where a place of the picture is. x runs right, y down and z away; at z 0 a
  /// pixel is a pixel.
  function mesh(p, f, { nu = 1, nv = 1, a = 1, k = 1, uv = (u, v) => [u, v], flat = null } = {}) {
    if (a <= .002) return;
    const near = (u, v) => { const q = f(u, v); let r = [q[0] - (eye.x || 0), q[1] - (eye.y || 0), q[2] - (eye.z || 0)]; r = turn(r, 0, eye.ry || 0, 0); r = turn(r, eye.rx || 0, 0, 0); r = turn(r, 0, 0, eye.rz || 0); const w = (FAR + r[2]) / FAR, [s, m] = uv(u, v), li = typeof k === 'function' ? k(u, v, r[2]) : k, al = typeof a === 'function' ? a(u, v, r[2]) : a; return [r[0] / CX, -r[1] / CY, 0, w, s, m, li, clamp(al)]; };
    const grid = []; for (let i = 0; i <= nv; i++) for (let j = 0; j <= nu; j++) grid.push(near(j / nu, i / nv));
    const out = new Float32Array(nu * nv * 6 * 8); let n = 0; const put = i => { out.set(grid[i], n); n += 8; };
    for (let i = 0; i < nv; i++) for (let j = 0; j < nu; j++) { const o = i * (nu + 1) + j; [o, o + 1, o + nu + 1, o + 1, o + nu + 2, o + nu + 1].forEach(put); }
    gl.bindTexture(gl.TEXTURE_2D, upload(p)); gl.uniform4f(at_, ...(flat || [0, 0, 0, 0])); gl.bufferData(gl.ARRAY_BUFFER, out, gl.STREAM_DRAW); gl.drawArrays(gl.TRIANGLES, 0, out.length / 8);
  }
  /// A flat picture. `x, y, z` is where its anchor (`ax, ay`, the middle) stands.
  function card(p, { x = CX, y = CY, z = 0, w = p.w, h = p.h, rx = 0, ry = 0, rz = 0, ax = .5, ay = .5, ...o } = {}) { mesh(p, (u, v) => { const [a, b, d] = turn([(u - ax) * w, (v - ay) * h, 0], rx, ry, rz); return [a + x - CX, b + y - CY, d + z]; }, o); }
  return { show(c, camera, what) { if (!gl) start(); eye = camera; gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); what({ mesh, card }); c.drawImage(cv, 0, 0, W, H); } };
})();
/// A picture for that space, `k` times as fine as it is large.
export function plate(w, h, k, draw, repeat = false) { const canvas = document.createElement('canvas'); canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); const c = canvas.getContext('2d'); c.scale(k, k); draw(c, w, h); return { canvas, w, h, repeat }; }
export const once = make => { let v; return () => v ??= make(); };
