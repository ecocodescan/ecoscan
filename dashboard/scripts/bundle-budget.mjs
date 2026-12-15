import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
const html = readFileSync('dist/index.html', 'utf8');
const scripts = new Set([...html.matchAll(/(?:src|href)="\/?(assets\/[^"]+\.js)"/g)].map((m) => m[1]));
if (!scripts.size) throw Error('No entry points found');
let size = 0;
for (const script of scripts) size += gzipSync(readFileSync('dist/' + script)).byteLength;
console.log('Initial compressed scripts', size);
if (size > 250 * 1024) throw Error('Entry scripts exceed 250 KiB');
