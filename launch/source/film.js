// The film, from beat to beat. Every scene is a function of time and draws all of its picture.
import * as K from './kit.js';
import * as U from './ui.js';
import * as Q from './cues.js';
const { W, H, CX, CY, ALL, T0, THEMES, SKY, FIRE, WHITE, BLACK, PAPER, hex, sec, clamp, mix, mix3, smooth, inOut, spring, since, go, hit, inv, dice, col, grey, rect, rr, poly, fill, stroke, at, faded, clipped, soft, line, mid, base, type, word, glow, shade, cutPath, edge, halves, say, blades, icon, inLogo, space, plate, once, CELL } = K;
export const SECONDS = sec(Q.END);
const show = (s, size = 132) => line(s, size, 600);
const last = (list, n) => { let i = -1; while (i + 1 < list.length && list[i + 1] <= n) i++; return i; };
const typed = (keys, t) => keys.reduce((s, [b, k]) => since(t, b) >= 0 ? s + k : s, '');
/// Streaks of light that fly along the cuts.
function streaks(c, t, a, seed, tint = SKY) {
  if (a <= .01) return;
  for (let i = 0; i < 16; i++) {
    const v = 2600 + 4200 * dice(seed + i), k = ((dice(seed + i * 3) * 5200 + t * v) % 5200) - 1100, side = (dice(i * 5 + seed) - .5) * 1900, L = 300 + 700 * dice(i * 9 + seed), h = 1.5 + 2 * dice(i * 7);
    c.save(); c.translate(k / 2 + side, k / 2 - side); c.rotate(-Math.PI / 4); const g = c.createLinearGradient(-L, 0, L, 0); g.addColorStop(0, col(K.tone(tint, .5), 0)); g.addColorStop(.5, col(K.tone(tint, .3 + .4 * dice(i)), a)); g.addColorStop(1, col(K.tone(tint, .5), 0)); c.fillStyle = g; c.fillRect(-L, -h, 2 * L, 2 * h); c.restore();
  }
}

// ---- 0: a cursor, so close that one sees nothing else

const BIG = 236, STEP = BIG * CELL;
function opening(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const now = Q.KEYS.filter(k => since(t, k[0]) >= 0), shown = Q.KEYS.reduce((v, [b]) => v + spring(since(t, b), .12), 0), kick = Math.max(0, ...Q.KEYS.map(([b]) => hit(t, b, .11))), side = now.length % 2 ? 1 : -1, z = Math.min(mix(2.5, .80, smooth(t / sec(4))), .80 * 8 / Math.max(1, shown)) * (1 + .05 * kick);
  glow(c, CX, CY + 60, 1100, 620, SKY, .10 + .30 * kick);
  at(c, CX, CY, z, c => now.forEach(([b, k], i) => { const p = spring(since(t, b), .14, .7); type(c, line(k, BIG, 700, 'mono'), (i - shown) * STEP, BIG * .36, col(mix3(K.tone(SKY, .1), i < 3 ? T0.green : T0.text, inv(0, .22, since(t, b)))), clamp(p * 3)); }), side * .012 * kick);
  const w = STEP * z * (1 + .10 * kick), h = BIG * 1.16 * z * (1 - .06 * kick);
  fill(c, rr(CX, CY - h / 2, w, h, 0), col(mix3(T0.accent, WHITE, kick * .5)));
}

// ---- 4: what comes out is a wall

const WALL = once(() => plate(3200, 2400, 1.2, c => { for (let i = 0; i < 80; i++) for (const x of [0, 1660]) { const s = dice(i * 3 + x), n = i * 2 + (x ? 1 : 0); word(c, `${U.noise(n)}   ${U.noise(n + 400)}   ${U.noise(n + 900)}`.slice(0, 116), x + 20, i * 30 + 22, 22, col(s > .92 ? [1, .42, .38] : s > .84 ? [.45, .78, .95] : mix3([.45, .48, .52], [.86, .89, .93], dice(i + x))), { fam: 'mono' }); } }, true));
function wall(c, t) {
  const d = Math.max(0, since(t, 4)), run = 700 * d + 1500 * d ** 2.8, come = go(t, 4, .5), push = smooth(d / 1.72);
  space.show(c, { z: mix(-500, 620, push), rz: -.13 * push, rx: .10 * push }, g => {
    const bent = (R, far, tall) => (u, v) => { const q = (u - .5) * 2.9; return [R * Math.sin(q), (v - .5) * tall, far + R * Math.cos(q) - R]; };
    g.mesh(WALL(), bent(1250, 900, 3400), { nu: 40, nv: 6, uv: (u, v) => [u * 1.45, v * 1.42 + run / 2400], k: (u, v, z) => clamp(1.5 - z / 2600, 0, 1.4) * come, a: (u, v) => smooth(v * 5) * smooth((1 - v) * 5) });
    g.mesh(WALL(), bent(900, 120, 2600), { nu: 40, nv: 6, uv: (u, v) => [u * .82 + .3, v * .8 + run * 1.7 / 2400 + .37], k: 1.5, a: (u, v) => .30 * push * smooth(Math.abs(u - .5) * 5 - .7) });
  });
}
const WALLTEXT = show('A wall of text.', 176);
function flood(c, t) {
  rect(c, 0, 0, W, H, '#000'); wall(c, t);
  // Enter: the line leaves, the cursor flattens into a flash, and everything comes out of it.
  const off = go(t, 4, .30), flat = go(t, 4, .16), gone = go(t, 4.3, .2), w = mix(STEP * .80, 2600, flat), h = mix(BIG * .93, 5, flat);
  if (off < .99) at(c, CX, CY - 1300 * off, .80, c => Q.KEYS.forEach(([, k], i) => type(c, line(k, BIG, 700, 'mono'), (i - 8) * STEP, BIG * .36, col(i < 3 ? T0.green : T0.text), 1 - off)));
  fill(c, rr(mix(CX, CX - 1300, flat), CY - h / 2, w, h, 0), col(mix3(T0.accent, WHITE, flat)), 1 - gone);
  shade(c, CX, CY, 1150, 360, .95 * go(t, 5, .3)); say(c, t, WALLTEXT, CY, 5, 99);
}

// ---- 8: one cut, and the wall is blocks

