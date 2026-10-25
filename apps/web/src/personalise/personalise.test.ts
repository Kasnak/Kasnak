// Personalisation mode (LT-23): the pure model and the engine session (against a small fake engine).
import { describe, expect, it } from 'vitest';
import type { Command, Design, EngineApi, KObject, NamedFile, PatternData, Roster } from '@kasnak/engine-api';
import {
  addTable,
  columnsOf,
  crc32,
  fieldsOf,
  formatDuration,
  makeFieldsCommand,
  parseTable,
  rosterOf,
  rowCommand,
  rowKey,
  safeStem,
  setCell,
  storedRoster,
  zipFiles,
} from './model';
import { PersonaliseSession, countStitches } from './session';
import { pickLanguage, t } from './strings';

const text = (id: string, value: string, placeholder?: string): KObject =>
  ({
    id,
    name: value,
    thread: 0,
    shape: { type: 'text', text: value, placeholder: placeholder ?? null },
    stitch: { type: 'satin' },
    visible: true,
    locked: false,
  }) as unknown as KObject;

const design = (objects: KObject[], roster: Roster | null = null): Design =>
  ({
    meta: { name: 'Team shirt', author: '', notes: '', created: null, modified: null },
    settings: { machine: 'pfaff', hoop: null, fabric: 'cotton', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: 3 },
    palette: [{ color: '#ff0000', name: 'Red' }],
    objects,
    roster,
  }) as unknown as Design;

describe('personalise model', () => {
  it('finds name fields and the list columns', () => {
    const d = design([text('a', 'NAME', 'Name'), text('b', 'Logo'), text('c', '10', 'Number')], { columns: ['Number', 'Club'], rows: [['7', 'X']] });
    expect(fieldsOf(d).map((f) => f.column)).toEqual(['Name', 'Number']);
    expect(columnsOf(d)).toEqual(['Number', 'Club', 'Name']);
    expect(rosterOf(d)).toEqual({ columns: ['Number', 'Club', 'Name'], rows: [['7', 'X', '']] });
  });

  it('turns plain texts into name fields without clashing names', () => {
    const d = design([text('a', 'X', 'Name'), text('b', 'Logo'), text('c', 'Other')]);
    const cmd = makeFieldsCommand(d) as Extract<Command, { type: 'batch' }>;
    const names = cmd.commands.map((c) => ((c as { object: KObject }).object.shape as { placeholder: string }).placeholder);
    expect(names).toEqual(['Name 2', 'Name 3']);
    expect(makeFieldsCommand(design([text('a', 'X', 'Name')]))).toBeNull();
  });

  it('reads pasted tables and CSV files', () => {
    expect(parseTable('Ali\nAyşe\n\nZeynep\n')).toEqual([['Ali'], ['Ayşe'], ['Zeynep']]);
    expect(parseTable('﻿Name;Number\r\n"Kaya; Ali";7\r\n')).toEqual([['Name', 'Number'], ['Kaya; Ali', '7']]);
    expect(parseTable('a\tb\n"say ""hi"""\tc')).toEqual([['a', 'b'], ['say "hi"', 'c']]);
    expect(parseTable('x,y\n1,2')).toEqual([['x', 'y'], ['1', '2']]);
  });

  it('adds tables by header or in column order', () => {
    const r: Roster = { columns: ['Name', 'Number'], rows: [['Ali', '1'], ['', '']] };
    const byHeader = addTable(r, [['number', 'NAME'], ['9', 'Can']]);
    expect(byHeader.added).toBe(1);
    expect(byHeader.roster.rows).toEqual([['Ali', '1'], ['Can', '9']]);
    const plain = addTable(r, [['Deniz', '4'], ['Ece']]);
    expect(plain.roster.rows.slice(1)).toEqual([['Deniz', '4'], ['Ece', '']]);
    expect(addTable({ columns: [], rows: [] }, [['x']]).added).toBe(0);
  });

  it('stores only rows with names and builds the preview command of a row', () => {
    const r = setCell({ columns: ['Name'], rows: [] }, 2, 0, ' Ayşe ');
    expect(r.rows).toEqual([[''], [''], [' Ayşe ']]);
    expect(storedRoster(r)).toEqual({ columns: ['Name'], rows: [['Ayşe']] });
    expect(storedRoster({ columns: ['Name'], rows: [['']] })).toBeNull();
    const d = design([text('a', 'NAME', 'Name'), text('b', 'Logo')]);
    const cmd = rowCommand(d, r, 2) as Extract<Command, { type: 'batch' }>;
    expect(cmd.commands).toHaveLength(1);
    expect(((cmd.commands[0] as { object: KObject }).object.shape as { text: string }).text).toBe('Ayşe');
    expect(rowCommand(d, r, 0)).toBeNull(); // empty cell keeps the template text
    expect(rowKey(r, 2)).toBe('["Ayşe"]');
  });

  it('formats durations and file names', () => {
    expect(formatDuration(45)).toBe('45 s');
    expect(formatDuration(725)).toBe('12 min 05 s');
    expect(formatDuration(3720)).toBe('1 h 02 min');
    expect(formatDuration(Number.NaN)).toBe('–');
    expect(formatDuration(725, 'tr')).toBe('12 dk 05 sn');
    expect(safeStem('Team: "A/B"')).toBe('Team_ _A_B_');
    expect(safeStem('  ')).toBe('design');
  });

  it('writes a valid stored ZIP with UTF-8 names', () => {
    expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
    const files: NamedFile[] = [
      { name: 'Ayşe.dst', bytes: new Uint8Array([1, 2, 3]) },
      { name: 'Ayşe.dst', bytes: new Uint8Array([4]) },
    ];
    const zip = zipFiles(files);
    const v = new DataView(zip.buffer);
    expect(v.getUint32(0, true)).toBe(0x04034b50);
    const end = zip.length - 22;
    expect(v.getUint32(end, true)).toBe(0x06054b50);
    expect(v.getUint16(end + 10, true)).toBe(2);
    const central = v.getUint32(end + 16, true);
    expect(v.getUint32(central, true)).toBe(0x02014b50);
    // First entry: name and data, CRC matches.
    const nameLen = v.getUint16(26, true);
    expect(new TextDecoder().decode(zip.subarray(30, 30 + nameLen))).toBe('Ayşe.dst');
    expect(Array.from(zip.subarray(30 + nameLen, 33 + nameLen))).toEqual([1, 2, 3]);
    expect(v.getUint32(14, true)).toBe(crc32(new Uint8Array([1, 2, 3])));
    // The repeated name was made unique.
    const second = 30 + nameLen + 3;
    const n2 = v.getUint16(second + 26, true);
    expect(new TextDecoder().decode(zip.subarray(second + 30, second + 30 + n2))).toBe('Ayşe (2).dst');
  });

  it('picks the language and fills arguments', () => {
    expect(pickLanguage('tr', ['en-US'])).toBe('tr');
    expect(pickLanguage('system', ['tr-TR'])).toBe('tr');
    expect(pickLanguage(null, ['de'])).toBe('en');
    expect(t('tr', 'previewOf', { n: 2, count: 12 })).toBe('İsim 2 / 12');
  });
});

