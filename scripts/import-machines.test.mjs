// Tests of the machine-list importer on the hand-made sample: node --test scripts/import-machines.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildList, formatMachines, PINNED_IDS, presetsFrom } from './import-machines.mjs';

const read = (rel) => JSON.parse(readFileSync(new URL(rel, import.meta.url), 'utf8'));
const pinnedOnly = read('../crates/kasnak-core/data/machines.json').filter((m) => PINNED_IDS.includes(m.id));
const sample = read('./import-machines.sample.json').machines;

test('keeps the original profiles first; research only adds facts and hoops (D-45)', () => {
  const { machines } = buildList(pinnedOnly, sample);
  assert.deepEqual(machines.slice(0, PINNED_IDS.length).map((m) => m.id), PINNED_IDS);
  const before = pinnedOnly.find((m) => m.id === 'pfaff-creative-1.5');
  const now = machines.find((m) => m.id === 'pfaff-creative-1.5'); // research id pfaff-creative-1-5
  assert.equal(now.max_stitch, before.max_stitch); // research max_stitch_mm 3 ignored
  assert.deepEqual(
    now.hoops.map((h) => [h.id, h.included ?? null, !!h.legacy]),
    [
      ['creative-240x150', true, false],
      ['creative-all-fabric-hoop-ii', false, false],
      ['creative-petite-square-hoop', false, false],
      ['creative-120x115', null, true], // the older size stays last
    ],
  );
  assert.deepEqual([now.speed, now.class], [800, 'home']);
  // importing again changes nothing
  assert.deepEqual(buildList(machines, sample).machines, machines);
});

test('converts, validates and sorts research entries', () => {
  const { machines, skipped } = buildList(pinnedOnly, sample);
  const added = machines.slice(PINNED_IDS.length);
  assert.deepEqual(added.map((m) => `${m.class} ${m.brand} ${m.model}`), [
    'home Janome Sample J',
    'home Other Co Basic 4',
    'home Sample Co Home 100',
    'home-multi Sample Co Multi 10',
    'commercial Sample Co Pro 1',
    'industrial Sample Co Ind 1506',
  ]);
  assert.deepEqual(skipped.map((s) => s.entry), ['Sample Co No format', 'Sample Co Art only', 'Sample Co Toy', 'Sample Co Home 100 again']);
  assert.match(skipped[1].errors[0], /no format Kasnak writes/);

  const home = added.find((m) => m.model === 'Home 100');
  assert.deepEqual(home.formats, ['pes', 'dst']); // pec left out
  assert.equal(home.max_stitch, 7); // Kasnak's quality limit, not the maker's 12.7
  assert.equal(home.min_stitch, 0.3);
  assert.equal(home.notes, 'Hoops larger than the sewing field are listed with the area the machine can sew.'); // research notes not copied
  // landscape, clipped to the 180 × 130 field, comes-with first, optional last
  assert.deepEqual(home.hoops, [
    { id: 'large-5x7', name: 'Large 5x7', width: 180, height: 130, included: true },
    { id: 'multi-5x12', name: 'Multi 5x12', width: 180, height: 127 },
    { id: 'optional-4x4', name: 'Optional 4x4', width: 100, height: 100, included: false },
  ]);
  const ind = added.find((m) => m.model === 'Ind 1506');
  assert.deepEqual(ind.formats, ['dst']); // assumed for industrial machines
  assert.match(ind.notes, /File format assumed \(DST\)/);
  assert.deepEqual([ind.needles, ind.color_change, ind.trim_mode, ind.max_jump], [24, 'needle_change', { type: 'jumps', count: 3 }, 12.1]);
  assert.deepEqual([ind.heads, ind.cap, ind.sources], [6, true, ['https://example.com/ind-1506']]);
  assert.deepEqual(ind.hoops.map((h) => [h.name, h.width, h.height, h.shape]), [['Round 15', 150, 150, 'oval'], ['Too big', 500, 400, undefined]]);
  assert.deepEqual(added.find((m) => m.model === 'Sample J').formats, ['jef']); // the brand's format
  const basic = added.find((m) => m.model === 'Basic 4');
  assert.deepEqual([basic.trimmer, basic.trim_mode, basic.unverified], [false, { type: 'none' }, true]);
  assert.equal(basic.hoops[0].name, 'Sewing field 100 × 100 mm');
  assert.match(basic.notes, /not confirmed/);
  assert.equal(added.find((m) => m.model === 'Pro 1').min_stitch, 0.5);
});

test('hoop presets: landscape, by system, no repeats', () => {
  const presets = presetsFrom([
    { brand: 'Zed', system: 'Zed home', name: '5x7', width: 130, height: 180, shape: 'rect' },
    { brand: 'Zed', system: 'Zed home', name: '5x7', width: 180, height: 130, shape: 'rect' },
    { brand: 'Ace', system: 'Ace', name: 'Round', width: 120, height: 120, shape: 'round' },
    { brand: 'Ace', system: 'Ace', name: 'Tiny', width: 5, height: 5 },
  ]);
  assert.deepEqual(presets, [
    { system: 'Ace', brand: 'Ace', name: 'Round', width: 120, height: 120, shape: 'oval' },
    { system: 'Zed home', brand: 'Zed', name: '5x7', width: 180, height: 130 },
  ]);
});

test('formats the file stably, one hoop per line', () => {
  const { machines } = buildList(pinnedOnly, sample);
  const text = formatMachines(machines);
  assert.deepEqual(JSON.parse(text), machines);
  assert.match(text, /\n {6}\{"id": "large-5x7", "name": "Large 5x7", "width": 180, "height": 130, "included": true\},\n/);
  assert.equal(formatMachines(JSON.parse(text)), text);
});

test('refuses a list without the original profiles', () => {
  assert.throws(() => buildList(pinnedOnly.slice(1), []), /lacks the original profiles generic-vp3/);
});