const BW = 640, BK = 2.5, ofBlock = (b, over) => plate(BW, U.tall(b.out.length), BK * 1.15, (c, w, h) => { rect(c, 0, 0, w, h, '#000'); U.block(c, 0, 0, w, b, T0, { over }); });
const PLATES = once(() => U.BLOCKS.map(b => ofBlock(b))), RED0 = once(() => ofBlock(U.BLOCKS[4], 1)), RED1 = once(() => ofBlock(U.BLOCKS[4], 2));
const EVERY = show('Every command is a block.'), WHEN = show('Red when it breaks.'), PRESS = 14.25;
function blocks(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const zoom = go(t, 12, .50, .9), shut = go(t, 15.1, .34), fire = go(t, 10.5, .3) * (1 - shut);
  glow(c, CX, H, 1500, 700, FIRE, .22 * fire * (1 + .8 * hit(t, 10.5, .4))); glow(c, CX, H, 1500, 600, SKY, .16 * go(t, 8, .3) * (1 - fire));
  const hs = U.BLOCKS.map(b => U.tall(b.out.length) * BK), ps = Q.LAND.map(b => go(t, b, .30, .74));
  space.show(c, { ry: .10 * Math.sin(t * 1.3) * (1 - zoom), rx: -.05 * (1 - zoom), z: 40 * Math.sin(t) }, g => {
    PLATES().forEach((p, i) => {
      if (ps[i] <= 0) return; let y = 1010; for (let j = i + 1; j < 5; j++) y -= (hs[j] + 10) * clamp(ps[j], 0, 1.1);
      const s = i % 2 ? 1 : -1, land = clamp(ps[i], 0, 1.2), red = i === 4;
      const o = { x: CX + s * 500 * (1 - land), y: mix(y - hs[i] / 2 + (1 - land) * 330, 640, red ? zoom : 0) - (red ? 0 : 1100 * zoom), z: -950 * (1 - land), rx: 1.1 * (1 - land), rz: s * .30 * (1 - land), w: BW * BK, h: hs[i], a: clamp(land * 5) * (red ? 1 : (1 - zoom) * smooth((y - hs[i] / 2 - 250) / 130)), k: 1 + .8 * hit(t, Q.LAND[i], .16), flat: [...(red ? FIRE : SKY)[1], .75 * hit(t, Q.LAND[i], .11)] };
      if (red) { const k = mix(1, 1.08, zoom); o.w = mix(o.w * k, 118, shut); o.h = mix(o.h * k, 196, shut); o.y = mix(o.y, CY, shut); o.ry = -.16 * zoom * (1 - go(t, 13.2, .5)); o.flat = [1, 1, 1, smooth(shut * 1.3 - .3)]; o.k = mix(o.k, 1, shut); p = since(t, 13.6) < 0 ? p : since(t, 14) < 0 ? RED0() : RED1(); }
      g.card(p, o);
    });
  });
  // What was copied leaves as a ring.
  const ring = go(t, PRESS, .5); if (ring > 0 && ring < .99) stroke(c, rr(CX - BW * BK * .54 - 90 * ring, 640 - hs[4] * .54 - 90 * ring, BW * BK * 1.08 + 180 * ring, hs[4] * 1.08 + 180 * ring, 30 * ring), '#fff', 5, 1 - ring);
  say(c, t, EVERY, 150, 9.5, 11.9); say(c, t, WHEN, 172, 12.35, 14.95, { tint: FIRE });
  const by = go(t, 13.1, .5), away = go(t, 14.7, .34), press = go(t, PRESS, .08) - go(t, PRESS + .3, .2), right = CX + BW * BK * 1.08 / 2;
  U.pointer(c, mix(mix(1500, right - (16 + 78) * BK * 1.08, by), 2100, away), mix(mix(1200, 640 - hs[4] * 1.08 / 2 + 22 * BK * 1.08, by), 1250, away), press);
  if (since(t, 8) < 1.1) { const p = go(t, 8, .62); if (p < .995) halves(c, ALL / 2, 1750 * p, 420 * p, c => { rect(c, 0, 0, W, H, '#000'); wall(c, sec(8)); shade(c, CX, CY, 1150, 360, .95); type(c, WALLTEXT, mid(WALLTEXT, CX), base(176, CY), col(PAPER)); }); edge(c, ALL / 2, hit(t, 8, .22), SKY, 1.5); }
}

// ---- 16: two blades, and its name

const NAME = show('Swishell', 236), TILE = 292, GAP = 56, WIDE = TILE * .926 + GAP + NAME.right - NAME.left, IX = CX - WIDE / 2 + TILE * .463, NX = IX + TILE * .463 + GAP - NAME.left;
const tile = (c, box) => { if (box > 0) { fill(c, rr(-118.5, -118.5, 237, 237, 56), '#000', box); stroke(c, rr(-118.5, -118.5, 237, 237, 56), col(hex(0x3A4048)), 3, box); } };
function naming(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const p = go(t, 16, .46, .66), box = go(t, 16.35, .3), move = go(t, 16.6, .46, .88) - go(t, 19.7, .30), dive = clamp(since(t, 20) / sec(1)), z = Math.exp(4.35 * dive ** 1.7) * (1 + .05 * hit(t, 16, .2)), x = mix(CX, IX, move);
  glow(c, x, CY + 150, 1200, 480, SKY, (.20 + .40 * hit(t, 16, .5) + .16 * Math.max(hit(t, 17, .3), hit(t, 18, .3), hit(t, 19, .3))) * (1 - dive));
  streaks(c, t, .5 * hit(t, 16, .5) + .55 * dive, 3); edge(c, ALL / 2, hit(t, 16, .14), SKY, .8);
  say(c, t, NAME, CY + 4, 16.85, 19.65, { x: NX, reach: 700 });
  // At the end the camera flies through the gap between the blades.
  at(c, x, CY, z * TILE / 256, c => { tile(c, box * (1 - smooth(dive * 5))); blades(p, 118 * 256 / TILE, 196 * 256 / TILE).forEach(b => fill(c, b, '#fff')); });
}

// ---- 21: it finishes the line