// ----- the session against a fake engine ---------------------------------------------------------

function stitchBuffer(count: number): ArrayBuffer {
  const b = new ArrayBuffer(count * 12);
  const u = new Uint32Array(b);
  for (let i = 0; i < count; i++) u[i * 3 + 2] = i === count - 1 ? 5 : 0;
  return b;
}

function fakeEngine(initial: Design) {
  let main = initial;
  const calls: string[] = [];
  const applied: Command[] = [];
  const settings = new Map<string, unknown>();
  const makeDoc = (getDesign: () => Design, setDesign: (d: Design) => void, tag: string): EngineApi => {
    let undoStack: Design[] = [];
    const nameLength = (d: Design = getDesign()) => {
      return d.objects.reduce((n, o) => n + (o.shape.type === 'text' ? (o.shape as { text: string }).text.length : 0), 0);
    };
    const doc = {
      platform: 'web',
      features: {},
      host: { loadSetting: async (k: string) => settings.get(k) ?? null },
      async design() {
        calls.push(`${tag}.design`);
        return getDesign();
      },
      async openFile(name: string) {
        calls.push(`${tag}.openFile:${name}`);
        if (tag === 'scratch') setDesign(main);
        return [];
      },
      async saveKas() {
        return new Uint8Array([0x50, 0x4b]);
      },
      async apply(cmd: Command) {
        calls.push(`${tag}.apply:${cmd.type}`);
        applied.push(cmd);
        undoStack.push(getDesign());
        let d = getDesign();
        const one = (c: Command) => {
          if (c.type === 'set_roster') d = { ...d, roster: c.roster };
          if (c.type === 'update_object') d = { ...d, objects: d.objects.map((o) => (o.id === c.object.id ? c.object : o)) };
          if (c.type === 'batch') c.commands.forEach(one);
        };
        one(cmd);
        if (tag === 'scratch' && nameLength(d) > 30) {
          const e = new Error('Kasnak Web designs can have up to 30,000 stitches');
          e.name = 'LimitError';
          undoStack.pop();
          throw e;
        }
        setDesign(d);
        return { revision: 1, canUndo: true, canRedo: false, undoLabel: null, redoLabel: null };
      },
      async undo() {
        calls.push(`${tag}.undo`);
        const prev = undoStack.pop();
        if (prev) setDesign(prev);
        return { revision: 1, canUndo: false, canRedo: true, undoLabel: null, redoLabel: null };
      },
      async stats() {
        return { stitch_count: nameLength() * 100, estimated_seconds: nameLength() * 10 };
      },
      async pattern(): Promise<PatternData> {
        return { revision: 1, buffer: stitchBuffer(nameLength() + 1), threads: [] };
      },
      async machines() {
        return [{ id: 'pfaff', formats: ['vp3', 'pes', 'sew'] }];
      },
      async closeDocument() {
        calls.push(`${tag}.close`);
      },
    } as unknown as EngineApi;
    return doc;
  };
  let scratchDesign = initial;
  const scratch = makeDoc(() => scratchDesign, (d) => (scratchDesign = d), 'scratch');
  const engine = makeDoc(() => main, (d) => (main = d), 'main') as EngineApi & Record<string, unknown>;
  engine.createDocument = async () => {
    calls.push('createDocument');
    return scratch;
  };
  engine.exportRoster = async (format: string, options: { combined: boolean }) => {
    calls.push(`exportRoster:${format}:${options.combined}`);
    return (main.roster?.rows ?? []).map((r) => ({ name: `${r[0]}.${format}`, bytes: new Uint8Array([1]) }));
  };
  return { engine: engine as EngineApi, calls, applied, settings, main: () => main };
}

