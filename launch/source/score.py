"""Music and sounds of the film. All of it is made here from numbers: no samples, no loops.
   python score.py OUT.wav      reads work/cues.json, which `node cues.mjs` writes from the film."""
import json, sys, numpy as np
from scipy.signal import butter, sosfilt, fftconvolve, resample_poly
from scipy.io import wavfile

SR, BEAT = 48000, 60 / 140
C = json.load(open('work/cues.json'))
N = int((C['END'] * BEAT) * SR)
rng = np.random.default_rng(11)
hz = lambda m: 440 * 2 ** ((np.asarray(m, float) - 69) / 12)
T = lambda sec: np.arange(int(sec * SR)) / SR

# ---- filters, and two rooms

def band(x, lo=None, hi=None, order=2):
    if lo and hi: s = butter(order, [lo, hi], 'band', fs=SR, output='sos')
    elif lo: s = butter(order, lo, 'high', fs=SR, output='sos')
    else: s = butter(order, hi, 'low', fs=SR, output='sos')
    return sosfilt(s, x, axis=0)

def room(sec, pre, top):
    """Noise that dies away, the high parts sooner than the low ones."""
    n = int((sec * 1.25 + pre) * SR); t = np.arange(n) / SR; out = np.zeros((n, 2)); lead = int(pre * SR)
    for lo, hi, k in [(140, 500, 1.0), (500, 2200, .92), (2200, 6000, .62), (6000, top, .36)]:
        out += band(rng.normal(size=(n, 2)), lo, hi) * np.exp(-6.9 * t / (sec * k))[:, None]
    out[lead:] = out[:n - lead].copy(); out[:lead] = 0
    out[lead:lead + 240] *= np.linspace(0, 1, 240)[:, None]
    return out / np.sqrt((out ** 2).sum(0).mean())

SMALL, HALL = room(.45, .004, 14000), room(2.3, .022, 11000)

class Group:
    """A dry signal and what it sends to the rooms."""
    def __init__(s): s.dry, s.small, s.hall, s.echo = (np.zeros((N + SR * 4, 2)) for _ in range(4))
    def put(s, x, beat, g=1., pan=0., small=0., hall=0., echo=0.):
        x = np.asarray(x, float)
        if x.ndim == 1: a = (pan + 1) * np.pi / 4; x = np.stack([x * np.cos(a), x * np.sin(a)], 1) * 2 ** .5
        i = int(round(beat * BEAT * SR))
        if i < 0: x = x[-i:]; i = 0
        x = x[:len(s.dry) - i] * g; e = i + len(x)
        s.dry[i:e] += x
        if small: s.small[i:e] += x * small
        if hall: s.hall[i:e] += x * hall
        if echo: s.echo[i:e] += x * echo
    def wet(s):
        out = fftconvolve(s.small, SMALL, axes=0)[:len(s.dry)] + fftconvolve(s.hall, HALL, axes=0)[:len(s.dry)]
        e, step = band(s.echo, 350, 3800, 1), int(.75 * BEAT * SR)
        for i in range(1, 7):
            tap = np.zeros_like(e); tap[i * step:] = e[:-i * step] * .46 ** i
            mono = tap.mean(1); out += np.stack([mono, mono * .25] if i % 2 else [mono * .25, mono], 1)
        return out

drums, bass, keysm, lead, fx = Group(), Group(), Group(), Group(), Group()

# ---- instruments

def memo(make):
    """The same note is only worked out once."""
    known = {}
    def ask(*a, **k):
        q = repr((a, k)); known[q] = known[q] if q in known else make(*a, **k); return known[q]
    return ask

def edge(x, a=.002, r=.006):
    n, m = max(1, int(a * SR)), max(1, int(r * SR)); x = x.copy(); x[:n] *= np.linspace(0, 1, n); x[-m:] *= np.linspace(1, 0, m); return x