const LS = 94, FULL = 'git switch fix/rounding', LX = CX - FULL.length * LS * CELL / 2, LY = 590, YOURS = show('It finishes your line.');
const coded = (c, s, x, y, size, a, tint) => { const cut = s.indexOf(' '); type(c, line(s.slice(0, cut), size, 400, 'mono'), x, y, tint || col(T0.green), a); type(c, line(s.slice(cut), size, 400, 'mono'), x + cut * size * CELL, y, tint || col(T0.text), a); };
function finishing(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const kick = Math.max(0, ...Q.HALF.map(([b]) => hit(t, b, .08))), down = go(t, Q.TAB, .07) - go(t, Q.TAB + .35, .22), bang = hit(t, Q.TAB, .3), fly = go(t, 24.4, .30), run = inOut(since(t, Q.TAB) / .17, 2), n = Q.HALF.reduce((v, [b]) => v + spring(since(t, b), .08), 0), z = mix(1.5, 1, go(t, 21, .8)) * (1 + .05 * bang + .008 * kick), end = LX + mix(n, FULL.length, run) * LS * CELL, lean = run > 0 && run < 1 ? 40 : 0;
  glow(c, CX, 900, 1300, 560, SKY, .12 + .45 * bang); streaks(c, t, .5 * bang, 40);
  c.save(); c.translate(CX, CY - 1250 * fly); c.scale(z, z); c.rotate(-.05 * (1 - go(t, 21, .9))); c.translate(-CX, -CY);
  // What is still to come is grey, and becomes real where the light has passed.
  clipped(c, poly([[end + lean, LY - 110], [W * 2, LY - 110], [W * 2, LY + 60], [end - lean, LY + 60]]), c => type(c, line(FULL, LS, 400, 'mono'), LX, LY, grey(.38), smooth(since(t, 21) / .15)));
  clipped(c, poly([[LX - 20, LY + 60], [LX - 20, LY - 110], [end + lean, LY - 110], [end - lean, LY + 60]]), c => { coded(c, FULL, LX, LY, LS, 1); if (run > 0) coded(c, FULL, LX, LY, LS, hit(t, Q.TAB, .16), '#fff'); });
  rect(c, end + 3, LY - 78, 7, 98, col(T0.accent));
  if (lean) { const g = c.createLinearGradient(end - 260, 0, end + 30, 0); g.addColorStop(0, col(T0.accent, 0)); g.addColorStop(1, col([.8, .95, 1], .9)); c.fillStyle = g; c.fillRect(end - 260, LY - 80, 270, 104); }
  const cap = go(t, 22, .34, .8) - go(t, 24, .24); if (cap > 0) { glow(c, CX, 862, 420, 180, SKY, .7 * down); faded(c, cap, c => U.keycap(c, CX, 850 + 120 * (1 - cap), 230, 132, 'Tab', down)); }
  c.restore();
  say(c, t, YOURS, 236, 21.75, 24.35);
}

// ---- 24.75: every tool one knows

const TOOLS = [['git', 'Distributed version control system'], ['docker', 'A self-sufficient runtime for containers'], ['npm', 'Node package manager'], ['cargo', 'CLI Interface for Cargo'], ['terraform', 'Terraform CLI'], ['ffmpeg', 'Play, record, convert, and stream audio and video'], ['python', 'Run the python interpreter'], ['curl', 'Transfer a URL'], ['helm', 'The Helm package manager for Kubernetes'], ['pnpm', 'Fast, disk space efficient package manager'], ['gcloud', 'Manage Google Cloud Platform resources'], ['go', 'Tool for managing Go source code'], ['deno', 'A modern JavaScript and TypeScript runtime'], ['rsync', 'File transfer program'], ['gh', 'GitHub’s CLI tool'], ['psql', 'Terminal-based front-end to PostgreSQL'], ['flutter', 'Run flutter command'], ['jq', 'Command-line JSON processor'], ['ssh', 'Log into a remote machine'], ['bun', 'A fast bundler, runtime and package manager'], ['dotnet', 'The dotnet cli'], ['gradle', 'Open-source build automation tool'], ['tar', 'Manipulating archive files'], ['ansible', 'Define and run a task against a set of hosts'], ['pip', 'Python package manager'], ['rustup', 'The Rust toolchain installer'], ['winget', 'Installs programs on Windows'], ['pm2', 'Daemon process manager'], ['wget', 'A non-interactive network retriever'], ['php', 'Run the PHP interpreter'], ['mvn', 'Java based project management tool'], ['eslint', 'Pluggable JavaScript linter'], ['stripe', 'CLI interface for Stripe.com'], ['yarn', 'Manage packages and run scripts']];
const ROWH = 128, DRUM = once(() => plate(1700, TOOLS.length * ROWH, .94, c => TOOLS.forEach(([n, d], i) => { word(c, n, 60, (i + .5) * ROWH + 25, 74, col(T0.green), { fam: 'mono', weight: 700 }); word(c, d, 1640, (i + .5) * ROWH + 13, 38, col(T0.grey), { align: 1 }); }), true));
const MANY = show('More than 700 tools.', 156);
function wheel(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const pos = Q.turned(t / K.BEAT), come = go(t, 24.75, .4), stop = go(t, 28, .22), bang = hit(t, 28, .35), out = go(t, 29.72, .2), R = 640, rows = TOOLS.length;
  glow(c, CX, CY, 1500, 560, SKY, .10 + .34 * bang);
  const band = 74 * (1 - stop); if (band > 1) fill(c, poly([[250 + band, CY - band], [1690 + band, CY - band], [1690 - band, CY + band], [250 - band, CY + band]]), col(T0.picked), .85 * come);
  space.show(c, { z: mix(-900, 0, come) - 260 * stop, rx: .10 * Math.sin(t * 2) * (1 - stop), ry: .07 * Math.sin(t * 1.7) }, g => g.mesh(DRUM(), (u, v) => { const q = (v - .5) * 2.7; return [(u - .5) * 1500, R * Math.sin(q), R - R * Math.cos(q)]; }, { nv: 44, uv: (u, v) => [u, (pos + .5 + (v - .5) * 2.7 * R / ROWH) / rows], k: (u, v) => { const q = Math.abs(v - .5) * 2.7 * R / ROWH; return Math.max(0, mix(1.25 - .27 * q, .34 * (1 - q * .2), stop)); }, a: (u, v) => smooth((.5 - Math.abs(v - .5)) * 7) * (1 - out) }));
  shade(c, CX, CY, 1300, 260, .8 * stop); edge(c, ALL / 2, hit(t, 28, .10), SKY, .7); streaks(c, t, .4 * bang, 80);
  say(c, t, MANY, CY, 27.92, 29.65);
}

