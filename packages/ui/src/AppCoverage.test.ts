// tests/apps/COVERAGE.md names a test for everything the phone and tablet apps can do, or says why there is none.
// This test reads the app's own lists: whatever is new must get its line.
import { describe, expect, it } from 'vitest';
import { createActions, TOOL_ICONS } from './app/actions';
import { createI18n, LANGUAGES } from './i18n';
import { LESSONS } from './lessons/lessons';
import { Controller } from './store/controller';
import { createAppStore } from './store/store';
import { createMockEngine } from './testing/mockEngine';

const one = (files: Record<string, string>) => Object.values(files)[0];
const COVERAGE = one(import.meta.glob<string>('../../../tests/apps/COVERAGE.md', { query: '?raw', import: 'default', eager: true }));
const FORMATS = one(import.meta.glob<string>('../../../crates/kasnak-formats/src/lib.rs', { query: '?raw', import: 'default', eager: true }));
const STORE = one(import.meta.glob<string>('./store/store.ts', { query: '?raw', import: 'default', eager: true }));
const UI = Object.values(import.meta.glob<string>(['./**/*.tsx', '!./**/*.test.tsx'], { query: '?raw', import: 'default', eager: true })).join('\n');
const SCENARIOS = import.meta.glob<string>('../../../tests/apps/scenarios/*.mjs', { query: '?raw', import: 'default', eager: true });
const all = (text: string, re: RegExp) => [...new Set([...text.matchAll(re)].map((m) => m[1]))];

function inventory(): Map<string, string> {
  const i18n = createI18n('en');
  const c = new Controller(createMockEngine({ platform: 'mobile' }), createAppStore(), i18n);
  const items = new Map<string, string>();
  const t = (key: string) => String(i18n.t(key, { defaultValue: '' }));
  for (const a of createActions(c)) if (a.available !== false) items.set(`command ${a.id}`, t(a.label));
  for (const id of Object.keys(TOOL_ICONS)) items.set(`tool ${id}`, t(`tools.${id}`));

  for (const id of all(UI, /<PanelGroup\b[^>]* id="([\w.]+)"/g)) items.set(`panel ${id}`, '');
  const dialogs = /export type DialogState =([\s\S]*?);\n(?:\/\/|\n|export)/.exec(STORE)![1];
  for (const kind of all(dialogs, /kind: '(\w+)'/g)) items.set(`window ${kind}`, '');
  for (const l of LESSONS) items.set(`lesson ${l.id}`, t(`lessons.${l.id}.title`));
  for (const l of LANGUAGES) items.set(`language ${l.id}`, l.name);
  for (const f of all(/pub enum Format \{([\s\S]*?)\n\}/.exec(FORMATS)![1], /^ {4}(\w+),/gm)) {
    items.set(`import ${f.toLowerCase()}`, '');
    if (!/matches!\(self, ([^)]*)\)/.exec(/fn can_write[\s\S]*?\n {4}\}/.exec(FORMATS)![0])![1].includes(`Format::${f}`)) items.set(`export ${f.toLowerCase()}`, '');
  }
  return items;
}

/** `| \`key\` | name | test |` */
const LINE = /^\| `([^`]+)` \| (.*?) \| (.*?) \|$/gm;

describe('everything the apps can do', () => {
  const items = inventory();
  const lines = new Map([...COVERAGE.matchAll(LINE)].map((m) => [m[1], { name: m[2], test: m[3] }]));

  it('has a line in tests/apps/COVERAGE.md, and nothing else has', () => {
    expect([...items].filter(([k]) => !lines.has(k)).map(([k, name]) => `| \`${k}\` | ${name} | TODO |`), 'missing').toEqual([]);
    expect([...lines.keys()].filter((k) => !items.has(k) && !k.startsWith('other ')), 'gone from the app').toEqual([]);
    for (const [k, name] of items) if (name) expect(lines.get(k)!.name, k).toBe(name);
  });

  it('names a scenario that exists, or the reason why not', () => {
    for (const [k, { test }] of lines) {
      if (/^not: .{10,}/.test(test)) continue;
      const id = k.slice(k.indexOf(' ') + 1);
      for (const file of test.split(', ')) expect(SCENARIOS[`../../../tests/apps/scenarios/${file}.mjs`] ?? `no file ${file}`, `${k} in ${file}.mjs`).toContain(id);
    }
  });
});
