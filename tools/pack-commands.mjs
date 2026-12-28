// Packs completion data into assets/commands.txt, which Swishell reads at the first Tab.
//
// Source: npm package @withfig/autocomplete (MIT license, Copyright (c) 2021 Hercules Labs Inc.), plus tools/extra-commands.mjs.
// Get it: npm pack @withfig/autocomplete@2.692.3 --ignore-scripts, then unpack the archive.
// Run:    node --permission --allow-fs-read=* --allow-fs-write=* tools/pack-commands.mjs <package>/build assets/commands.txt
//
// The permission flags keep the collection's code from starting programs. This script calls none of its functions.
//
// One line per command: name, tab, description, tab, JSON. Everything in the JSON is a node with these keys, all optional:
//   n names   d description   s subcommands   o options   a arguments   w fixed values
//   i text to insert, {cursor} marks the cursor   r priority (50 = normal)   h hidden   l continue in this other command
//   x long options with one dash   e the value follows after this character   p also valid in subcommands   m may be repeated
//   v takes any number of words   q may be left out   c a command of its own follows   f 1 = files, 2 = folders   g live values
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import extra from './extra-commands.mjs';

const [source, target] = process.argv.slice(2);
// Parts of the collection's own tooling, a plugin that is no program, and a tool that is not kept up any more.
const SKIP = new Set(['-', 'index', 'dynamic', 'example', 'fig', 'figterm', 'create-completion-spec', 'wd', 'neofetch']);
// Programs with windows of their own have little to complete.
const WINDOWS = /terminal emulator|based terminal\b|images in the terminal/i;
// Of the cloud tools only those parts that people use by hand. All of them would take 60 MB.
const CLOUD = { az: new Set(), gcloud: new Set('auth config container functions iam logging projects pubsub run secrets services storage'.split(' ')), aws: new Set('cloudformation cloudfront configure dynamodb ec2 ecr ecs eks elbv2 iam lambda logs rds route53 s3 secretsmanager sns sqs ssm sso sts'.split(' ')) };
const KINDS = ['pods po', 'deployments deploy', 'services svc', 'ingresses ing', 'configmaps cm', 'secrets', 'nodes no', 'namespaces ns', 'jobs', 'cronjobs cj', 'statefulsets sts', 'daemonsets ds', 'replicasets rs',
    'persistentvolumeclaims pvc', 'persistentvolumes pv', 'horizontalpodautoscalers hpa', 'events ev', 'all'].map(k => ({ n: k.split(' ') }));

const many = v => Array.isArray(v) ? v : v == null ? [] : [v];
// Their descriptions are whole paragraphs.
let most = 200;
const text = v => typeof v === 'string' ? v.replace(/\s+/g, ' ').trim().slice(0, most) : '';

// What a lookup of the collection asks for, as a name from the table LIVE in src/complete.rs.
function live(cmd, script) {
    const s = typeof script === 'function' ? String(script) : many(script).join(' ');
    const has = (...w) => w.every(x => s.includes(x));
    if (cmd === 'git' || cmd === 'gh' && s.startsWith('git ')) {
        if (has('branch -a')) return ['branches', 'remote_branches'];
        if (has('branch -r')) return ['remote_branches'];
        if (/\bbranch\b/.test(s)) return ['branches'];
        if (has('--oneline')) return ['commits'];
        if (has('remote -v')) return ['remotes'];
        if (has('stash list')) return ['stashes'];
        if (has('tag --list')) return ['tags'];
        if (has('status --short')) return ['changed'];
        if (has('diff --cached')) return ['staged'];
    }
    if (cmd === 'docker') {
        if (has('ps -a')) return ['all_containers'];
        if (has('status=paused')) return ['paused_containers'];
        if (has('docker ps')) return ['containers'];
        if (/docker (image ls|images)/.test(s)) return ['images'];
        for (const w of ['volume', 'network', 'context']) if (has(`docker ${w} l`)) return [w + 's'];
    }
    if (cmd === 'docker-compose' && has('--services')) return ['services'];
    if (['npm', 'yarn', 'pnpm', 'bun'].includes(cmd) && has('cat package.json')) return ['scripts'];
    if (cmd === 'kubectl') {
        if (has('get-contexts')) return ['kube_contexts'];
        if (has('get deployments')) return ['deployments'];
        if (has('get nodes')) return ['nodes'];
        if (has('get pods')) return ['pods'];
        if (has('api-resources') || /\.types\b/.test(s)) return ['KINDS'];
        if (has('typeWithoutName(')) return ['resources'];
    }
    return [];
}

function common(o) {
    const out = { n: many(o.name).filter(n => typeof n === 'string' && n) };
    const d = text(o.description);
    if (d) out.d = d;
    const i = o.insertValue;
    if (typeof i === 'string' && i && !/[\n\b]/.test(i) && !out.n.includes(i)) out.i = i;
    if (typeof o.priority === 'number' && o.priority !== 50) out.r = o.priority;
    if (o.hidden || o.deprecated) out.h = 1;
    return out;
}

