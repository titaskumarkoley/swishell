// The app as the film shows it, drawn after src/view.rs: sizes are the app's own, and the pictures
// are made as large as a scene needs them.
import * as K from './kit.js';
const { T0, col, mix3, rr, rect, fill, stroke, word, line, type, CELL, dice } = K;
export const TOP = 41, SIDE = 16, MONO = 14, ROW = 17.6;
const glyph = (c, g, x, y, size, style, a = 1) => word(c, g, x, y, size, style, { fam: 'icon', a });

/// Text of a terminal: a list of `[text, colour name, bold]`.
export function mono(c, runs, x, y, T = T0, size = MONO, a = 1) {
  for (const [s, k = 'text', bold] of runs) { word(c, s, x, y, size, col(T[k] || k), { fam: 'mono', weight: bold ? 700 : 400, a }); x += s.length * CELL * size; }
  return x;
}
/// How high a block with `n` lines of output is.
export const tall = n => 52 + n * ROW + (n ? 6 : 0);
/// One command with its output, from its line above to its end.
export function block(c, x, y, w, b, T = T0, { over = 0 } = {}) {
  const h = tall(b.out.length);
  rect(c, x, y, w, 1, col(b.fail ? T.fail : T.line));
  if (b.fail) { rect(c, x, y, w, h, col(T.fail)); rect(c, x, y, 3, h, col(T.red)); }
  let q = x + SIDE; const g = col(T.grey);
  q += word(c, b.dir || '~\\shop-api', q, y + 20, 12, g) + 11;
  if (b.branch !== '') { q += word(c, '\uE0A0', q, y + 20, 12, g, { fam: 'mono' }) + 3; q += word(c, b.branch || 'main', q, y + 20, 12, g) + 12; }
  if (b.took) q += word(c, b.took, q, y + 20, 12, g) + 11;
  if (b.fail) { const l = line('Exit code 1', 12, 400, 'text'); fill(c, rr(q, y + 6, l.w + 12, 19, 4), col(mix3(T.back, T.red, .26))); type(c, l, q + 6, y + 20, col(T.red)); }
  mono(c, [[b.cmd, 'white', 1]], x + SIDE, y + 38, T);
  b.out.forEach((r, i) => mono(c, r, x + SIDE, y + 38 + 21 + i * ROW, T));
  if (over) tools(c, x + w - 16, y + 3, T, over);
  return h;
}
/// The buttons on a block, their right end at `x`. `over` 2 is the first one under the pointer.
export function tools(c, x, y, T = T0, over = 1) {
  const p = rr(x - 92, y, 92, 34, 7); fill(c, p, col(T.card)); stroke(c, p, col(T.edge), 1);
  if (over === 2) fill(c, rr(x - 88, y + 4, 27, 26, 4), col(T.active));
  ['\uE8C8', '\uE72C', '\uE712'].forEach((g, i) => glyph(c, g, x - 82 + i * 29, y + 24, 15, col(over === 2 && !i ? T.white : T.grey)));
}
export function chip(c, x, y, text, icon, T = T0, tint = T.blue, more = '') {
  const l = line(text, 13, 400, 'text'), m = more ? line(more, 12, 400, 'text').w + 7 : 0, w = l.w + 42 + m, p = rr(x, y, w, 24, 4);
  fill(c, p, col(T.back)); stroke(c, p, col(T.edge), 1);
  if (icon === '\uE0A0') word(c, icon, x + 11, y + 17, 14, col(T.green), { fam: 'mono' }); else glyph(c, icon, x + 10, y + 18.5, 13.5, col(tint));
  type(c, l, x + 31, y + 17, col(T.text)); if (more) word(c, more, x + 31 + l.w + 7, y + 17, 12, col(T.grey));
  return w + 8;
}
/// The place where one types, 60 high: chips, the line, and a cursor behind it.
export function prompt(c, x, y, w, { runs = [], ghost = '', chips = [['~\\shop-api', '\uE8B7'], ['main', '\uE0A0', '±1']], shell = 'Windows PowerShell', cursor = 1 } = {}, T = T0) {
  rect(c, x, y, w, 1, col(T.line)); let q = x + SIDE;
  for (const [s, i, m, tint] of chips) q += chip(c, q, y + 11, s, i, T, tint || T.blue, m);
  if (shell) word(c, shell, x + w - SIDE, y + 28, 12, col(T.faint), { align: 1 });
  q = mono(c, runs, x + SIDE, y + 55, T); if (ghost) mono(c, [[ghost, 'faint']], q, y + 55, T);
  if (cursor) rect(c, q, y + 42, 2, 17, col(T.accent));
}
/// The title bar over the whole width: tabs are `[name, active, tint]`.
export function title(c, w, tabs, T = T0, back = T.back) {
  rect(c, 0, 0, w, TOP, col(back)); rect(c, 0, TOP - 1, w, 1, col(T.line)); let x = 8;
  for (const [s, on, tint] of tabs) {
    if (on) { const p = rr(x, 4, 208, 32, 5); fill(c, p, col(tint ? mix3(T.back, tint, .22) : T.active)); stroke(c, p, col(tint ? mix3(T.back, tint, .55) : T.edge), 1); }
    glyph(c, '\uE756', x + 12, 26, 13, col(tint || (on ? T.white : T.grey))); word(c, s, x + 35, 25, 12.5, col(on ? T.white : T.grey)); if (on) glyph(c, '\uE8BB', x + 186, 24.5, 9, col(T.grey)); x += 212;
  }
  glyph(c, '\uE710', x + 9, 26, 13, col(T.grey)); glyph(c, '\uE70D', x + 40, 25, 10, col(T.grey));
  [['\uE721', 208, 14], ['\uE713', 171, 14], ['\uE921', 120, 10], ['\uE922', 74, 10], ['\uE8BB', 28, 10]].forEach(([g, r, s]) => glyph(c, g, w - r, 26, s, col(T.text)));
}
/// The completion menu, 262 wide without its text on the right. Rows are `[option, text]`.
export function menu(c, x, y, rows, at, T = T0, { w = 210, side = 300, kind = '\uE7C1', hit = '' } = {}) {
  const h = rows.length * 24 + 8, p = rr(x, y, w + side, h, 7);
  fill(c, p, col(T.card)); stroke(c, p, col(T.edge), 1); rect(c, x + w, y + 1, 1, h - 2, col(T.line));
  rows.forEach(([o], i) => {
    const on = i === at, q = y + 4 + i * 24; if (on) fill(c, rr(x + 4, q, w - 8, 24, 4), col(T.picked));
    if (rows[i][1] === 'branch') word(c, '\uE0A0', x + 14, q + 17, 14, col(on ? T.white : T.grey), { fam: 'mono' }); else glyph(c, kind, x + 12, q + 17, 13, col(on ? T.white : T.grey)); mono(c, [[o, on ? 'white' : 'text']], x + 34, q + 17, T, 13.5); if (hit) mono(c, [[hit, 'accent']], x + 34, q + 17, T, 13.5);
  });
  mono(c, [[rows[at][0], 'white', 1]], x + w + 14, y + 21, T, 13.5);
  const l = line(rows[at][1], 13, 400, 'text'); let s = '', row = 0;
  for (const g of l.words) { const next = s ? s + ' ' + g.s : g.s; if (line(next, 13, 400, 'text').w > side - 28) { word(c, s, x + w + 14, y + 42 + row++ * 18, 13, col(T.grey)); s = g.s; } else s = next; }
  word(c, s, x + w + 14, y + 42 + row * 18, 13, col(T.grey));
  return h;
}
export function server(c, x, y, s, tint) { for (const d of [0, .52]) { stroke(c, rr(x, y + d * s, s, s * .40, s * .07), col(tint), s * .085); rect(c, x + s * .17, y + (d + .16) * s, s * .16, s * .085, col(tint)); } }
export function pointer(c, x, y, press = 0, a = 1, k = 2.5) {
  K.faded(c, a, c => K.at(c, x, y, k * (1 - .10 * press), c => {
    const p = K.poly([[0, 0], [0, 15.6], [3.9, 12.1], [6.6, 18.2], [9.2, 17.1], [6.5, 11.1], [11.6, 11.1]]);
    K.soft(c, 6, c => K.at(c, 1.5, 3, 1, c => fill(c, p, '#000', .55))); fill(c, p, '#fff'); stroke(c, p, '#000', .9);
  }));
}
/// A key of a keyboard, `down` from 0 to 1.
export function keycap(c, x, y, w, h, label, down, T = T0) {
  const lift = 14 * (1 - down), r = 22; fill(c, rr(x - w / 2, y - h / 2 + 14, w, h, r), col([.05, .055, .06])); stroke(c, rr(x - w / 2, y - h / 2 + 14, w, h, r), col(T.edge), 2);
  const p = rr(x - w / 2, y - h / 2 - lift + 14, w, h, r), g = c.createLinearGradient(0, y - h / 2, 0, y + h / 2); g.addColorStop(0, col(mix3([.17, .18, .19], T.accent, down * .8))); g.addColorStop(1, col(mix3([.10, .105, .11], T.accent, down * .55)));
  fill(c, p, g); stroke(c, p, col(mix3(T.edge, K.WHITE, .25 + .5 * down)), 2); const l = line(label, h * .36, 600, 'text'); type(c, l, K.mid(l, x), K.base(h * .36, y - lift + 14), '#fff');
}

