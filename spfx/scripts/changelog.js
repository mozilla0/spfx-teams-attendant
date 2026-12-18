// Bettet CHANGELOG.md aus dem Repo-Root beim Build in die Konsole ein.
// Läuft automatisch vor «npm run build» (prebuild) und erzeugt
// src/webparts/vermittlung/changelog.generated.ts
'use strict';
const fs = require('fs');
const path = require('path');

const source = path.join(__dirname, '..', '..', 'CHANGELOG.md');
const target = path.join(__dirname, '..', 'src', 'webparts', 'vermittlung', 'changelog.generated.ts');

const releases = [];
for (const raw of fs.readFileSync(source, 'utf8').split(/\r?\n/)) {
  const line = raw.replace(/\s+$/, '');
  const head = /^## \[([^\]]+)\]\s*[–-]\s*(.+)$/.exec(line);
  if (head) {
    releases.push({ version: head[1], date: head[2].trim(), sections: [] });
    continue;
  }
  const release = releases[releases.length - 1];
  if (!release) continue;
  if (line.startsWith('### ')) {
    release.sections.push({ title: line.slice(4).trim(), items: [] });
  } else if (line.startsWith('- ')) {
    const section = release.sections[release.sections.length - 1];
    if (section) section.items.push(line.slice(2).trim());
  } else if (/^\s{2,}\S/.test(line)) {
    const section = release.sections[release.sections.length - 1];
    if (section && section.items.length) section.items[section.items.length - 1] += ' ' + line.trim();
  }
}

// TypeScript-Literal mit einfachen Anführungszeichen (wie im übrigen Code)
function literal(value, indent) {
  const next = indent + '  ';
  if (typeof value === 'string') return "'" + value.replace(/\\/g, '\\\\').replace(/'/g, "\\'") + "'";
  if (Array.isArray(value)) {
    if (!value.length) return '[]';
    return '[\n' + value.map((v) => next + literal(v, next)).join(',\n') + '\n' + indent + ']';
  }
  return '{\n' + Object.keys(value).map((k) => next + k + ': ' + literal(value[k], next)).join(',\n') + '\n' + indent + '}';
}

const pkg = require('../package.json');
if (!releases.length || releases[0].version !== pkg.version) {
  throw new Error(`Oberste Version im CHANGELOG.md (${releases[0] && releases[0].version}) ≠ package.json (${pkg.version})`);
}

const out =
  '// Automatisch erzeugt aus CHANGELOG.md (scripts/changelog.js) – nicht von Hand ändern.\n' +
  'export interface IChangelogSection {\n  title: string;\n  items: string[];\n}\n\n' +
  'export interface IRelease {\n  version: string;\n  date: string;\n  sections: IChangelogSection[];\n}\n\n' +
  `export const RELEASES: IRelease[] = ${literal(releases, '')};\n`;
fs.writeFileSync(target, out);
console.log(`Changelog eingebettet: ${releases.length} Versionen, oberste ${releases[0].version}`);