// ---- 30: a cut on every beat

const LISTS = [
  ['docker run -', [['-d, --detach', 'Run container in background and print container ID'], ['-e, --env', 'Set environment variables'], ['--gpus', 'GPU devices to add to the container (‘all’ to pass all GPUs)'], ['-m, --memory', 'Memory limit'], ['--init', 'Run an init inside the container that forwards signals and reaps processes']], [0, 2]],
  ['cargo build -', [['--all-features', 'Activate all available features'], ['-r, --release', 'Build artifacts in release mode, with optimizations'], ['--locked', 'Require Cargo.lock is up to date'], ['--offline', 'Run without accessing the network'], ['--workspace', 'Build all packages in the workspace']], [1, 3]],
  ['terraform plan -', [['-destroy', 'If set, generates a plan to destroy all the known resources'], ['-out', 'The path to save the generated execution plan'], ['-target', 'A Resource Address to target. This flag can be used multiple times'], ['-var', 'Set a variable in the Terraform configuration'], ['-no-color', 'Disables output with coloring']], [2, 1]],
  ['git switch ', [['main', 'branch'], ['fix/rounding', 'branch'], ['feature/search', 'branch'], ['feature/checkout', 'branch'], ['-c, --create', 'Create a new branch']], [1, 2]],
];
const MENUS = once(() => LISTS.map(([cmd, rows, picks], n) => picks.map(i => plate(560, 214, 3.1, (c, w, h) => { rect(c, 0, 0, w, h, '#000'); U.prompt(c, 0, 150, w, { runs: [[cmd.split(' ')[0], 'green'], [cmd.slice(cmd.indexOf(' ')), 'text']] }); U.menu(c, 34, 8, rows, i, T0, {}); }))));
const TILTS = [{ ry: -.50, rx: .16, rz: .05 }, { ry: .52, rx: -.12, rz: -.05 }, { ry: -.16, rx: -.55, rz: -.03, z: 330 }, { ry: 0, rx: 0, rz: 0 }], EXPLAINED = show('Options, explained.');
function menus(c, t) {
  const i = clamp(last(Q.MENUS, t / K.BEAT + 1e-6), 0, 3);
  const one = (c, i) => {
    rect(c, 0, 0, W, H, '#000'); const b = Q.MENUS[i], p = go(t, b, .40, .8), q = TILTS[i], d = since(t, b), s = i % 2 ? 1 : -1; glow(c, CX + s * 500, 900, 1300, 620, SKY, .20 + .25 * hit(t, b, .3));
    space.show(c, {}, g => g.card(MENUS()[i][since(t, b + .5) >= 0 ? 1 : 0], { x: CX + s * 900 * (1 - p), y: 640, z: (q.z || 0) - 240 * (1 - p) - 60 * d, w: 560 * 2.9, h: 214 * 2.9, ry: q.ry * mix(1.8, .85, p) + .10 * s * d, rx: q.rx, rz: q.rz, k: 1 + .35 * hit(t, b, .12) }));
  };
  const k = mix(-200, ALL + 200, inOut(since(t, Q.MENUS[i]) / .20, 2)); one(c, i);
  if (i > 0 && k < ALL + 190) { const s = i % 2 ? 1 : -1, cut = s > 0 ? k : ALL - k; clipped(c, cutPath(cut, s), c => one(c, i - 1)); edge(c, cut, 1, SKY, .5); }
  say(c, t, EXPLAINED, 150, 30.1, 33.8);
}

// ---- 34: panes