def saws(f, sec, cut, slope=1.6, top=14000, aligned=False):
    """A saw, each of its harmonics as loud as a low-pass at `cut` lets it be."""
    t = T(sec); out = np.zeros(len(t)); one = np.exp(2j * np.pi * f * t); now = one.copy(); q = np.broadcast_to((f / np.asarray(cut, float)) ** (2 * slope), t.shape); least = q.min()
    for k in range(1, int(min(top, SR * .45) // f) + 1):
        if 1 / np.sqrt(1 + k ** (2 * slope) * least) / k < 8e-4: break
        out += (now if aligned else now * np.exp(6.283j * rng.random())).imag / (k * np.sqrt(1 + k ** (2 * slope) * q)); now *= one
    return out

@memo
def stab(notes, sec=.5, bright=4200, decay=.20):
    t = T(sec); cut = 520 + 1.5 * bright * np.exp(-t / .095); amp = np.exp(-t / decay) * (1 - np.exp(-t / .0016)); out = np.zeros((len(t), 2))
    for m in notes:
        for d, p in ((-8, .85), (0, .5), (8, .15)): x = saws(hz(m + d / 100), sec, cut); out += np.stack([x * p, x * (1 - p)], 1)
    return np.tanh(out * amp[:, None] * .17) * 3 * edge(np.ones(len(t)))[:, None]

@memo
def pad(notes, sec, cut=900, attack=.35, release=.5):
    t = T(sec + release); amp = np.minimum(1, t / attack) ** 1.4 * np.minimum(1, np.maximum(0, sec + release - t) / release) ** 1.5; out = np.zeros((len(t), 2))
    move = cut * (1 + .22 * np.sin(2 * np.pi * .21 * t + 1))
    for m in notes:
        for d, p in ((-11, .95), (-4, .35), (4, .65), (11, .05)): x = saws(hz(m + d / 100), sec + release, move, top=6500); out += np.stack([x * p, x * (1 - p)], 1)
    return out * amp[:, None] * .30

def ep(notes, sec=1.6, hard=1.):
    """An electric piano: one tone that bends another, and a short bright tine."""
    t = T(sec); out = np.zeros((len(t), 2))
    for i, m in enumerate(notes):
        f = hz(m); x = np.sin(2 * np.pi * f * t + 1.15 * hard * np.exp(-t / .45) * np.sin(2 * np.pi * f * t)) + .16 * hard * np.exp(-t / .07) * np.sin(2 * np.pi * f * 7 * t)
        p = .5 + .28 * np.sin(2 * np.pi * 4.6 * t + i); out += np.stack([x * p, x * (1 - p)], 1) * (np.exp(-t / .75) * (1 - np.exp(-t / .002)))[:, None]
    return out * .42 * edge(np.ones(len(t)), .001, .05)[:, None]

@memo
def pluck(m, sec=.55, bright=2.2, ratio=2., decay=.16):
    t = T(sec); f = hz(m); return np.sin(2 * np.pi * f * t + bright * np.exp(-t / .045) * np.sin(2 * np.pi * f * ratio * t)) * np.exp(-t / decay) * (1 - np.exp(-t / .0009)) * edge(np.ones(len(t)), .0005, .05)

@memo
def bell(m, sec=1.8, decay=.55):
    t = T(sec); f = hz(m); x = np.sin(2 * np.pi * f * t + 1.5 * np.exp(-t / .16) * np.sin(2 * np.pi * f * 3.5 * t)) + .35 * np.sin(2 * np.pi * f * 2 * t) * np.exp(-t / .3); return x * np.exp(-t / decay) * (1 - np.exp(-t / .0012)) * edge(np.ones(len(t)), .0005, .2)

def low(m, sec):
    t = T(sec); f = hz(m); x = np.sin(2 * np.pi * f * t) + .22 * np.sin(4 * np.pi * f * t); mid = saws(f, sec, 190 + 620 * np.exp(-t / .07), aligned=True, top=2600)
    return edge(np.tanh(1.25 * x * .8) * .9 + mid * .42, .004, min(.05, sec / 3)) * np.exp(-t / (sec * 2.2))

def kick():
    t = T(.40); f = 47 + 105 * np.exp(-t / .030) + 260 * np.exp(-t / .0055); x = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / .135)
    x += band(rng.normal(size=len(t)), 1800, 7000) * np.exp(-t / .0035) * .30; return edge(np.tanh(1.9 * x) * .92, .0004, .06)

def clap():
    t = T(.45); out = np.zeros((len(t), 2)); shape = sum((t >= d) * np.exp(-np.maximum(0, t - d) / .0065) * a for d, a in ((0, .7), (.0105, .8), (.0215, 1))) + (t >= .030) * np.exp(-np.maximum(0, t - .030) / .085) * .52
    for i in range(2): out[:, i] = band(rng.normal(size=len(t)), 850, 5200) * shape + band(rng.normal(size=len(t)), 5000, 12000) * shape * .35
    return out * .62 * edge(np.ones(len(t)))[:, None]

def hat(long=.024, tone=1.):
    t = T(max(.09, long * 5)); x = band(rng.normal(size=(len(t), 2)), 7200, 15500) * .9
    metal = sum(np.sign(np.sin(2 * np.pi * f * tone * t + rng.random() * 6)) for f in (2053, 3040, 3695, 5223, 5410, 6777)) / 6; x += band(metal, 7800, 15000)[:, None] * .55
    return x * (np.exp(-t / long) * (1 - np.exp(-t / .0007)))[:, None] * edge(np.ones(len(t)), .0003, .02)[:, None]

@memo
def snare(f=190, sec=.22, noise=1.):
    t = T(sec); return edge(np.sin(2 * np.pi * np.cumsum(f * (1 + .7 * np.exp(-t / .012))) / SR) * np.exp(-t / .055) * .7 + band(rng.normal(size=len(t)), 1300, 9000) * np.exp(-t / .06) * .55 * noise, .0005, .03)

def hits(modes, sec, seed, spread=.04):
    """Something small and solid that is struck: a few modes, each dying in its own time."""
    r = np.random.default_rng(seed); t = T(sec); return sum(a * np.sin(2 * np.pi * f * (1 + r.uniform(-spread, spread)) * t + r.uniform(0, 1)) * np.exp(-t / (d * r.uniform(.85, 1.15))) for f, d, a in modes)

def key(seed, deep=1., loud=1.):
    """A key on a keyboard: it touches, and some milliseconds later it lands."""
    r = np.random.default_rng(900 + seed); n = T(.16); out = np.zeros(len(n)); touch = band(r.normal(size=len(n)), 2600, 9500) * np.exp(-n / .0016) * .34
    land = hits([(175 * deep, .024, .85), (392 * deep, .017, .62), (815 * deep, .011, .46), (1480, .0075, .40), (2750, .0052, .34), (4300, .0036, .24)], .16, seed) + band(r.normal(size=len(n)), 900, 6500) * np.exp(-n / .0042) * .50
    at = int(r.uniform(.005, .008) * SR); out += touch; out[at:] += land[:len(out) - at] * (1 - np.exp(-n[:len(out) - at] / .0003)); return edge(out * loud * .8, .0002, .03)

def lift(seed): return band(key(500 + seed, 1.5, .42), 700)

def sweep(sec, f0, f1, peak=.55, wide=.55, seed=1, p0=0., p1=0., sharp=2.2):
    """Air that something pushes away: noise whose pitch and place move."""
    r = np.random.default_rng(3000 + seed); t = T(sec); u = t / sec; amp = np.where(u < peak, (u / peak) ** sharp, ((1 - u) / (1 - peak)) ** (sharp * .8)); at = np.log2(f0) + (np.log2(f1) - np.log2(f0)) * u; out = np.zeros(len(t)); nz = r.normal(size=len(t))
    for c in np.arange(7, 13.8, .5): w = np.exp(-((at - c) / wide) ** 2); out += band(nz, 2 ** (c - .35), min(2 ** (c + .35), 21000), 1) * w * (w.max() > .02)
    a = (np.clip(p0 + (p1 - p0) * u, -1, 1) + 1) * np.pi / 4; return np.stack([out * np.cos(a), out * np.sin(a)], 1) * amp[:, None] * 1.4

def thud(f=58, sec=.5, felt=.25):
    t = T(sec); x = np.sin(2 * np.pi * np.cumsum(f * (1 + 1.1 * np.exp(-t / .02))) / SR) * np.exp(-t / (sec * .26)); return edge(np.tanh(1.5 * x) + band(rng.normal(size=len(t)), 180, 1400) * np.exp(-t / .016) * felt, .0008, .1)

def crash(sec=2.2, seed=1):
    r = np.random.default_rng(70 + seed); t = T(sec); return band(r.normal(size=(len(t), 2)), 2600, 15000) * (np.exp(-t / (sec * .22)) * (1 - np.exp(-t / .003)))[:, None] * .5 * edge(np.ones(len(t)), .001, .4)[:, None]

def press(seed=1, weight=1.):
    """A key close to the ear, with a chest."""
    t = T(.6); f = 52 + 70 * np.exp(-t / .022); x = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t / .09) * weight; k = key(40 + seed, .74, 1.3); x[:len(k)] += k; return edge(np.tanh(1.3 * x), .0003, .08)