// ---- what stands in the blocks

export const G = 'green', R = 'red', Y = 'yellow', D = 'grey';
export const BLOCKS = [
  { cmd: 'git status --short', took: '67 ms', out: [[[' M', R], [' src/price.js']]] },
  { cmd: 'npm install', took: '4.1 s', out: [[['added 212 packages in 4s']]] },
  { cmd: 'node --version', took: '41 ms', out: [[['v24.19.0']]] },
  { cmd: 'git pull', took: '612 ms', out: [[['Already up to date.']]] },
  { cmd: 'npm test', took: '821 ms', fail: 1, out: [[['✓', G], [' cart keeps its items '], ['4 ms', D]], [['✓', G], [' order needs an address '], ['2 ms', D]], [['✗', R], [' price is rounded '], ['3 ms', D]], [['  expected 12.35, got 12.345', R]], [['  at '], ['src/price.js:18:9', D]]] },
];
export const PASS = { cmd: 'npm test', took: '804 ms', out: [[['✓', G], [' cart keeps its items '], ['4 ms', D]], [['✓', G], [' order needs an address '], ['2 ms', D]], [['✓', G], [' price is rounded '], ['3 ms', D]], [['3 passed', G]]] };
export const LOG = { cmd: 'git log --oneline -3', took: '93 ms', out: [[['1315992', Y], [' Round prices']], [['9b1424c', Y], [' Check addresses']], [['5b82099', Y], [' Add the cart']]] };
/// Lines of a wall of text that nobody reads.
export function noise(i) {
  const d = n => dice(i * 7.3 + n), pick = (a, n) => a[Math.floor(d(n) * a.length)], num = (n, m) => String(Math.floor(d(n) * m)), pkg = pick(['express', 'lodash', 'webpack', 'chalk', 'semver', 'glob', 'acorn', 'rollup', 'esbuild', 'postcss', 'terser', 'ajv'], 1), file = pick(['cart', 'price', 'orders', 'routes', 'server', 'search', 'mail', 'stock', 'users', 'index'], 2);
  return pick([
    `npm http fetch GET 200 https://registry.npmjs.org/${pkg} ${num(3, 900)}ms (cache revalidated)`, `[${10 + i % 12}:${10 + i % 49}:${num(4, 49)}] INFO  src/${file}.js compiled in ${num(5, 400)} ms, ${num(6, 90)} modules`, `    at Object.<anonymous> (node_modules/${pkg}/lib/${file}.js:${num(3, 900)}:${num(4, 60)})`,
    `npm warn deprecated ${pkg}@${num(3, 9)}.${num(4, 20)}.${num(5, 9)}: this version is no longer supported`, `> shop-api@2.4.0 build`, `  ok ${num(3, 400)} ${file} keeps its state after a reload (${num(4, 80)}ms)`, `DEBUG pool: connection ${num(3, 64)} acquired, ${num(4, 30)} waiting, ${num(5, 90)} idle`,
    `asset ${file}.${num(3, 99999)}.js ${num(4, 300)} KiB [emitted] [immutable] [minimized] (name: ${pkg})`, `GET /api/${file}?page=${num(3, 40)} 200 ${num(4, 90)}.${num(5, 999)} ms - ${num(6, 9000)}`, `audited ${num(3, 900)} packages in ${num(4, 9)}s, ${num(5, 80)} are looking for funding`,
  ], 0);
}