const PZ = 2.6, LW = W / PZ, LH = H / PZ, PANES = [
  { dir: '~\\shop-api', first: { cmd: 'npm test', took: '804 ms', out: [[['✓', 'green'], [' keeps items']], [['✓', 'green'], [' has address']], [['3 passed', 'green']]] }, done: { cmd: 'git log -2', took: '88 ms', out: [[['1315992', 'yellow'], [' Round price']], [['9b1424c', 'yellow'], [' Check addr']]] }, says: 'Already up to date.' },
  { dir: '~\\web-app', first: { cmd: 'npm install', took: '4.1 s', out: [[['added 212']], [['audited 213']], [['0 problems', 'green']]] }, done: { cmd: 'npm run build', took: '1.2 s', out: [[['✓', 'green'], [' 48 modules']], [['✓', 'green'], [' built in 1.2s']]] }, says: '2 files changed' },
  { dir: '~\\worker', first: { cmd: 'cargo test', took: '2.2 s', out: [[['running 18 tests']], [['..................']], [['18 passed', 'green']]] }, done: { cmd: 'cargo build', took: '3.9 s', out: [[['Compiling', 'green'], [' worker']], [['Finished', 'green'], [' in 3.9s']]] }, says: '1 file changed' },
  { dir: '~\\docs', first: { cmd: 'ls', took: '12 ms', out: [[['guide', 'blue'], ['  '], ['images', 'blue']], [['intro.md']], [['setup.md']]] }, done: { cmd: 'git status -s', took: '61 ms', out: [[[' M', 'red'], [' intro.md']], [[' M', 'red'], [' setup.md']]] }, says: 'Already up to date.' },
];
const bounds = t => { let x = [0, LW, LW, LW, LW]; [1, 2, 3].forEach(n => { const p = go(t, Q.SPLIT[n], .30, .82); x = x.map((v, i) => mix(v, Math.min(i, n + 1) * LW / (n + 1), p)); }); return x; };
function pane(c, i, x, w, t) {
  if (w < 2) return; const q = PANES[i], cast = since(t, 37.5) >= 0, now = typed(Q.PULL, t), ran = go(t, Q.RUN, .26, .9, i * .055), text = since(t, Q.RUN) - i * .055 >= 0 ? '' : now, on = cast || i === last(Q.SPLIT, t / K.BEAT);
  clipped(c, rr(x, U.TOP, w, LH, 0), c => {
    const y = LH - 64, up = U.tall(1) * ran, h = U.tall(2), k = U.tall(3);
    faded(c, 1 - .85 * ran, c => U.block(c, x, y - h - k - up, w, { ...q.first, dir: q.dir, branch: '' })); U.block(c, x, y - h - up, w, { ...q.done, dir: q.dir, branch: '' }); if (ran > 0) { faded(c, clamp(ran * 2), c => U.block(c, x, y - up, w, { dir: q.dir, branch: '', cmd: 'git pull', took: 412 + i * 93 + ' ms', out: [[[q.says, 'text']]] })); rect(c, x, y - up, w, up, col(T0.green, .30 * hit(t, Q.RUN + i * .13, .25))); }
    rect(c, x, y, w, 80, '#000'); U.prompt(c, x, y, Math.max(w, 200), { runs: text ? [[text.slice(0, 3), 'green'], [text.slice(3), 'text']] : [], chips: cast ? [['runs in 4 panes', '\uE789', '', T0.orange], [q.dir, '\uE8B7']] : [[q.dir, '\uE8B7'], ['main', '\uE0A0']], shell: '', cursor: on });
  });
  if (i) rect(c, x, U.TOP, 1.2, LH, col(T0.edge)); if (on) rect(c, x, U.TOP, w, 1.6, col(T0.accent));
}
function split(c, t) { rect(c, 0, 0, LW, LH, '#000'); const x = bounds(t); for (let i = 0; i < 4; i++) pane(c, i, x[i], x[i + 1] - x[i], t); U.title(c, LW, [['~\\shop-api', 1]]); }
const DONE = once(() => plate(W, H, 1.25, c => { c.scale(PZ, PZ); split(c, sec(41.9)); }));
const CUT = show('Split it.', 150), ONE = show('One command. Every pane.', 122);
function panes(c, t) {
  rect(c, 0, 0, W, H, '#000'); const open = since(t, 41.25) > 0, z = (1 + .02 * Math.max(...Q.SPLIT.map(b => hit(t, b, .14)), hit(t, Q.RUN, .14))) * mix(1.22, 1, go(t, 34, .42, .85));
  if (open) {
    // The four panes swing open like doors, and the camera walks through.
    button(c, t); const f = smooth(since(t, 41.25) / .8);
    space.show(c, { z: 1150 * f ** 2 }, g => [0, 3, 1, 2].forEach(i => { const s = i < 2 ? -1 : 1, x = i * W / 4, p = go(t, 41.25, .62, 1, (i < 2 ? i : 3 - i) * .07); g.card(DONE(), { x: s < 0 ? x : x + W / 4, y: CY, ax: s < 0 ? 0 : 1, w: W / 4, h: H, ry: -s * 1.46 * p, uv: (u, v) => [(i + u) / 4, v], a: 1 - smooth(f * 1.7 - .7), k: 1 - .5 * p }); }));
  } else {
    at(c, CX, CY, z * PZ, c => { c.translate(-LW / 2, -LH / 2); split(c, t); });
    Q.SPLIT.slice(1).forEach((b, n) => { const a = hit(t, b, .13); if (a <= .02) return; const x = bounds(t)[n + 1] * PZ, g = c.createLinearGradient(x - 130, 0, x + 130, 0); g.addColorStop(0, col(T0.accent, 0)); g.addColorStop(.5, col([.75, .93, 1], a)); g.addColorStop(1, col(T0.accent, 0)); c.fillStyle = g; c.fillRect(x - 130, 0, 260, H); });
    if (since(t, 34) < .22) { const k = mix(-200, ALL + 200, inOut(since(t, 34) / .20, 2)); clipped(c, cutPath(k, 1), c => { rect(c, 0, 0, W, H, '#000'); space.show(c, {}, g => g.card(MENUS()[3][1], { x: CX, y: 640, z: -86, w: 560 * 2.9, h: 214 * 2.9 })); }); edge(c, k, 1, SKY, .5); }
  }
  shade(c, CX, 262, 1250, 190, .75 * go(t, 34.6, .3) * (1 - go(t, 41, .2))); say(c, t, CUT, 262, 34.5, 37.3); say(c, t, ONE, 262, 37.6, 41);
}

// ---- 42.75: servers

const SERVERS = show('Servers. One click.');
function button(c, t) {
  const p = go(t, 41.7, .7, .85), press = go(t, Q.CLICK, .07) - go(t, Q.CLICK + .25, .15), over = go(t, 45, .14);
  glow(c, CX, 860, 1200, 460, SKY, .24 * p);
  [['Staging', -1], ['Backup', 1], ['Production', 0]].forEach(([s, i]) => at(c, CX + i * mix(1500, 640, p), 640, mix(.2, 1, p) * (i ? .82 : 1 - .05 * press), c => faded(c, (i ? .42 : 1) * clamp(p * 1.4), c => {
    const w = i ? 440 : 610, q = rr(-w / 2, -78, w, 156, 20), l = line(s, 64, 400, 'text'), k = (l.w + 92) / 2; fill(c, q, col(mix3(T0.card, T0.active, i ? 0 : over))); stroke(c, q, col(mix3(T0.edge, WHITE, i ? 0 : .5 * over)), 2.5); U.server(c, -k, -26, 52, T0.accent); type(c, l, -k + 92, 22, '#fff');
  })));
}
const LANE = once(() => plate(1000, 1000, 1, c => { for (let i = -10; i < 20; i += 2) fill(c, poly([[i * 100, 0], [i * 100 + 34, 0], [i * 100 - 966, 1000], [i * 100 - 1000, 1000]]), col(K.tone(SKY, .35), .22)); for (let i = 0; i < 10; i++) word(c, 'ssh deploy@shop.example.com  '.repeat(3), -120 * (i % 3), i * 100 + 62, 30, col(i % 3 ? K.tone(SKY, .4) : PAPER), { fam: 'mono' }); }, true));
function tunnel(c, t) {
  const d = Math.max(0, since(t, Q.CLICK)), run = 2.2 * d + 5.2 * d * d, heat = smooth(since(t, 46.6) / .7), a = smooth(d / .18) * (1 - smooth(since(t, 48.2) / .16)), o = { nv: 26, a: (u, v) => a * smooth(v * 12), k: (u, v, z) => 2.3 * Math.exp(-Math.max(0, z) / 3000), flat: [...FIRE[1], heat * .8] };
  space.show(c, { rz: .32 * d * d }, g => { const L = v => -1300 + 11000 * v * v, far = v => L(v) / 1000 + run; for (const s of [-1, 1]) { g.mesh(LANE(), (u, v) => [(u - .5) * 2200, s * 620, L(v)], { ...o, uv: (u, v) => [u * 2.2, -far(v)] }); g.mesh(LANE(), (u, v) => [s * 1100, (u - .5) * 1240, L(v)], { ...o, uv: (u, v) => [u * 1.24, -far(v)] }); } });
}
function clicking(c, t) {
  rect(c, 0, 0, W, H, '#000'); const gone = since(t, Q.CLICK + .12);
  if (gone < .30) faded(c, 1 - smooth(gone / .2), c => at(c, CX, 640, 1 + 3 * smooth(gone / .3) ** 2, c => { c.translate(-CX, -640); button(c, t); }));
  if (gone > 0) tunnel(c, t);
  const by = go(t, 43.9, .55), press = go(t, Q.CLICK, .07) - go(t, Q.CLICK + .25, .15); U.pointer(c, mix(1750, 1090, by), mix(1250, 652, by), press, 1 - smooth(gone / .1));
  say(c, t, SERVERS, 300, 42.9, 45.6);
  if (since(t, 47) > 0) { const p = clamp(since(t, 47) / sec(1.5)) ** 2.4, z = 1 / mix(16, 1, p); at(c, CX, CY, z, c => { c.translate(-CX, -CY); remote(c, t); stroke(c, rr(0, 0, W, H, 0), col(T0.red), 6 / z, 1 - p); }); }
}