@memo
def growl(m, sec, open_=900.):
    """The bass: two saws that drift apart, driven, over a clean low tone."""
    t = T(sec); f = hz(m); cut = 140 + open_ * np.exp(-t / .055); x = saws(f * 1.006, sec, cut, aligned=True, top=4200) + saws(f * .994, sec, cut, aligned=True, top=4200)
    return edge(np.tanh(x * 1.1) * .50 + np.sin(2 * np.pi * f * t) * .85, .003, min(.04, sec / 3)) * np.exp(-t / (sec * 2.6))

@memo
def hook(m, sec=.42, bright=3600):
    """The voice of the tune: short, sharp and wide."""
    t = T(sec); cut = 700 + bright * np.exp(-t / .07); amp = np.exp(-t / .14) * (1 - np.exp(-t / .0012)); out = np.zeros((len(t), 2))
    for d, p in ((-9, .9), (0, .5), (9, .1)): x = saws(hz(m + d / 100), sec, cut); out += np.stack([x * p, x * (1 - p)], 1)
    return np.tanh(out * amp[:, None] * .5) * edge(np.ones(len(t)), .0008, .04)[:, None]

def blade(seed=1, way=1, long=.30, ring=1.):
    """What the film is named after: air that is cut, and steel that rings a moment longer."""
    x = sweep(long, 700, 8800, .42, wide=.6, seed=seed, p0=-.9 * way, p1=.9 * way, sharp=2.6); n = int(.9 * SR); out = np.zeros((n, 2)); out[:len(x)] = x[:n]
    t = T(.9); r = np.random.default_rng(seed); at = int(long * .40 * SR); y = sum(a * np.sin(2 * np.pi * f * (1 + r.uniform(-.015, .015)) * t) * np.exp(-t / d) for f, d, a in ((2637, .16, .30), (3951, .12, .26), (5274, .09, .20), (7040, .06, .14))) * (1 - np.exp(-t / .002)) * ring * .22
    out[at:] += np.stack([y * (.5 + .3 * way), y * (.5 - .3 * way)], 1)[:n - at]; return out * edge(np.ones(n), .0005, .2)[:, None]

def boom(sec=1.6, f=36):
    """The floor that gives way."""
    t = T(sec); x = np.sin(2 * np.pi * np.cumsum(f * (1 + 2.2 * np.exp(-t / .045))) / SR) * np.exp(-t / (sec * .30)); return edge(np.tanh(2.0 * x) * .9 + band(rng.normal(size=len(t)), 60, 900) * np.exp(-t / .05) * .35, .0008, .2)

# ---- what is played: E minor, until the last chord turns it bright

