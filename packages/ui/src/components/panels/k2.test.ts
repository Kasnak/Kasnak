// ui-panels (K1/K2) pure helpers: legacy values, user hoops / fabrics, stabiliser advice,
// gradient density, new-object stitches.

import { describe, expect, it } from 'vitest';
import { defaultStitch, type Hoop, type KObject, type MachineProfile } from '@kasnak/engine-api';
import { makePathObject } from '../../lib/objects';
import { rectanglePath } from '../../lib/shapes';
import { anchorOf, common, LEGACY_DEFAULTS, stitchParam, travelLengthOf, withStitchField } from './legacy';
import { hoopChoices, hoopInputErrors, hoopSettingsPatch, newUserHoop, sanitizeHoopPrefs, DEFAULT_HOOP_PREFS } from '../../lib/userHoops';
import { fabricSettingsPatch, makeUserFabric, parseKasfabric, sanitizeFabric, serializeKasfabric } from '../../lib/userFabrics';
import { adviceFromNotes, stabiliserAdvice } from '../../lib/stabiliser';
import { addStop, factorAt, normalizeProfile, removeStop } from './DensityProfileEditor';
import { stitchForNew } from '../../lib/newStitch';
import { availableStitchKinds, objectAngle, withAngle } from '../../lib/objects';
import { defaultRunStyle } from './K2Params';
import { machineInputErrors, machineSettingsPatch, makeUserMachine, parseKasmachine, sanitizeMachine, sanitizeMachines, serializeKasmachine } from '../../lib/userMachines';

const rect = (): KObject => makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 20 }), 0, 'R');

/** A satin as saved before wave K2 (no K2 fields). */
function legacySatin(): KObject {
  return {
    ...rect(),
    stitch: { type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null },
  };
}

describe('legacy values (D-45)', () => {
  it('missing fields read as the old behaviour, present fields as stored', () => {
    const old = legacySatin();
    expect(stitchParam(old, 'auto_spacing')).toBe(false);
    expect(stitchParam(old, 'push_comp')).toBe(0);
    expect(stitchParam(old, 'corner')).toBe('fan');
    expect(stitchParam(old, 'layers')).toBe(1);
    expect(stitchParam(old, 'spacing')).toBe(0.4);
    const fresh = { ...rect(), stitch: defaultStitch('satin') };
    expect(stitchParam(fresh, 'auto_spacing')).toBe(true);
    expect(stitchParam(fresh, 'push_comp')).toBeNull();
    expect(LEGACY_DEFAULTS.fill?.random_offset).toBe(0);
    expect(LEGACY_DEFAULTS.applique?.cover).toBe('satin');
  });

  it('writing one field leaves the missing ones missing', () => {
    const n = withStitchField(legacySatin(), 'satin', 'spacing', 0.5);
    expect(n.stitch).toMatchObject({ spacing: 0.5 });
    for (const k of ['auto_spacing', 'push_comp', 'corner', 'layers', 'along', 'keep_long', 'rough_edge', 'density_profile', 'pull_comp_sides']) {
      expect(k in n.stitch, k).toBe(false);
    }
    // other stitch types are untouched
    const f = rect();
    expect(withStitchField(f, 'satin', 'spacing', 0.5)).toBe(f);
  });

  it('design settings: start / end auto and travel 2.5 mm when missing', () => {
    const s = { machine: 'm', hoop: null, fabric: 'f', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: 1 };
    expect(anchorOf(s, 'start')).toEqual({ type: 'auto' });
    expect(travelLengthOf(s)).toBe(2.5);
    expect(travelLengthOf({ ...s, travel_length: 1.5 })).toBe(1.5);
  });

  it('common value or mixed', () => {
    const a = rect();
    const b = { ...rect(), stitch: { ...defaultStitch('fill'), spacing: 0.6 } } as KObject;
    expect(common([a, a], (o) => stitchParam(o, 'spacing'))).toEqual({ value: 0.4, mixed: false });
    expect(common([a, b], (o) => stitchParam(o, 'spacing')).mixed).toBe(true);
  });
});