// ---- 48.5: a command one should not type there

const RZ = 2.6, FIRST = show('It asks first.', 140);
function remote(c, t) {
  const RW = W / RZ, RH = H / RZ, text = since(t, Q.CANCEL + .1) > 0 ? '' : typed(Q.DANGER, t);
  rect(c, 0, 0, W, H, '#000');
  at(c, 0, 0, RZ, c => {
    U.title(c, RW, [['Production', 1, T0.red]], T0, mix3(BLACK, T0.red, .16));
    U.block(c, 0, RH - 64 - U.tall(1) - U.tall(2), RW, { dir: '~', branch: '', cmd: 'uptime', took: '38 ms', out: [[['10:24:07 up 84 days, load average: 0.12, 0.09, 0.05']], [['3 users']]] });
    U.block(c, 0, RH - 64 - U.tall(1), RW, { dir: '~', branch: '', cmd: 'ls /var/www', took: '35 ms', out: [[['api', 'blue'], ['  '], ['assets', 'blue'], ['  '], ['shop', 'blue'], ['  index.html']]] });
    U.prompt(c, 0, RH - 64, RW, { runs: text ? [[text.slice(0, 2), 'green'], [text.slice(2), 'text']] : [], chips: [['~', '\uE8B7']], shell: 'Bash' });
  });
}
const DX = 480, DY = 214, DK = 2.35, BTN = [[-DX / 2 + 278, 78], [-DX / 2 + 368, 90]];
function dialog(c, p) {
  at(c, CX, 640, DK * mix(.9, 1, p), c => {
    soft(c, 40, c => fill(c, rr(-DX / 2, -DY / 2 + 14, DX, DY, 10), '#000', .9)); const q = rr(-DX / 2, -DY / 2, DX, DY, 9), x = -DX / 2 + 22, y = -DY / 2, [a, b] = BTN; fill(c, q, col([.055, .055, .055])); stroke(c, q, col(T0.edge), 1);
    word(c, 'Run this on Production?', x, y + 40, 20, '#fff', { weight: 600, fam: 'show' }); fill(c, rr(x, y + 58, DX - 44, 36, 4), '#000'); stroke(c, rr(x, y + 58, DX - 44, 36, 4), col(T0.line), 1); U.mono(c, [['rm -rf /var/www', 'white']], x + 12, y + 81);
    word(c, 'This deletes folders with everything in them. They do not go to a', x, y + 121, 14, col(T0.text)); word(c, 'recycle bin.', x, y + 141, 14, col(T0.text));
    fill(c, rr(a[0], DY / 2 - 48, a[1], 32, 4), col(T0.card)); stroke(c, rr(a[0], DY / 2 - 48, a[1], 32, 4), '#fff', 1.8); let l = line('Cancel', 14, 400, 'text'); type(c, l, mid(l, a[0] + a[1] / 2), DY / 2 - 27, '#fff');
    fill(c, rr(b[0], DY / 2 - 48, b[1] - 18, 32, 4), col(T0.red)); l = line('Run it', 14, 400, 'text'); type(c, l, mid(l, b[0] + (b[1] - 18) / 2), DY / 2 - 27, '#000');
  });
}
function danger(c, t) {
  rect(c, 0, 0, W, H, '#000');
  const on = Q.DANGER.filter(k => since(t, k[0]) >= 0).length / Q.DANGER.length, kick = Math.max(0, ...Q.DANGER.map(([b]) => hit(t, b, .07))), stop = go(t, Q.STOP, .16, .8), free = go(t, Q.CANCEL + .05, .30), still = since(t, Q.STOP) >= 0, zoom = go(t, 49, 1.7) * (1 - go(t, Q.STOP, .30)), z = mix(1, 1.95, zoom) * (1 + .035 * hit(t, Q.ARRIVE, .16) + .008 * kick * on), shake = still ? 0 : 7 * kick * on, back = go(t, 57, .5), f = Math.floor(t * 60);
  c.save(); c.translate(CX + shake * (dice(f) - .5), CY + shake * (dice(f + 9) - .5)); c.scale(z * (1 - .6 * back), z * (1 - .6 * back)); c.translate(-CX / z, -mix(CY, H - CY / z, smooth(zoom * 2))); faded(c, 1 - back, c => remote(c, t)); c.restore();
  if (!still) glow(c, CX, H + 60, 1800, 900, FIRE, .40 * on * (.75 + .25 * kick));
  rect(c, 0, 0, W, H, `rgba(0,0,0,${.80 * stop})`); glow(c, CX, 640, 1300, 640, FIRE, .20 * stop * (1 - free) * (.7 + .3 * Math.max(hit(t, 53, .3), hit(t, 54, .3), hit(t, 55, .3))));
  if (stop > 0 && free < .98) faded(c, clamp(stop * 1.6) * (1 - free * 1.3), c => dialog(c, clamp(stop, 0, 1.1) - .25 * free));
  // The hand goes for the red button, and thinks again.
  const cx = i => CX + (BTN[i][0] + BTN[i][1] / 2) * DK + 6, cy = 640 + (DY / 2 - 30) * DK, a = go(t, 53.2, .55), b = go(t, 54.9, .5), press = go(t, Q.CANCEL, .07) - go(t, Q.CANCEL + .3, .15);
  U.pointer(c, mix(mix(1850, cx(1), a), cx(0), b), mix(mix(1230, cy, a), cy + 4, b) + 700 * go(t, 56.6, .4), press, stop);
  say(c, t, FIRST, 176, 53.25, 56.1);
  // What was typed is cut and falls.
  const d = since(t, Q.CANCEL + .1); if (d > 0 && d < .9) { const l = line('rm -rf /var/www', 100, 400, 'mono'); faded(c, 1 - smooth((d - .3) / .4), c => at(c, CX, 640 + 1100 * d * d, 1, c => halves(c, 0, 30 + 840 * d * d, 90 * d + 30, c => type(c, l, -l.w / 2, 34, col(T0.red))))); edge(c, CX + 640, hit(t, Q.CANCEL + .1, .10), FIRE, .7); }
  // Sixteen blades of colour are drawn, one after the other.
  if (since(t, 57) > 0) ORDER.forEach((q, i) => { const p = go(t, 57 + i * .055, .16), o = go(t, 57.75, .22), wide = mix(9, 170, o), y = (i - 7.5) * mix(66, 168, o); if (p > 0) at(c, CX, CY, 1, c => rect(c, -1700 + (i % 2 ? 1 : -1) * 3200 * (1 - p), y - wide / 2, 3400, wide, col(mix3(THEMES[q].accent, THEMES[q].back, .5 * o))), -Math.PI / 4); });
}

