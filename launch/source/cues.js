// When things happen, in beats of 140 a minute. The picture and the sound both read this.
export const END = 90;

// The cold open: one key after the other, then Enter.
export const KEYS = [...'npm test'].map((k, i) => [i * .5, k]), ENTER = 4;
// Blocks that land after the cut, and the one that fails.
export const LAND = [8, 8.5, 9, 9.5, 10.5];
// Autocomplete.
export const HALF = [...'git sw'].map((k, i) => [21 + i * .25, k]), TAB = 23;
export const MENUS = [30, 31, 32, 33];
export const SPLIT = [34, 35, 36, 37], PULL = [...'git pull'].map((k, i) => [37.75 + i * .1875, k]), RUN = 39.5;
export const CLICK = 45.5, ARRIVE = 48.5;
export const DANGER = [...'rm -rf /var/www'].map((k, i) => [48.75 + i * .2, k]), STOP = 52.25, CANCEL = 56;
// The sixteen themes: four slow, four at twice the pace, eight at four times.
export const FLOOD = [58, 59, 60, 61, 62, 62.5, 63, 63.5, 64, 64.25, 64.5, 64.75, 65, 65.25, 65.5, 65.75];
export const NO = [68, 70, 72, 74], GATHER = 76, HOME = 80;

// The wheel of tools: from which beat to which, and how many rows. It picks up speed quickly and
// slows down like something heavy.
export const SPIN = { from: 24.75, to: 28, rows: 34 };
const table = (() => { const N = 600, v = [0]; for (let i = 1; i <= N; i++) { const u = (i - .5) / N, up = Math.min(1, u / .14); v.push(v[i - 1] + up * up * (3 - 2 * up) * (1 - u) ** 1.5); } return v.map(x => x / v[N]); })();
export function turned(n) {
  const u = (n - SPIN.from) / (SPIN.to - SPIN.from); if (u <= 0) return 0;
  const i = Math.min(u, 1) * 600, k = Math.min(599, Math.floor(i));
  return SPIN.rows * (table[k] + (table[k + 1] - table[k]) * (i - k));
}
export const CLICKS = (() => { const all = []; let k = 0; for (let n = SPIN.from; n < SPIN.to && k < SPIN.rows; n += .002) while (turned(n) >= k + .5) { all.push(n); k++; } return all; })();
