// System-clipboard text form (D-39) with groups (D-43, ui-arrange K1): round trip, backward
// compatibility with text from older builds, robustness against malformed groups, and a paste
// from "another window" that rebuilds the groups with new ids.

import { describe, expect, it } from 'vitest';
import type { Design, Group } from '@kasnak/engine-api';
import { CLIPBOARD_PREFIX, makeClipboard, parseClipboard, serializeClipboard } from './clipboard';
import { makePathObject } from './objects';
import { rectanglePath } from './shapes';
import { createMockEngine } from '../testing/mockEngine';
import { createI18n } from '../i18n';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';

const sq = (x: number, name: string) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + 10, y: 10 }), 0, name);

function sample() {
  const [a, b, c] = [sq(0, 'A'), sq(20, 'B'), sq(40, 'C')];
  const design: Design = { ...createMockEngine().mock.getDesign(), objects: [a, b, c] };
  const groups: Group[] = [
    { id: 'outer', name: 'Outer', parent: null, members: [c.id], collapsed: true },
    { id: 'inner', name: 'Inner', parent: 'outer', members: [a.id, b.id] },
  ];
  const data = makeClipboard(design, design.objects, {}, 'tab-1');
  data.groups = groups;
  return { a, b, c, design, data, groups };
}

describe('clipboard text with groups', () => {
  it('round-trips groups (nested, collapsed) through the text form', () => {
    const { data, groups } = sample();
    const back = parseClipboard(serializeClipboard(data));
    expect(back?.groups).toEqual(groups);
    expect(back?.objects).toHaveLength(3);
    expect(back?.sourceTab).toBeNull();
  });

  it('writes no groups field without groups and reads text from older builds', () => {
    const { data } = sample();
    delete data.groups;
    const text = serializeClipboard(data);
    expect(JSON.parse(text.slice(CLIPBOARD_PREFIX.length))).not.toHaveProperty('groups');
    const back = parseClipboard(text);
    expect(back).not.toBeNull();
    expect(back).not.toHaveProperty('groups');
    // Text written by a build before groups: exactly the old fields.
    const { stamp, objects, threads, bounds, machine } = data;
    const old = parseClipboard(CLIPBOARD_PREFIX + JSON.stringify({ stamp, objects, threads, bounds, machine }));
    expect(old?.objects).toHaveLength(3);
    expect(old?.groups).toBeUndefined();
  });

  it('keeps the old fields unchanged when groups are added (older builds ignore the new field)', () => {
    const { data } = sample();
    const v = JSON.parse(serializeClipboard(data).slice(CLIPBOARD_PREFIX.length));
    expect(Object.keys(v).sort()).toEqual(['bounds', 'groups', 'machine', 'objects', 'stamp', 'threads']);
    expect(v.objects).toEqual(data.objects);
    expect(v.threads).toEqual(data.threads);
  });

  it('drops malformed groups but still pastes the objects', () => {
    const { a, b, c, data } = sample();
    const bad = (groups: unknown) => {
      const { stamp, objects, threads, bounds, machine } = data;
      return parseClipboard(CLIPBOARD_PREFIX + JSON.stringify({ stamp, objects, threads, bounds, machine, groups }));
    };
    expect(bad('nope')?.groups).toBeUndefined();
    expect(bad(42)?.objects).toHaveLength(3);
    const parsed = bad([
      null,
      'x',
      { id: 7, name: 'bad id', members: [a.id] },
      { id: 'g1', name: 'Ok', parent: 'missing', members: [a.id, 'not-copied', 5, a.id] },
      { id: 'g1', name: 'Duplicate id', members: [b.id] },
      { id: 'g2', name: 42, members: [a.id, b.id], collapsed: 'yes' }, // a is already in g1
      { id: 'g3', name: 'No members', members: [] },
      { id: 'g4', name: 'No list', members: 'all' },
      { id: 'self', name: 'Self parent', parent: 'self', members: [c.id] },
    ]);
    expect(parsed?.objects).toHaveLength(3);
    expect(parsed?.groups).toEqual([
      { id: 'g1', name: 'Ok', parent: null, members: [a.id] },
      { id: 'g2', name: '', parent: null, members: [b.id] },
      { id: 'self', name: 'Self parent', parent: null, members: [c.id] },
    ]);
    // A group with only an (empty) child group is pruned together with it.
    expect(bad([{ id: 'p', name: 'P', members: [] }, { id: 'k', name: 'K', parent: 'p', members: ['gone'] }])?.groups).toBeUndefined();
  });

  it('a paste from another Kasnak window rebuilds the groups with new ids', async () => {
    const { a, b, c, data } = sample();
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const store = createAppStore();
    const ctl = new Controller(engine, store, createI18n('en'));
    await ctl.init();
    await ctl.settled();
    // Text from another window: a different stamp than this window's app clipboard.
    expect(await ctl.pasteFromEvent(serializeClipboard({ ...data, stamp: 'other-window' }))).toBe(true);
    await ctl.settled();
    const d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(3);
    const ids = d.objects.map((o) => o.id);
    expect(ids.some((id) => [a.id, b.id, c.id].includes(id))).toBe(false);
    const outer = d.groups!.find((g) => g.name === 'Outer')!;
    const inner = d.groups!.find((g) => g.name === 'Inner')!;
    expect(outer.id).not.toBe('outer');
    expect(inner.parent).toBe(outer.id);
    expect(outer.collapsed).toBe(true);
    expect(inner.members).toEqual([ids[0], ids[1]]);
    expect(outer.members).toEqual([ids[2]]);
    // one undo step removes objects and groups together
    await ctl.undo();
    await ctl.settled();
    expect(engine.mock.getDesign().objects).toHaveLength(0);
    expect(engine.mock.getDesign().groups ?? []).toHaveLength(0);
    ctl.dispose();
  });
});