// ---- 58: sixteen themes. Light ones only come while the cuts are slow, so nothing flickers.

const ORDER = [1, 3, 2, 4, 6, 7, 8, 14, 5, 9, 10, 11, 12, 13, 15, 0], VIEWS = THEMES.map(T => once(() => plate(W, H, 1, c => {
  const z = 2.4, w = W / z, h = H / z, y = h - 64; c.scale(z, z); rect(c, 0, 0, w, h, col(T.back));
  U.block(c, 0, y - U.tall(4) - U.tall(5), w, U.BLOCKS[4], T); U.block(c, 0, y - U.tall(4), w, U.PASS, T); rect(c, 0, y, w, 80, col(T.back)); U.prompt(c, 0, y, w, { runs: [['git', 'green'], [' switch ', 'text']], ghost: 'main' }, T);
  rect(c, 0, 0, w, 44, col(T.back)); U.title(c, w, [['~\\shop-api', 1], ['~\\web-app', 0]], T); U.menu(c, w - 390, y - 142, LISTS[3][1], 1, T, { w: 180, side: 190 });
})));
const WIDEST = show('16', 190).w + 60 + show('themes', 190).w;
function themes(c, t) {
  const i = clamp(last(Q.FLOOD, t / K.BEAT + 1e-6), 0, 15), out = go(t, 66, .75, .95), leave = clamp(since(t, 67.35) / .28);
  const one = (c, i) => { const d = since(t, Q.FLOOD[i]), s = i % 2 ? 1 : -1, calm = i > 7 ? .35 : 1; rect(c, 0, 0, W, H, col(THEMES[ORDER[i]].back)); space.show(c, { z: -270 + 220 * d }, g => g.card(VIEWS[ORDER[i]](), { ry: s * (.19 - .16 * d) * calm, rx: -.10 * calm, rz: s * .05 * calm, x: CX - s * 60, w: W * 1.1, h: H * 1.1 })); };
  if (out <= 0) {
    const long = i > 7 ? .085 : i > 3 ? .14 : .22, k = mix(-150, ALL + 150, inOut(since(t, Q.FLOOD[i]) / long, 2)), s = i % 2 ? 1 : -1, cut = s > 0 ? k : ALL - k; one(c, i);
    if (i > 0 && k < ALL + 140) { clipped(c, cutPath(cut, s), c => one(c, i - 1)); const a = THEMES[ORDER[i]].accent; edge(c, cut, .9, [a, a, a], .45); }
  } else {
    // The last one is one of sixteen.
    rect(c, 0, 0, W, H, '#000'); glow(c, CX, CY, 1500, 900, SKY, .18);
    space.show(c, { z: mix(-246, -5300, out) + 9000 * leave ** 2.2, rz: mix(0, .16, out), rx: mix(0, -.42, out), ry: mix(0, .20, out) - .25 * since(t, 66), y: 1300 * out }, g => {
      const spot = j => [(j % 4 - 1.5) * 2080, (Math.floor(j / 4) - 1.5) * 1230], me = 5, [mx, my] = spot(me), k = 1 - out;
      ORDER.forEach((q, j) => { const own = j === 15, n = own ? me : j < me ? j : j + 1, [x, y] = spot(n); g.card(VIEWS[q](), { x: CX + x - mx * k, y: CY + y - my * k, z: own ? 0 : 260 * Math.sin(n * 1.7 + t * 5) * out + 1500 * k, w: mix(W, W * 1.1, k), h: mix(H, H * 1.1, k), a: own ? 1 : clamp(out * 4) }); });
    });
  }
  // The plate with the number is a blade in the theme's own colour.
  const T = THEMES[ORDER[i]], p = go(t, 58.25, .34, .8) * (1 - go(t, 67.3, .2)), num = show(String(i + 1), 190), l = show(i ? 'themes' : 'theme', 190), h = 138, x = WIDEST / 2 + 84;
  if (p > .01) at(c, CX, CY, p * (1 + (i > 7 ? .02 : .05) * hit(t, Q.FLOOD[i], .08)), c => { const q = poly([[-x + h, -h], [x + h, -h], [x - h, h], [-x - h, h]]); soft(c, 34, c => fill(c, q, '#000', .5)); fill(c, q, col(T.accent)); type(c, num, -WIDEST / 2 + show('16', 190).w - num.w, base(190, 0), col(T.on)); type(c, l, WIDEST / 2 - show('themes', 190).w, base(190, 0), col(T.on)); });
}

// ---- 68: what is not in it

