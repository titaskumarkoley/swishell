// Small studio: serves the film page to a headless browser of its own, and turns the pictures the
// page sends back into a movie, or into stills.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const args = Object.fromEntries(process.argv.slice(2).map(a => { const [k, ...v] = a.replace(/^--/, '').split('='); return [k, v.join('=') || '1']; }));
const chrome = [process.env.CHROME, 'C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(p => p && fs.existsSync(p));
const W = Math.round(1920 * (+args.scale || 1)), H = Math.round(1080 * (+args.scale || 1)), FPS = +args.fps || 60;
const out = args.out && path.resolve(args.out);
let enc = null, next = 0, waiting = new Map(), failed = null;

const tags = ['-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-color_range', 'tv'];
function movie() {
  const vf = 'scale=in_range=full:out_color_matrix=bt709:out_range=tv,format=yuv420p,setsar=1,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709';
  enc = spawn('ffmpeg', ['-y', '-v', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${W}x${H}`, '-r', `${FPS}`, '-i', '-', '-vf', vf,
    '-c:v', 'libx264', '-preset', args.preset || 'medium', '-crf', args.crf || '14', '-x264-params', 'aq-mode=3:aq-strength=1.0:deblock=-2,-2', '-profile:v', 'high', '-g', '60', ...tags, '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'] });
  enc.stdin.on('error', e => { failed = e; });
}
const write = (s, b) => new Promise(r => s.write(b) ? r() : s.once('drain', r));
const body = req => new Promise((r, j) => { const c = []; req.on('data', d => c.push(d)); req.on('end', () => r(Buffer.concat(c))); req.on('error', j); });
const types = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.png': 'image/png' };

const server = http.createServer(async (req, res) => {
  const u = new URL(req.url, 'http://x');
  try {
    if (req.method === 'POST') {
      const b = await body(req);
      if (u.pathname === '/frame') {
        if (!enc) movie();
        waiting.set(+u.searchParams.get('n'), b);
        while (waiting.has(next)) { const f = waiting.get(next); waiting.delete(next++); await write(enc.stdin, f); }
        if (next % 60 === 0) console.log(`${next} frames`);
      } else if (u.pathname === '/still') {
        const name = u.searchParams.get('name');
        await new Promise(r => { const p = spawn('ffmpeg', ['-y', '-v', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${W}x${H}`, '-i', '-', '-frames:v', '1', path.join(out, name + '.png')], { stdio: ['pipe', 'inherit', 'inherit'] }); p.stdin.end(b); p.on('close', r); });
      } else if (u.pathname === '/log') console.log('page:', b.toString());
      else if (u.pathname === '/save') fs.writeFileSync(path.join(here, path.basename(u.searchParams.get('name'))), b);
      else if (u.pathname === '/done') { res.end(); return finish(); }
      return res.end('ok');
    }
    // The fonts are the app's own.
    const root = u.pathname.startsWith('/fonts/') ? path.join(here, '../../assets') : here, file = path.join(root, u.pathname === '/' ? 'film.html' : path.normalize(decodeURIComponent(u.pathname)));
    if (!file.startsWith(root + path.sep) || !fs.existsSync(file)) { res.statusCode = 404; return res.end(); }
    res.setHeader('content-type', types[path.extname(file)] || 'application/octet-stream'); res.setHeader('cache-control', 'no-store');
    fs.createReadStream(file).pipe(res);
  } catch (e) { failed = e; res.statusCode = 500; res.end(); }
});
const profile = path.join(process.env.TEMP || here, `swishell-film-${process.pid}`);
let browser;
async function finish() {
  if (enc) await new Promise(r => { enc.on('close', r); enc.stdin.end(); });
  if (browser) await new Promise(r => { browser.once('close', r); browser.kill(); setTimeout(r, 4000); });
  for (let i = 0; i < 20 && fs.existsSync(profile); i++) { try { fs.rmSync(profile, { recursive: true, force: true }); } catch { await new Promise(r => setTimeout(r, 200)); } }
  server.close(); console.log(failed ? 'failed: ' + failed : 'done'); process.exit(failed ? 1 : 0);
}
server.listen(0, '127.0.0.1', () => {
  const q = new URLSearchParams({ ...args, scale: args.scale || 1, fps: FPS });
  const url = `http://127.0.0.1:${server.address().port}/${args.page || 'film.html'}?${q}`;
  browser = spawn(chrome, ['--headless=new', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-sync', '--disable-background-networking', '--disable-component-update',
    '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--enable-gpu', '--use-angle=d3d11', '--force-color-profile=srgb', '--window-size=1280,720', url], { stdio: 'ignore' });
});
setTimeout(() => { console.log('gave up: too long'); browser?.kill(); process.exit(2); }, (+args.limit || 900) * 1000).unref();
