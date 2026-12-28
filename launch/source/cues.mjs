// Writes every cue the sound needs to work/cues.json, from the same file the picture reads.
import { mkdirSync, writeFileSync } from 'node:fs';
import * as cues from './cues.js';
mkdirSync('work', { recursive: true });
writeFileSync('work/cues.json', JSON.stringify(cues));
console.log(cues.CLICKS.length, 'rows pass on the wheel');