const SLAMS = [['No browser engine.', SKY], ['No account.', SKY], ['No telemetry.', SKY], ['Just Rust.', [0xffd9b0, 0xff8a3d, 0xa8330a].map(hex)]].map(([s, tint]) => [show(s, 196), tint]);
function without(c, t) {
  const i = clamp(last(Q.NO, t / K.BEAT + 1e-6), 0, 3), b = Q.NO[i], [l, tint] = SLAMS[i], d = since(t, b), bang = hit(t, b, .35); rect(c, 0, 0, W, H, '#000');
  glow(c, CX, CY + 120, 1700, 640, tint, .14 + .42 * bang + .14 * hit(t, b + 1, .25)); streaks(c, t, .18 + .55 * bang, 100 + i * 20, tint);
  const slam = (c, l, tint, d) => at(c, CX, CY, mix(2.1, 1, spring(d, .17, .82)) + .035 * d, c => type(c, l, mid(l, 0), base(l.size, 0), col(mix3(K.tone(tint, .15), PAPER, smooth(d / .4))), clamp(d / .035)));
  slam(c, l, tint, d);
  if (i > 0 && d < .5) { const [o, ot] = SLAMS[i - 1], p = spring(d, .55); faded(c, 1 - smooth(d / .34), c => halves(c, ALL / 2, 1100 * p, 560 * p, c => { c.translate(CX, CY); c.rotate(.10 * p); c.translate(-CX, -CY); slam(c, o, ot, d + sec(2)); })); }
  if (i > 0) edge(c, ALL / 2, hit(t, b, .13), tint, 1.1);
}

// ---- 76: everything comes together

const LOGO = 3.5, CELLS = (() => { const all = []; for (let y = -66; y <= 66; y += 11) for (let x = -88; x <= 88; x += 11) if (inLogo(x, y)) all.push([x, y]); return all; })(), BACKMOST = CELLS.map((_, i) => i).sort((a, b) => dice(b * 11) - dice(a * 11)), PIECES = once(() => [...PLATES(), RED0(), ...MENUS().flat(), ...VIEWS.map(v => v())]);
const TAG = line('No more wall of text.', 72, 600), HERE = line('Free and open source. For Windows.', 36, 400, 'text'), WHERE = line('github.com/titaskumarkoley/swishell', 36, 400, 'mono'), LAST = CY - 110;
function home(c, t) {
  rect(c, 0, 0, W, H, '#000'); const d = since(t, Q.GATHER), all = smooth(d / sec(4)), bang = hit(t, Q.HOME, .5), move = go(t, Q.HOME + .5, .5, .9);
  glow(c, CX, CY + 200, 1700, 700, SKY, .10 + .22 * all * (1 - move * .5) + .5 * bang); streaks(c, t, since(t, Q.HOME) < 0 ? .25 * all : .6 * bang, 7);
  if (d < .5) { const [o, ot] = SLAMS[3], p = spring(d, .5); faded(c, 1 - smooth(d / .3), c => halves(c, ALL / 2, 1400 * p, 500 * p, c => type(c, o, mid(o, CX), base(o.size, CY), col(PAPER)))); edge(c, ALL / 2, hit(t, Q.GATHER, .13), ot, 1.1); }
  if (since(t, Q.HOME) < 0) return space.show(c, { rz: .5 * (1 - all) ** 2, z: 240 * all }, g => BACKMOST.forEach(i => {
    const [x, y] = CELLS[i], p = inOut((d - dice(i * 3) * .52) / 1.08, 2.6), tiny = smooth(p * 1.25 - .25), pc = PIECES()[(i * 7) % PIECES().length], turn = dice(i) * 6.283 + (1 - p) * 3.4, R = 1500 * (1 - p) ** .8 + 1500 * dice(i * 9) * (1 - p), k = 11 * LOGO + .8, big = 620 * mix(.7, 1.1, dice(i * 5));
    g.card(pc, { x: CX + mix(R * Math.cos(turn), x * LOGO, p), y: CY + mix(R * .62 * Math.sin(turn), y * LOGO, p), z: mix(-900 + 5200 * dice(i * 11), 0, p) - 700 * Math.sin(Math.PI * p) * dice(i * 2), w: mix(big, k, tiny), h: mix(big * pc.h / pc.w, k, tiny), rx: (1 - p) * (dice(i * 13) - .5) * 4, ry: (1 - p) * (dice(i * 17) - .5) * 5, a: smooth(d / .12), flat: [1, 1, 1, smooth(p * 3 - 2)] });
  }));
  at(c, mix(CX, IX, move), mix(CY, LAST, move), 1 + .10 * hit(t, Q.HOME, .16), c => icon(c, 0, 0, mix(256 * LOGO * 1500 / 1260, TILE, move), 1, go(t, Q.HOME + .5, .3))); edge(c, ALL / 2, hit(t, Q.HOME, .16), SKY, 1.6);
  say(c, t, NAME, LAST + 4, Q.HOME + .85, 999, { x: NX, reach: 700 }); say(c, t, TAG, LAST + 262, 82.5, 999, { reach: 1100 });
  type(c, HERE, mid(HERE, CX), base(36, 880), col(T0.grey), smooth(since(t, 84) / .4)); type(c, WHERE, CX - WHERE.str.length * 18 * CELL, base(36, 940), col(T0.accent), smooth(since(t, 84.5) / .4));
}

/// How often a frame is exposed: more often while something flies.
const FAST = [[0, 4, 8], [4, 9.5, 18], [9.5, 13, 16], [15, 17.6, 20], [19.6, 21.3, 20], [22.9, 23.6, 14], [24.3, 28.6, 20], [29.6, 34.5, 18], [35, 35.5, 14], [36, 36.5, 14], [37, 38, 14], [41, 43, 20], [45.4, 49, 22], [52.2, 52.7, 14], [56, 58, 16], [58, 68, 14], [68, 68.6, 16], [70, 70.7, 18], [72, 72.7, 18], [74, 74.7, 18], [76, 81.6, 20], [82.4, 83.2, 16]];
export const exposures = t => { const n = t / K.BEAT; return FAST.reduce((m, [a, b, k]) => n >= a - .04 && n < b ? Math.max(m, k) : m, 6); };

export function draw(c, t, frame) {
  const n = frame / K.BEAT + 1e-6;
  if (n < 4) opening(c, t); else if (n < 8) flood(c, t); else if (n < 16) blocks(c, t); else if (n < 21) naming(c, t); else if (n < 24.75) finishing(c, t); else if (n < 30) wheel(c, t); else if (n < 34) menus(c, t); else if (n < 42.75) panes(c, t); else if (n < Q.ARRIVE) clicking(c, t); else if (n < 58) danger(c, t); else if (n < 68) themes(c, t); else if (n < 76) without(c, t); else home(c, t);
}