function value(v) {
    if (typeof v === 'string') return { n: [v] };
    const out = common(v);
    if (!out.n.length && v.displayName) out.n = [v.displayName];
    return out;
}

function argument(a, cmd, owner) {
    const out = {}, name = text(a.name), d = text(a.description);
    if (name) out.n = [name];
    if (d) out.d = d;
    const w = many(a.suggestions).map(value).filter(v => v.n.length && !v.h);
    if (w.length) out.w = w;
    const g = many(a.generators);
    const places = [a, ...g].flatMap(x => many(x.template)).join(' ');
    if (places.includes('filepaths')) out.f = 1;
    else if (places.includes('folders')) out.f = 2;
    // A helper of the collection that lists files itself.
    else if (g.some(x => typeof x.custom === 'function' && String(x.custom).includes('-1ApL'))) out.f = 1;
    let names = [...new Set(g.flatMap(x => live(cmd, x.script ?? x.custom)))];
    if (cmd === 'pm2' && /\b(name|id)\b/i.test(name)) names = ['programs'];
    if (cmd === 'kubectl' && owner.includes('--namespace')) names = ['namespaces'];
    if (cmd === 'kubectl' && !names.length && /\bpod\b/i.test(name) || owner.pod) names = ['pods'];
    if (names.includes('KINDS')) {
        out.w = KINDS;
        names = names.filter(n => n !== 'KINDS');
    }
    if (names.length) out.g = names;
    if (a.isVariadic) out.v = 1;
    if (a.isOptional) out.q = 1;
    if (a.isCommand) out.c = 1;
    return out;
}

const list = (out, key, v) => { if (v.length) out[key] = v; };

function option(o, cmd, top) {
    const out = common(o);
    list(out, 'a', many(o.args).map(a => argument(a, cmd, out.n)));
    const e = o.requiresSeparator || o.requiresEquals;
    if (e) out.e = typeof e === 'string' ? e : '=';
    // The collection forgets this for the options of kubectl itself.
    if (o.isPersistent || cmd === 'kubectl' && top) out.p = 1;
    if (o.isRepeatable) out.m = 1;
    if (cmd === 'git' && out.n.includes('--message')) out.i = "-m '{cursor}'";
    return out;
}

function node(c, cmd, want) {
    const out = common(c);
    list(out, 'o', many(c.options).map(o => option(o, cmd, c.name === cmd)));
    list(out, 's', many(c.subcommands).map(s => node(s, cmd, want)));
    if (cmd === 'kubectl' && ['logs', 'exec', 'attach', 'port-forward'].includes(out.n[0])) out.n.pod = true;
    list(out, 'a', many(c.args).slice(0, out.n.pod ? 1 : 9).map(a => argument(a, cmd, out.n)));
    list(out, 'w', many(c.additionalSuggestions).map(value));
    const l = c.loadSpec;
    const [first, rest] = typeof l === 'string' ? l.split('/') : [];
    if (first && fs.existsSync(path.join(source, l + '.js')) && !SKIP.has(l) && (!rest || !CLOUD[first] || CLOUD[first].has(rest))) {
        out.l = l;
        want.push(l);
    }
    if (c.parserDirectives?.flagsArePosixNoncompliant) out.x = 1;
    return out;
}

const todo = fs.readdirSync(source).filter(f => f.endsWith('.js')).map(f => f.slice(0, -3)).filter(f => !SKIP.has(f));
const lines = new Map();
const write = (name, n) => lines.set(name, `${name}\t${n.d ?? ''}\t${JSON.stringify(n)}\n`);
while (todo.length) {
    const name = todo.shift();
    if (lines.has(name)) continue;
    let spec;
    try {
        spec = (await import(pathToFileURL(path.resolve(source, name + '.js')))).default;
    } catch (e) {
        console.error('left out:', name, String(e).slice(0, 100));
        continue;
    }
    // A function would have to run to say what it offers.
    if (typeof spec !== 'object' || !spec?.name || WINDOWS.test(`${spec.description} ${many(spec.options)[0]?.description}`) || many(spec.subcommands).some(s => WINDOWS.test(s.description))) continue;
    most = CLOUD[name.split('/')[0]] ? 70 : 200;
    const n = node(spec, name.split('/')[0], todo);
    n.n = [name.split('/').pop()];
    write(name, n);
}
most = 200;
for (const c of extra) {
    const n = node(c, c.name, []);
    write(c.name, n);
}
// The first line stays empty: the program counts places in the file from there.
const all = [...lines.keys()].sort().map(k => lines.get(k));
fs.writeFileSync(target, '\n' + all.join(''));
console.log(all.length, 'commands,', Math.round(fs.statSync(target).size / 1024), 'KB');
