// Writes THIRD-PARTY.md: everything in Swishell that others have made, with their license texts.
// Run it after a change of the packages: node tools/notices.mjs
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

const read = f => fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n').trim();
const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc'], { encoding: 'utf8', maxBuffer: 1 << 28 }));

// Only what ends up in the program: no build scripts, no tests, no packages that only write code.
const nodes = new Map(meta.resolve.nodes.map(n => [n.id, n])), all = new Map(meta.packages.map(p => [p.id, p]));
const macro = p => p.targets.some(t => t.kind.includes('proc-macro'));
const used = new Set(), todo = [meta.resolve.root];
while (todo.length) {
    const id = todo.pop();
    if (used.has(id) || macro(all.get(id))) continue;
    used.add(id);
    todo.push(...nodes.get(id).deps.filter(d => d.dep_kinds.some(k => k.kind === null)).map(d => d.pkg));
}
used.delete(meta.resolve.root);

const packages = [...used].map(id => all.get(id)).sort((a, b) => a.name.localeCompare(b.name));
let apache = '';
const texts = new Map();
const rows = packages.map(p => {
    const dir = path.dirname(p.manifest_path);
    const files = fs.readdirSync(dir).filter(f => /^(licen[cs]e|copying|notice)/i.test(f));
    apache ||= files.filter(f => /apache/i.test(f)).map(f => read(path.join(dir, f))).find(t => t.includes('TERMS AND CONDITIONS')) ?? '';
    const mit = files.find(f => /mit/i.test(f)) ?? files.find(f => !/apache|unlicense|zlib/i.test(f));
    // Taken under MIT where there is a choice.
    const name = `${p.name} ${p.version}`;
    if (/MIT/.test(p.license)) {
        const t = mit ? read(path.join(dir, mit)) : `Copyright (c) ${p.authors.join(', ') || `the authors of ${p.name}`}\n\n${MIT}`;
        texts.set(t, [...(texts.get(t) ?? []), name]);
    }
    return `- ${name}: ${/MIT/.test(p.license) ? 'MIT License' : 'Apache License 2.0'}, ${p.repository ?? 'https://crates.io/crates/' + p.name}`;
});

const block = t => t.split('\n').map(l => l.trimEnd()).join('\n');
fs.writeFileSync('THIRD-PARTY.md', `# Third-party notices

Swishell contains work of others. Thank you to everyone who made it. Their licenses are below.

## Programs, fonts and data

- conpty.dll and OpenConsole.exe: console host by Microsoft, MIT License, https://www.nuget.org/packages/Microsoft.Windows.Console.ConPTY
- Hack, the standard font: Source Foundry, MIT License and Bitstream Vera License, https://github.com/source-foundry/Hack
- commands.txt: made from the completion data @withfig/autocomplete, MIT License, https://github.com/withfig/autocomplete. Swishell's changes: another format, shorter texts, some commands added or left out.

## Colours

These themes use the colours of well-known palettes, all under the MIT License. The names belong to their projects, which have nothing to do with Swishell.

- Catppuccin: the Catppuccin project, https://github.com/catppuccin/catppuccin
- Dracula: the Dracula Theme project, https://github.com/dracula/dracula-theme
- Gruvbox: Pavel Pertsev, https://github.com/morhetz/gruvbox
- Nord: Sven Greb, https://github.com/nordtheme/nord
- One Dark: GitHub Inc., https://github.com/atom/one-dark-syntax
- Rosé Pine: the Rosé Pine project, https://github.com/rose-pine/rose-pine-theme
- Solarized: Ethan Schoonover, https://github.com/altercation/solarized
- Tokyo Night: Enkia, https://github.com/tokyo-night/tokyo-night-vscode-theme

## Rust packages

${rows.join('\n')}

## MIT License: conpty.dll, OpenConsole.exe

Copyright (c) Microsoft Corporation. All rights reserved.

${MIT}

## MIT License: colours

Copyright (c) the authors named under "Colours"

${MIT}

## Licenses of the Hack font

${block(read('assets/fonts/LICENSE.txt'))}

## MIT License: completion data

${block(read('tools/completion-data-license.txt'))}

${[...texts].map(([t, names]) => `## MIT License: ${names.join(', ')}\n\n${block(t)}`).join('\n\n')}

## Apache License 2.0

This license applies to: ${packages.filter(p => !/MIT/.test(p.license)).map(p => p.name).join(', ')}. Swishell uses them unchanged.

${block(apache)}
`);
console.log(packages.length, 'packages,', texts.size, 'different MIT texts');