describe('new stitch kinds and run styles', () => {
  it('closed shapes offer stipple, cross and open fill with advanced stitches', () => {
    expect(availableStitchKinds(rect(), true)).toEqual(expect.arrayContaining(['stipple', 'cross', 'open_fill']));
    expect(availableStitchKinds(rect(), false)).not.toContain('stipple');
  });

  it('open fills have a fixed angle like fills', () => {
    const o = { ...rect(), stitch: defaultStitch('open_fill') };
    expect(objectAngle(o)).toBe(45);
    expect(withAngle(o, 100).stitch).toMatchObject({ type: 'open_fill', angle_deg: 100 });
    expect(withAngle(o, null)).toBe(o);
  });

  it('run style defaults match the engine', () => {
    expect(defaultRunStyle('stem')).toEqual({ type: 'stem', width: 1.2 });
    expect(defaultRunStyle('blanket')).toEqual({ type: 'blanket', tooth_length: 2.5, spacing: 2.5, flip: false });
    expect(defaultRunStyle('alternating')).toEqual({ type: 'alternating', every: 2 });
    expect(defaultRunStyle('handmade')).toEqual({ type: 'handmade', randomness: 0.5 });
  });

  it('new lines: run styles, open zigzag; new fills: the new kinds', () => {
    const prefs = { newFill: 'stipple' as const, newLine: 'stem' as const, newLineWidth: 4 };
    expect(stitchForNew(true, prefs, true).type).toBe('stipple');
    expect(stitchForNew(true, prefs, false).type).toBe('fill');
    expect(stitchForNew(false, prefs, true)).toMatchObject({ type: 'run', style: { type: 'stem', width: 1.2 } });
    expect(stitchForNew(false, { ...prefs, newLine: 'zigzag' }, true)).toMatchObject({ type: 'satin', width: 4, spacing: 2, auto_spacing: false });
    expect(stitchForNew(false, { ...prefs, newLine: 'back' }, false)).toMatchObject({ type: 'run', style: { type: 'back' } });
  });
});

describe('user hoops (HO-03)', () => {
  const machine = { hoops: [{ id: 'h1', name: '100 × 100 mm', width: 100, height: 100 }] } as unknown as MachineProfile;

  it('validates input and makes hoops', () => {
    expect(hoopInputErrors('', 100, 100)).toEqual(['hoops.errorName']);
    expect(hoopInputErrors('Mag', 10, 100)).toEqual(['hoops.errorSize']);
    expect(hoopInputErrors('Mag', 130, 180)).toEqual([]);
    const h = newUserHoop(' Magnetic ', 130.123, 180, 'oval');
    expect(h).toMatchObject({ name: 'Magnetic', width: 130.12, height: 180, shape: 'oval' });
    expect(h.id.startsWith('user-')).toBe(true);
  });

  it('sanitizes stored prefs', () => {
    expect(sanitizeHoopPrefs(null)).toEqual(DEFAULT_HOOP_PREFS);
    const p = sanitizeHoopPrefs({
      mine: [{ id: 'user-a', name: 'A', width: 100, height: 100 }, { id: 'user-a', name: 'dup', width: 100, height: 100 }, { id: 'x', width: 'big' }, 'junk'],
      favourites: ['h1', 'h1', 3],
      favouritesOnly: 'yes',
    });
    expect(p.mine).toEqual([{ id: 'user-a', name: 'A', width: 100, height: 100, shape: 'rect' }]);
    expect(p.favourites).toEqual(['h1']);
    expect(p.favouritesOnly).toBe(false);
  });

  it('lists machine hoops, my hoops and the design hoop; favourites filter keeps the current one', () => {
    const mine: Hoop = { id: 'user-m', name: 'Mag', width: 130, height: 180, shape: 'rect' };
    const fromDesign: Hoop = { id: 'user-d', name: 'Other PC', width: 200, height: 200, shape: 'oval' };
    const prefs = { mine: [mine], favourites: ['user-m'], favouritesOnly: false };
    const all = hoopChoices(machine, { hoop: 'h1', custom_hoop: fromDesign }, prefs);
    expect(all.map((c) => [c.hoop.id, c.source])).toEqual([
      ['h1', 'machine'],
      ['user-m', 'mine'],
      ['user-d', 'design'],
    ]);
    const favs = hoopChoices(machine, { hoop: 'h1', custom_hoop: null }, prefs, true);
    expect(favs.map((c) => c.hoop.id)).toEqual(['h1', 'user-m']);
    expect(hoopSettingsPatch(all[0])).toEqual({ hoop: 'h1' });
    expect(hoopSettingsPatch(all[1])).toEqual({ hoop: 'user-m', custom_hoop: mine });
  });
});