CH = {'Em': (40, [55, 59, 62, 66]), 'C': (36, [55, 59, 62, 64]), 'G': (43, [54, 59, 62, 67]), 'D': (38, [54, 57, 62, 64]), 'Am': (45, [55, 60, 64, 67]), 'B': (35, [54, 57, 61, 64]), 'E': (40, [56, 59, 63, 66])}
SONG = [(4, 12, 'Em'), (12, 16, 'C'), (16, 18, 'Em'), (18, 20, 'C'), (20, 22, 'D'), (22, 24, 'Am'), (24, 28, 'C'), (28, 30, 'Em'), (30, 31, 'Em'), (31, 32, 'G'), (32, 33, 'C'), (33, 34, 'D'), (34, 38, 'Em'), (38, 41, 'C'), (41, 45.5, 'Am'), (45.5, 52, 'B'),
        (57, 60, 'Em'), (60, 62, 'C'), (62, 64, 'G'), (64, 66, 'D'), (66, 68, 'C'), (68, 70, 'Em'), (70, 72, 'C'), (72, 74, 'G'), (74, 76, 'D'), (76, 80, 'B'), (80, 82, 'E'), (82, 84, 'C'), (84, 86, 'D')]
chord = lambda b: next((CH[c] for s, e, c in SONG if s <= b + 1e-6 < e), CH['Em'])
ALL = lambda a, b, step=1.: np.arange(a, b - 1e-6, step)
TUNE = [(0, 76), (.75, 71), (1.5, 74), (2, 76), (2.75, 79), (3.5, 78), (4, 76), (4.75, 71), (5.5, 74), (6, 81), (6.75, 79), (7.5, 74)]
CLAP, HAT, OPEN, KICK, KICKS = clap(), [hat(.016 + .004 * i, 1 + .02 * i) for i in range(5)], [hat(.085 + .01 * i, 1 + .02 * i) for i in range(3)], kick(), []

def groove(a, b, full=1., roll=False, stabs=(.75, 1.5, 2.75, 3.5), claps=True):
    for n in ALL(a, b):
        KICKS.append((n, .96 * full))
        if claps and int(n) % 2: drums.put(CLAP, n, .95 * full, small=.22, hall=.06)
        drums.put(OPEN[int(n) % 3], n + .5, .26 * full, pan=.12, small=.1)
        for d in (.25, .5, .75) if roll else (.5, .75): r = chord(n + d)[0]; bass.put(growl(r + (12 if d == .75 and int(n) % 2 else 0), .24 * BEAT * 1.6, 1500 if roll else 1000), n + d, .30 * full)
    for q in ALL(a, b, .25): drums.put(HAT[int(q * 4) % 5], q, (.19 if (q * 4) % 4 == 2 else .10 if (q * 4) % 2 else .06) * full, pan=-.22 + .1 * ((q * 4) % 3), small=.08)
    if roll:
        for q in ALL(a, b, 2): drums.put(snare(205, .13), q + 1.75, .16, pan=-.2, small=.2); drums.put(snare(225, .11), q + .625, .09, pan=.25, small=.2)
    for n in ALL(a, b, 4):
        for d in stabs:
            if n + d < b: keysm.put(stab(chord(n + d)[1], .4, 4800, .16), n + d, .50 * full, small=.12, hall=.15, echo=.12)

def tune(a, b, g=.15, up=0, home=None):
    home = a if home is None else home
    for n in ALL(home, b, 8):
        for d, m in TUNE:
            if a <= n + d < b: lead.put(hook(m + up), n + d, 2.1 * g, small=.12, hall=.18, echo=.34)

def name(b, g=.26, long=1.8):
    """Its two notes: a step up, like the two blades."""
    for d, m in ((0, 71), (.5, 76)): lead.put(bell(m + 12, long, .5), b + d, g * .7, hall=.45, echo=.3); lead.put(bell(m, long, .6), b + d, g, hall=.35); lead.put(hook(m, .6, 5200), b + d, g * .55, hall=.3, echo=.25)

def roll(a, b, g0=.05, g1=.30):
    for q in ALL(a, b, .125): u = (q - a) / (b - a); drums.put(snare(190 + 150 * u, .10, 1.2), q, g0 + (g1 - g0) * u ** 2, pan=.18 * np.sin(q * 9), small=.2)

def rise(a, b, g=.24, seed=1, top=9000):
    sec = (b - a) * BEAT; fx.put(sweep(sec, 240, top, .985, seed=seed, sharp=2.2, wide=.8), a, g, hall=.14); t = T(sec); f = hz(52) * 4 ** (t / t[-1]) ; keysm.put(edge(np.sin(2 * np.pi * np.cumsum(f) / SR + 1.8 * np.sin(2 * np.pi * np.cumsum(f * 1.004) / SR)) * (t / t[-1]) ** 2.4, .01, .008), a, g * .34, hall=.25)

def drop(b, g=1., f=36, seed=1):
    fx.put(boom(1.7, f), b, .50 * g, hall=.05); drums.put(crash(2.4, seed), b, .50 * g, hall=.3); r, v = chord(b); keysm.put(stab(v + [v[0] + 12, v[2] + 12], 1.2, 7200, .40), b, .42 * g, hall=.32, echo=.18)

def click(b, pan=.2):
    """The button of a mouse: down, and up."""
    fx.put(hits([(1900, .0045, .8), (3300, .003, .7), (640, .009, .5)], .06, 31), b, .46, pan=pan, small=.12); fx.put(hits([(2500, .0035, .7), (4100, .0025, .5)], .05, 32), b + .2, .26, pan=pan, small=.12)