describe('personalise session', () => {
  it('opens a template, stores the list once per change and exports through exportRoster', async () => {
    const f = fakeEngine(design([text('a', 'NAME', 'Name')]));
    const s = new PersonaliseSession(f.engine);
    await s.open('shirt', new Uint8Array([0x50, 0x4b]));
    expect(f.calls).toContain('main.openFile:shirt.kas');
    expect(s.fields.map((x) => x.column)).toEqual(['Name']);
    expect(s.roster).toEqual({ columns: ['Name'], rows: [] });

    const r = { columns: ['Name'], rows: [['Ali'], ['Ayşe'], ['']] };
    await s.saveRoster(r);
    await s.saveRoster(r); // unchanged: no second undo step
    expect(f.applied.filter((c) => c.type === 'set_roster')).toHaveLength(1);
    expect(f.main().roster).toEqual({ columns: ['Name'], rows: [['Ali'], ['Ayşe']] });

    expect(await s.formats()).toEqual(['vp3', 'pes', 'dst', 'jef', 'exp', 'tap']);
    const files = await s.export('vp3', false);
    expect(files.map((x) => x.name)).toEqual(['Ali.vp3', 'Ayşe.vp3']);
    expect(f.calls).toContain('exportRoster:vp3:false');
  });

  it('plans each name in a scratch document and caches the numbers', async () => {
    const f = fakeEngine(design([text('a', 'NAME', 'Name')]));
    const s = new PersonaliseSession(f.engine);
    await s.open('shirt.kas', new Uint8Array([1]));
    s.roster = { columns: ['Name'], rows: [['Ali'], ['A very very long name that is too large']] };
    const first = await s.rowResult(0);
    expect(first.stats).toEqual({ stitches: 300, seconds: 30 });
    expect(countStitches(first.pattern!.buffer)).toBe(3);
    expect(s.cachedStats(0)).toEqual({ stitches: 300, seconds: 30 });
    // The scratch document is back at the template after each name.
    expect(f.calls.filter((c) => c === 'scratch.undo')).toHaveLength(1);
    const big = await s.rowResult(1);
    expect(big.stats.error?.name).toBe('LimitError');
    expect(f.calls.filter((c) => c === 'createDocument')).toHaveLength(1);
    // The template text keeps its numbers (an empty cell = no change, nothing applied).
    s.roster = { columns: ['Name'], rows: [['']] };
    expect((await s.rowResult(0)).stats.stitches).toBe(400);
    await s.dispose();
    expect(f.calls).toContain('scratch.close');
  });

  it('makes name fields from plain texts and lists the editor templates', async () => {
    const f = fakeEngine(design([text('a', 'Logo')]));
    f.settings.set('ui.templates', [{ id: '1', name: 'Shirt', kas: 'UEs=', preview: null }, { bad: true }]);
    const s = new PersonaliseSession(f.engine);
    await s.open('x.kas', new Uint8Array([1]));
    expect(s.fields).toEqual([]);
    expect(await s.makeFields()).toBe(true);
    expect(s.fields.map((x) => x.column)).toEqual(['Name']);
    expect((await s.templates()).map((x) => x.name)).toEqual(['Shirt']);
  });
});