describe('user fabrics (EF-18)', () => {
  const towel = { id: 'towel', name: 'Towel / terry', spacing_factor: 1.1, pull_comp_add: 0.2, underlay: 'strong' as const, notes: 'Water-soluble topping is essential.' };

  it('makes, serializes and re-imports .kasfabric', () => {
    const f = makeUserFabric(towel, { name: 'My towel', spacing_factor: 1.2 });
    expect(f).toMatchObject({ name: 'My towel', spacing_factor: 1.2, pull_comp_add: 0.2, underlay: 'strong', basedOn: 'towel' });
    expect(f.id.startsWith('user-')).toBe(true);
    const back = parseKasfabric(serializeKasfabric(f));
    expect(back).toEqual(f);
    // a bare profile JSON is accepted too; its id moves into the user namespace
    const bare = parseKasfabric(new TextEncoder().encode(JSON.stringify({ ...towel, id: 'shop-towel' })));
    expect(bare.id).toBe('user-shop-towel');
    expect(() => parseKasfabric(new TextEncoder().encode('{"format":"kasnak-fabric","fabric":{}}'))).toThrow('myFabrics.errorFile');
    expect(() => parseKasfabric(new TextEncoder().encode('not json'))).toThrow('myFabrics.errorFile');
  });

  it('clamps hostile values', () => {
    expect(sanitizeFabric({ id: 'user-x', name: 'X', spacing_factor: 99, pull_comp_add: -3, underlay: 'mega', notes: 5 })).toEqual({
      id: 'user-x',
      name: 'X',
      spacing_factor: 1.6,
      pull_comp_add: 0,
      underlay: 'standard',
      notes: '',
    });
  });

  it('a user fabric is copied into the design; built-ins only by id', () => {
    const f = makeUserFabric(towel, { name: 'Mine' });
    const patch = fabricSettingsPatch(f, false);
    expect(patch.fabric).toBe(f.id);
    expect(patch.custom_fabric).toEqual({ id: f.id, name: 'Mine', spacing_factor: 1.1, pull_comp_add: 0.2, underlay: 'strong', notes: towel.notes });
    expect(fabricSettingsPatch(towel, true)).toEqual({ fabric: 'towel' });
  });
});

describe('stabiliser advice (EF-19)', () => {
  it('built-ins, based-on and notes', () => {
    expect(stabiliserAdvice({ id: 'towel', name: '', spacing_factor: 1, pull_comp_add: 0, underlay: 'strong', notes: '' })).toMatchObject({ topping: 'water_soluble', tip: 'knockdown' });
    expect(stabiliserAdvice({ id: 'user-1', basedOn: 'knit', name: '', spacing_factor: 1, pull_comp_add: 0, underlay: 'strong', notes: '' })).toMatchObject({ backing: 'cut_away' });
    expect(adviceFromNotes('Tear-away or cut-away stabiliser.')).toEqual({ backing: 'tear_or_cut', topping: 'none' });
    expect(adviceFromNotes('Kesilebilir tela; suda çözünen üst film.')).toEqual({ backing: 'cut_away', topping: 'water_soluble' });
    expect(adviceFromNotes('Sew slowly.')).toBeNull();
  });
});