def write():
    # 0: fingers, each one heavier than the last. Nothing else.
    for i, (b, k) in enumerate(C['KEYS']): fx.put(press(i, .55 + .07 * i), b, .62 + .03 * i, pan=.18 * np.sin(i * 1.7), small=.14, hall=.05); fx.put(lift(i), b + .2, .42, small=.12)
    fx.put(sweep(1.6 * BEAT, 300, 3000, .97, seed=2, sharp=3), 2.4, .10, hall=.2)
    # 4: Enter, and everything pours out.
    fx.put(press(20, 1.3), 4, .95, small=.1); fx.put(boom(1.9, 33), 4, .62, hall=.12); fx.put(sweep(.5, 6500, 700, .12, seed=3, p0=0, p1=0), 4, .30, hall=.25)
    rise(4.1, 7.8, .34, 4); roll(5.75, 7.8, .04, .34); keysm.put(pad([40, 52, 55, 59], 3.7 * BEAT, 1500, 1.2, .03), 4.1, .26, hall=.1); KICKS.extend([(5, .5), (6, .65), (7, .8), (7.5, .8)])
    q, i = 4.1, 0
    while q < 7.75: fx.put(key(200 + i, 1.1 + .3 * np.sin(i), .6), q, .10 + .16 * (q - 4) / 4, pan=.8 * np.sin(i * 2.1), small=.15); q += .30 * .955 ** i + .035; i += 1
    fx.put(blade(5, 1, .22), 4.86, .22, hall=.1)
    # 8: the cut. The wall is gone.
    fx.put(blade(6, 1, .46, 1.6), 8 - .42, .85, hall=.22); drop(8, 1.05, 38, 1); groove(8, 15.5); tune(8, 15.4, .13)
    for i, b in enumerate(C['LAND'][:4]): fx.put(thud(74 + 8 * i, .26, .6), b, .30, pan=(-1) ** i * .3, small=.15); lead.put(pluck((64, 67, 71, 74)[i] + 12, .5, 2.4), b, .20, pan=(-1) ** i * .35, hall=.25, echo=.2)
    b = C['LAND'][4]; fx.put(thud(49, .7, .7), b, .62, small=.12); fx.put(stab([52, 53, 58], .7, 2600, .24), b, .34, hall=.25); fx.put(blade(7, -1, .24), 9.38, .20, hall=.1); fx.put(blade(8, 1, .24), 12.2, .22, hall=.1); fx.put(sweep(.5, 400, 3600, .5, seed=9), 11.8, .22, hall=.2)
    click(14.25, .5); lead.put(pluck(88, .4, 1.4), 14.35, .14, pan=.4, hall=.3); fx.put(sweep(.42, 5200, 500, .75, seed=10, sharp=2.6), 15.05, .28)
    # 16: two blades, and its name.
    fx.put(blade(11, 1, .40, 1.8), 16 - .36, .72, hall=.25); drop(16, 1., 36, 2); groove(16, 19.7, stabs=(1.5, 3.5)); name(17); fx.put(blade(12, -1, .26), 16.7, .20, hall=.1); keysm.put(pad(CH['Em'][1], 2 * BEAT, 1500, .05, .1), 16, .22, hall=.3); keysm.put(pad(CH['C'][1], 1.9 * BEAT, 1500, .05, .1), 18, .22, hall=.3)
    rise(19.4, 21, .30, 13, 7000); fx.put(sweep(.9, 300, 5200, .55, seed=14, p0=0, p1=0, wide=.9), 20.2, .34, hall=.2)
    # 21: the beat steps back. Fingers again, and one key that does the rest.
    fx.put(boom(1.2, 40), 21, .36, hall=.1); KICKS.extend([(21, .7), (22, .6), (22.5, .4)])
    for i, (b, k) in enumerate(C['HALF']): fx.put(key(60 + i, 1., .95), b, .56, pan=.2 * np.sin(i * 2), small=.15); lead.put(pluck((64, 66, 67, 71, 74, 76)[i], .5, 1.6), b, .11, hall=.3, echo=.2)
    keysm.put(pad(CH['D'][1], 2 * BEAT, 900, .15, .1), 21, .22, hall=.25); bass.put(low(38, .7), 21, .30); b = C['TAB']; fx.put(press(30, 1.2), b, .90, small=.12); drop(b, .62, 44, 3); fx.put(sweep(.30, 900, 7800, .45, seed=15, p0=-.8, p1=.8), b, .40, hall=.12)
    for i, m in enumerate((71, 74, 76, 79, 81, 83, 86, 88)): lead.put(pluck(m, .5, 1.9), b + i * .055, .17, pan=-.7 + .2 * i, hall=.3, echo=.25)
    groove(23, 24.5, .8, stabs=()); fx.put(blade(16, 1, .22), 21.62, .18, hall=.1); fx.put(sweep(.4, 600, 4200, .5, seed=17), 24.3, .24, hall=.15)
    # 24.75: the wheel. Every row that passes is a click.
    for i, b in enumerate(C['CLICKS']): u = i / len(C['CLICKS']); fx.put(hits([(1350 - 420 * u, .012, .8), (2900 - 700 * u, .007, .5), (420, .014, .5 * u)], .09, 200 + i), b, .22 + .20 * u ** 2, pan=.12 * (-1) ** i, small=.22)
    keysm.put(pad(CH['C'][1] + [71], 3.1 * BEAT, 1700, .8, .05), 24.75, .24, hall=.2); rise(24.8, 27.75, .17, 18, 6500); KICKS.extend([(25, .6), (26, .6), (27, .6)]); bass.put(growl(36, 1.2, 500), 24.75, .30)
    drop(28, .85, 40, 4); fx.put(blade(19, 1, .28, 1.3), 27.8, .42, hall=.15); groove(28, 29.75, stabs=(.75, 1.5))
    # 30: a new place on every beat, and a new chord with it.
    for i, b in enumerate(C['MENUS']): fx.put(blade(20 + i, (-1) ** i, .24, 1.2), b - .22, .44, hall=.12); keysm.put(stab(chord(b)[1] + [chord(b)[1][0] + 12], .55, 6800, .22), b, .44, small=.15, hall=.18, echo=.12); fx.put(key(80 + i, .8, .9), b + .5, .40, small=.1); lead.put(hook((76, 79, 83, 86)[i], .5, 5200), b, .36, hall=.25, echo=.3)
    groove(30, 34, stabs=())
    # 34: one, two, three, four.
    for i, b in enumerate(C['SPLIT']): fx.put(blade(26 + i, (-1) ** i, .22, 1.1), b - .2, .42, hall=.12); fx.put(thud(60 + 7 * i, .32, .6), b, .44, small=.15); keysm.put(stab([m + (0, 3, 7, 12)[i] for m in (52, 59, 64)], .5, 5600, .2), b, .40, small=.15, hall=.18, echo=.14)
    groove(34, 41.2, stabs=()); tune(38, 41.2, .12, home=34)
    for i, (b, k) in enumerate(C['PULL']): [fx.put(key(100 + i * 5 + j, 1 + .05 * j, .8), b + .018 * j, .30, pan=-.75 + .5 * j, small=.12) for j in range(4)]
    b = C['RUN']; fx.put(press(33, 1.1), b, .75, small=.12)
    for j in range(4): lead.put(bell((76, 79, 83, 88)[j], 1.2, .3), b + .13 * j, .19, pan=-.75 + .5 * j, hall=.35, echo=.2); fx.put(thud(80 + 10 * j, .2, .5), b + .13 * j, .24, pan=-.6 + .4 * j)
    # 41.25: the doors open, and it is quiet behind them.
    fx.put(sweep(1.0, 280, 3400, .45, seed=34, wide=.9), 41.1, .46, hall=.25); fx.put(boom(1.4, 38), 41.25, .32, hall=.12); keysm.put(pad(CH['Am'][1], 4 * BEAT, 850, .3, .1), 41.5, .30, hall=.3); bass.put(low(45, 1.4), 41.5, .30); KICKS.extend([(43, .55), (44, .55), (45, .55)]); fx.put(blade(35, 1, .24), 42.75, .20, hall=.12)
    for i, m in enumerate((76, 72, 79, 76, 83)): lead.put(pluck(m, .6, 1.4), 42.5 + i * .5, .13, pan=.3 * (-1) ** i, hall=.35, echo=.35)
    # 45.5: one click, and through.
    click(45.5, .1); fx.put(press(36, 1.1), 45.5, .5); fx.put(sweep(.5, 5200, 500, .15, seed=37), 45.6, .30, hall=.2); rise(45.7, 48.4, .36, 38, 7600); roll(46.6, 48.4, .03, .26); keysm.put(pad([35, 47, 54, 59], 2.7 * BEAT, 1300, .8, .03), 45.7, .28, hall=.15); KICKS.extend([(46.5, .6), (47, .7), (47.5, .8), (48, .9), (48.25, .9)])
    for i, q in enumerate(ALL(45.75, 48.4, .125)): lead.put(pluck((59, 66, 71, 74)[i % 4] + 12 * (i // 11), .2, 1.6 + .08 * i, decay=.06), q, .06 + .005 * i, pan=.7 * np.sin(i * .8), hall=.2)
    # 48.5: arrived. Something is wrong here, and every key makes it worse.
    fx.put(boom(2.2, 31), 48.5, .60, hall=.12); fx.put(stab([47, 48, 53], 1.4, 1900, .5), 48.5, .30, hall=.35); keysm.put(pad([35, 47, 48, 54], 3.7 * BEAT, 700, .6, .02), 48.5, .40, hall=.1); keysm.put(pad([59, 60, 65], 3.7 * BEAT, 1900, 1.6, .02), 48.5, .16, hall=.1)
    D = C['DANGER']
    for i, (b, k) in enumerate(D): u = i / len(D); fx.put(press(50 + i, .5 + .9 * u), b, .32 + .32 * u, pan=.15 * np.sin(i * 2), small=.14, hall=.03 + .06 * u); KICKS.append((b, .25 + .4 * u))
    fx.put(sweep(3.6 * BEAT, 200, 5200, .985, seed=39, sharp=2.4, wide=.8), 48.65, .26, hall=.1); fx.put(press(70, 1.5), C['STOP'] - .02, 1.0)

def asked():
    """52.25: everything has been told to wait. What is left is a heart."""
    s = C['STOP']; x = bell(83, 2.4, .7); fx.put(x, s + .04, .15, hall=.6); fx.put(bell(77, 2.4, .7), s + .04, .11, hall=.6); fx.put(blade(40, 1, .30, .6), 53.02, .10, hall=.3)
    for b in (53, 54, 55): fx.put(thud(44, .34, .05), b, .40, hall=.08); fx.put(thud(41, .30, .05), b + .28, .25, hall=.08)
    click(C['CANCEL'], .1); b = C['CANCEL'] + .1; fx.put(blade(41, 1, .30, 1.8), b - .16, .70, hall=.25); fx.put(sweep(.8, 2600, 200, .1, seed=42), b + .1, .20, hall=.3); fx.put(thud(50, .6, .4), 56.85, .22, hall=.15)
    for i in range(16): b = 57 + i * .055; fx.put(blade(60 + i, (-1) ** i, .10, .8), b, .20 + .012 * i, small=.1); lead.put(pluck(64 + (0, 3, 7, 10)[i % 4] + 12 * (i // 4), .3, 1.6, decay=.07), b, .09, pan=-.8 + .1 * i, hall=.2)
    rise(56.9, 57.94, .36, 43)

def second():
    # 58: all sixteen.
    drop(58, 1.15, 36, 5); fx.put(blade(44, 1, .4, 1.6), 57.7, .6, hall=.2); groove(58, 65.75, 1.04, roll=True); tune(58, 65.9, .17)
    for i, b in enumerate(C['FLOOD'][1:]): fx.put(blade(80 + i, (-1) ** i, .24 if i < 7 else .13, 1.1), b - (.22 if i < 7 else .1), .36 if i < 7 else .25, hall=.1); lead.put(pluck((64, 67, 71, 74, 76, 79, 83, 86, 88, 91, 95, 98, 100, 103, 107)[i], .4, 1.8), b, .13, pan=(-1) ** i * .4, hall=.25, echo=.15)
    roll(64, 65.9, .05, .30)
    drop(66, .95, 36, 6); keysm.put(pad(CH['C'][1] + [71, 76], 1.8 * BEAT, 2600, .03, .1), 66, .34, hall=.35); fx.put(sweep(.9, 5200, 400, .14, seed=45, wide=.9), 66, .30, hall=.25); KICKS.extend([(67, .7)]); fx.put(sweep(.55, 400, 7600, .8, seed=46), 66.95, .40, hall=.12); drums.put(CLAP, 67, .8, small=.2, hall=.2)
    # 68: four words, four blows.
    for i, b in enumerate(C['NO']):
        fx.put(blade(47 + i, (-1) ** i, .36, 1.7), b - .32, .66, hall=.22); drop(b, .9, 40 - i, 7 + i); fx.put(thud(56, .5, .8), b, .55, small=.15); KICKS.append((b, 1)); KICKS.append((b + .75, .7)); KICKS.append((b + 1.5, .6)); drums.put(CLAP, b + 1, 1.05, small=.25, hall=.15); r = chord(b)[0]
        for d in (.25, .75, 1.25, 1.5, 1.75): bass.put(growl(r + (12 if d == 1.75 else 0), .22 * BEAT * 1.7, 1700), b + d, .34)
        for q in ALL(b, b + 2, .25): drums.put(HAT[int(q * 4) % 5], q, .17 if q % 1 == .5 else .08, pan=.2, small=.08)
        lead.put(hook((76, 79, 83, 88)[i], .8, 5600), b, .40, hall=.3, echo=.35); lead.put(hook((71, 74, 79, 81)[i], .5, 4200), b + 1, .27, hall=.3, echo=.3)
    # 76: everything comes together.
    fx.put(blade(52, 1, .36, 1.6), 75.68, .6, hall=.2); fx.put(boom(1.5, 36), 76, .46, hall=.1); rise(76, 79.8, .36, 53); roll(77, 79.8, .03, .36); keysm.put(pad(CH['B'][1] + [71], 3.8 * BEAT, 1900, 1., .02), 76, .28, hall=.15); KICKS.extend([(76, .9), (77, .7), (78, .8), (78.5, .8), (79, .9), (79.25, .9), (79.5, .9)])
    q, i = 76.1, 0
    while q < 79.8: u = (q - 76) / 4; lead.put(pluck(59 + (0, 7, 12, 15, 19, 22, 24)[i % 7] + int(12 * u), .3, 1.4 + u, decay=.08), q, .06 + .09 * u, pan=.9 * np.sin(i * .9), hall=.22, echo=.1); q += .24 - .16 * u; i += 1
    # 80: home, and now it is bright.
    fx.put(blade(54, 1, .42, 2.0), 80 - .38, .85, hall=.25); drop(80, 1.15, 41, 11); groove(80, 85.75, .92, stabs=(1.5, 2.75, 3.5)); keysm.put(pad(CH['E'][1] + [71], 2 * BEAT, 2200, .03, .1), 80, .30, hall=.35); keysm.put(pad(CH['C'][1] + [71], 2 * BEAT, 2000, .03, .1), 82, .30, hall=.3); keysm.put(pad(CH['D'][1] + [69], 2 * BEAT, 2400, .03, .1), 84, .32, hall=.3)
    fx.put(blade(55, -1, .26), 80.72, .20, hall=.12); name(81, .28); fx.put(blade(56, 1, .26), 82.3, .22, hall=.12)
    for b, m in ((82.5, 79), (83, 78), (83.5, 76), (84, 74), (84.5, 78), (85, 81), (85.5, 83)): lead.put(hook(m, .5, 4400), b, .32, hall=.25, echo=.3)
    roll(85, 85.9, .05, .22)
    KICKS.append((86, 1)); fx.put(boom(2.2, 41), 86, .46, hall=.12); drums.put(crash(3.4, 12), 86, .42, hall=.35); keysm.put(stab(CH['E'][1] + [68, 71, 76], 2.4, 6000, .80), 86, .34, hall=.4, echo=.12); keysm.put(pad(CH['E'][1] + [71], 1.6, 1300, .04, 1.4), 86, .24, hall=.4); keysm.put(ep([56, 59, 64, 66, 71], 3.4, .9), 86, .26, hall=.4); bass.put(low(28 + 12, 2.0), 86, .30)
    lead.put(bell(83, 2.6, .8), 86, .20, hall=.45); lead.put(bell(88, 2.6, .9), 86.5, .24, hall=.45, echo=.2); lead.put(bell(76, 2.6, .8), 86.5, .18, hall=.35)

# ---- together

def mixed():
    """Everything but the drums makes room for the kick."""
    t = np.arange(len(drums.dry)) / SR; duck = np.ones(len(t))
    for b, g in KICKS:
        i = int(b * BEAT * SR); d = np.arange(int(.36 * SR)) / SR; dip = 1 - .76 * min(1, g) * np.exp(-(d / .12) ** 1.5) * (1 - np.exp(-d / .002)); e = min(len(duck), i + len(d)); duck[i:e] = np.minimum(duck[i:e], dip[:e - i]); drums.put(KICK, b, .66 * g)
    d = duck[:, None]; out = {'drums': drums.dry + drums.wet(), 'bass': bass.dry * d, 'keys': (keysm.dry + band(keysm.wet(), 180)) * (.22 + .78 * d), 'lead': 1.6 * (lead.dry + band(lead.wet(), 200)) * (.55 + .45 * d), 'fx': fx.dry + band(fx.wet(), 110)}
    for g in (drums, bass, keysm, lead, fx): [a.fill(0) for a in (g.dry, g.small, g.hall, g.echo)]
    KICKS.clear(); return out

def gate(a, b=None):
    """1 up to beat `a`, then nothing; with `b`, a short hole from `a` to `b`."""
    g = np.ones(N + SR * 4); i = int(a * BEAT * SR); j = len(g) if b is None else int(b * BEAT * SR); m = 300; g[i:i + m] = np.linspace(1, 0, m); g[i + m:j] = 0; return g[:, None]

write(); first = mixed(); asked(); middle = mixed(); second(); third = mixed()
# Before each drop the music holds its breath; the blade that opens it does not.
stems = {k: ((first[k] * gate(C['STOP'] + .02) * (1 if k == 'fx' else gate(7.84, 8))) + middle[k] + third[k] * (1 if k == 'fx' else gate(79.84, 80)))[:N] for k in first}

def loud(x):
    """Integrated loudness, as in ITU-R BS.1770."""
    from scipy.signal import lfilter
    y = lfilter([1.53512485958697, -2.69169618940638, 1.19839281085285], [1, -1.69065929318241, .73248077421585], x, axis=0); y = lfilter([1, -2, 1], [1, -1.99004745483398, .99007225036621], y, axis=0)
    w, h = int(.4 * SR), int(.1 * SR); p = np.array([(y[i:i + w] ** 2).mean(0).sum() for i in range(0, len(y) - w, h)]); L = -.691 + 10 * np.log10(p + 1e-12); p = p[L > -70]; L = L[L > -70]; p = p[L > -.691 + 10 * np.log10(p.mean()) - 10]; return -.691 + 10 * np.log10(p.mean())

def limit(x, ceiling):
    """Turns down only what would be too loud, and a moment before it comes. Peaks are read between samples too."""
    from scipy.ndimage import minimum_filter1d, uniform_filter1d
    peak = np.abs(resample_poly(x, 4, 1, axis=0)).max(1)[:len(x) * 4].reshape(-1, 4).max(1); g = np.minimum(1, ceiling / np.maximum(peak, 1e-9)); look = int(.0025 * SR); g = minimum_filter1d(g, 2 * look + 1)
    rel = np.exp(-1 / (.075 * SR)); out = np.empty_like(g); s = 1.
    for i, v in enumerate(g): s = v if v < s else 1 - (1 - s) * rel if 1 - (1 - s) * rel < v else v; out[i] = s
    return x * uniform_filter1d(out, look)[:, None]

if __name__ == '__main__':
    mix = band(sum(stems.values()), 27); mix = mix + .18 * band(mix, 4500, order=1) + .28 * band(mix, 1700, 6000, 1); g = 1.
    for _ in range(4): y = limit(np.tanh(mix * g * .9) / .9, 10 ** (-1.6 / 20)); g *= 10 ** ((-14. - loud(y)) / 20)
    n = int(.8 * SR); y[-n:] *= (np.cos(np.linspace(0, np.pi, n)) / 2 + .5)[:, None]; wavfile.write(sys.argv[1], SR, (y * 8388607).astype(np.int32) * 256)
    np.savez_compressed('work/stems.npz', **{k: v.astype(np.float32) for k, v in stems.items()}, gain=g); print('loudness %.1f LUFS, gain %.2f' % (loud(y), g))