describe('gradient density (FS-17)', () => {
  const p = { stops: [{ at: 0, factor: 1 }, { at: 1, factor: 3 }] };
  it('interpolates and holds outside the stops', () => {
    expect(factorAt(p, 0.5)).toBeCloseTo(2);
    expect(factorAt({ stops: [{ at: 0.2, factor: 2 }, { at: 0.8, factor: 1 }] }, 0)).toBe(2);
    expect(factorAt({ stops: [{ at: 0.2, factor: 2 }, { at: 0.8, factor: 1 }] }, 1)).toBe(1);
  });
  it('adds in the widest gap, removes down to two, normalizes', () => {
    const three = addStop(p);
    expect(three.stops).toHaveLength(3);
    expect(three.stops[1]).toEqual({ at: 0.5, factor: 2 });
    const four = addStop(three);
    expect(four.stops).toHaveLength(4);
    expect(addStop(four).stops).toHaveLength(4);
    expect(removeStop(removeStop(four, 1), 1).stops).toHaveLength(2);
    expect(removeStop(p, 0).stops).toHaveLength(2);
    expect(normalizeProfile({ stops: [{ at: 1.5, factor: 9 }, { at: -1, factor: 0.1 }] })).toEqual({ stops: [{ at: 0, factor: 0.5 }, { at: 1, factor: 4 }] });
  });
});

describe('user machines (OU-03)', () => {
  const base = {
    id: 'generic-pes',
    brand: 'Generic',
    model: 'PES',
    formats: ['pes', 'dst'],
    needles: 1,
    trimmer: false,
    color_change: 'stop' as const,
    trim_mode: { type: 'command' as const },
    max_stitch: 7,
    min_stitch: 0.3,
    max_jump: 12.1,
    trim_threshold: 2,
    hoops: [
      { id: 'h1', name: '100 × 100', width: 100, height: 100 },
      { id: 'h2', name: '130 × 180', width: 130, height: 180 },
    ],
    notes: '',
  };

  it('sanitizes to the engine ranges and refuses unusable machines', () => {
    const m = sanitizeMachine({ ...base, id: 'user-a', max_stitch: 99, min_stitch: 30, max_jump: -1, trim_threshold: 1e9, needles: 0, formats: ['PES', 'xyz', 'pes'], trim_mode: { type: 'jumps', count: 40 } });
    expect(m).toMatchObject({ max_stitch: 50, min_stitch: 12.5, max_jump: 1, trim_threshold: 1000, needles: 1, formats: ['pes'], trim_mode: { type: 'jumps', count: 9 } });
    expect(sanitizeMachine({ ...base, formats: ['xyz'] })).toBeNull();
    expect(sanitizeMachine({ ...base, hoops: [] })).toBeNull();
    expect(sanitizeMachine({ ...base, brand: '', model: ' ' })).toBeNull();
    expect(sanitizeMachines([{ ...base, id: 'user-a' }, { ...base, id: 'user-a' }, 'junk'])).toHaveLength(1);
    expect(machineInputErrors({ brand: '', model: '', formats: [], hoops: [] })).toEqual(['myMachines.errorName', 'myMachines.errorFormats', 'myMachines.errorHoops']);
  });

  it('round-trips .kasmachine and copies user machines into the design with a fitting hoop', () => {
    const m = makeUserMachine(base, { brand: 'Shop', model: 'Big', needles: 10, color_change: 'needle_change' })!;
    expect(m.id.startsWith('user-')).toBe(true);
    expect(parseKasmachine(serializeKasmachine(m))).toEqual(m);
    expect(parseKasmachine(new TextEncoder().encode(JSON.stringify({ ...base, id: 'their-id' }))).id).toBe('user-their-id');
    expect(() => parseKasmachine(new TextEncoder().encode('{}'))).toThrow('myMachines.errorFile');
    const patch = machineSettingsPatch(m, false, { width: 120, height: 150 });
    expect(patch).toMatchObject({ machine: m.id, hoop: 'h2' });
    expect(patch.custom_machine).toEqual(m);
    expect(machineSettingsPatch(base, true, null)).toEqual({ machine: 'generic-pes', hoop: 'h1' });
  });
});
