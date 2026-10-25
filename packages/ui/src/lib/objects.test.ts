import { describe, expect, it } from 'vitest';
import { defaultFill, defaultSatin, defaultTextSpec, newObject, type Design } from '@kasnak/engine-api';
import {
  angleKind,
  availableStitchKinds,
  normalizeStitchAngle,
  objectAngle,
  withAngle,
  borderThread,
  cloneObjects,
  isCentreLine,
  colorBlocks,
  makePathObject,
  nextName,
  removeThreadPlan,
  reorderIds,
  switchStitch,
  withWorldTransform,
} from './objects';
import { polylinePath } from './bezier';
import { translation } from './geometry';
import { rectanglePath } from './shapes';
import { planAlign, planDistribute } from '../app/arrange';
import { eventCombo, formatCombo } from '../app/actions';

const rect = () => makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }), 0, 'R');
const line = () =>
  makePathObject(
    polylinePath(
      [
        { x: 0, y: 0 },
        { x: 5, y: 5 },
      ],
      false,
    ),
    1,
    'L',
  );

function design(objects = [rect(), line()]): Design {
  return {
    meta: { name: '', author: '', notes: '', created: null, modified: null },
    settings: { machine: 'm', hoop: null, fabric: 'f', travel_threshold: 2, trim_threshold: null, thread_chart: null, defaults_version: 1 },
    palette: [
      { color: '#000000', name: 'A' },
      { color: '#ff0000', name: 'B' },
      { color: '#00ff00', name: 'C' },
    ],
    objects,
  };
}

describe('objects', () => {
  it('chooses default stitch types: closed → fill, open → run', () => {
    expect(rect().stitch.type).toBe('fill');
    expect(line().stitch.type).toBe('run');
  });

  it('applies world transforms after the object transform', () => {
    const o = withWorldTransform(rect(), translation(5, 0));
    expect(o.transform).toEqual([1, 0, 0, 1, 5, 0]);
    const back = withWorldTransform(o, translation(-5, 0));
    expect(back.transform).toBeUndefined();
    const pinned = withWorldTransform({ ...rect(), entry: { x: 1, y: 1 } }, translation(1, 2));
    expect(pinned.entry).toEqual({ x: 2, y: 3 });
  });

  it('lists available stitch kinds per edition', () => {
    expect(availableStitchKinds(rect(), false)).toEqual(['fill', 'satin', 'run']);
    expect(availableStitchKinds(rect(), true)).toContain('contour');
    // ui-decor (K5): + motif run on lines (OS-09)
    expect(availableStitchKinds(line(), true)).toEqual(['run', 'satin', 'motif_run']);
    expect(availableStitchKinds(line(), false)).toEqual(['run', 'satin']);
    const text = newObject(
      {
        type: 'text',
        text: 'a',
        font: { source: 'builtin', name: 'x' },
        height_mm: 10,
        letter_spacing: 0,
        line_spacing: 1,
        baseline: { type: 'straight' },
        align: 'center',
        glyph_stitch: 'auto',
        weight: 1,
        angle_deg: null,
      },
      { type: 'fill', ...defaultFill() },
      0,
    );
    expect(availableStitchKinds(text, true)).toEqual([]);
  });

  it('picks a border thread that stands out from the shape and the fabric', () => {
    const pal = [{ color: '#1b1b1b' }, { color: '#f5f5f0' }, { color: '#c8102e' }];
    expect(borderThread(pal, 0, '#f4f1ea')).toBe(2);
    expect(borderThread(pal, 0, '#26282c')).toBe(1);
    expect(borderThread([{ color: '#000000' }], 0, '#ffffff')).toBe(0);
  });

  it('reads and writes the stitch angle of fill, satin and text', () => {
    const fill = rect();
    const satin = switchStitch(rect(), 'satin');
    const run = line();
    const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'A' }, { ...defaultSatin(), type: 'satin' }, 0);
    expect([fill, satin, run, text].map(angleKind)).toEqual(['fill', 'satin', null, 'text']);
    expect(objectAngle(fill)).toBe(45);
    expect(objectAngle(satin)).toBeNull(); // automatic by default
    expect(objectAngle(text)).toBeNull();
    expect(objectAngle(run)).toBeUndefined();
    expect(objectAngle(withAngle(satin, 200))).toBe(20);
    expect(objectAngle(withAngle(text, 90))).toBe(90);
    expect(withAngle(text, 90).stitch).toEqual(text.stitch); // text angle lives in the TextSpec
    expect(objectAngle(withAngle(withAngle(satin, 30), null))).toBeNull();
    expect(withAngle(fill, null)).toBe(fill); // fills have no automatic mode
    expect(withAngle(run, 10)).toBe(run);
    expect(normalizeStitchAngle(-30)).toBe(150);
  });

  it('knows when a path is sewn along its centre line', () => {
    expect(isCentreLine(line())).toBe(true);
    const r = switchStitch(rect(), 'satin');
    expect(isCentreLine(r)).toBe(false); // closed satin fills the shape by default
    expect(isCentreLine({ ...r, stitch: { ...defaultSatin(), type: 'satin', centre_line: true } })).toBe(true);
    expect(isCentreLine(rect())).toBe(false);
  });

  it('switches stitch types with default parameters', () => {
    const r = rect();
    expect(switchStitch(r, 'fill')).toBe(r);
    expect(switchStitch(r, 'satin').stitch).toMatchObject({ type: 'satin', spacing: 0.4 });
  });

  it('clones with fresh ids', () => {
    const r = rect();
    const [c] = cloneObjects([r], 2, 2);
    expect(c.id).not.toBe(r.id);
    expect(c.transform).toEqual([1, 0, 0, 1, 2, 2]);
  });

  it('groups consecutive color blocks', () => {
    const blocks = colorBlocks([rect(), rect(), line(), { ...rect(), thread: 1 }]);
    expect(blocks.map((x) => [x.thread, x.objects.length, x.start])).toEqual([
      [0, 2, 0],
      [1, 2, 2],
    ]);
  });

  it('reorders ids', () => {
    expect(reorderIds(['a', 'b', 'c', 'd'], ['a'], 3)).toEqual(['b', 'c', 'a', 'd']);
    expect(reorderIds(['a', 'b', 'c', 'd'], ['c', 'd'], 0)).toEqual(['c', 'd', 'a', 'b']);
    expect(reorderIds(['a', 'b', 'c'], ['b'], 3)).toEqual(['a', 'c', 'b']);
  });

  it('plans palette entry removal keeping indices valid', () => {
    const d = design([rect(), line(), { ...rect(), thread: 2 }]);
    const plan = removeThreadPlan(d, 0, 1);
    expect(plan.palette.map((p) => p.name)).toEqual(['B', 'C']);
    // thread 0 → replacement 1 → shifted to 0 (same number: no update); thread 1 → 0; thread 2 → 1
    expect(plan.updates.map((o) => o.thread)).toEqual([0, 1]);
  });

  it('numbers new names', () => {
    const d = design([{ ...rect(), name: 'Rectangle 1' }]);
    expect(nextName(d, 'Rectangle')).toBe('Rectangle 2');
  });
});

describe('arrange', () => {
  const rects = {
    a: { min: { x: 0, y: 0 }, max: { x: 10, y: 10 } },
    b: { min: { x: 20, y: 5 }, max: { x: 24, y: 9 } },
    c: { min: { x: 50, y: 0 }, max: { x: 60, y: 2 } },
  };
  it('aligns to a target box', () => {
    const target = { min: { x: 0, y: 0 }, max: { x: 60, y: 10 } };
    expect(planAlign(rects, target, 'left')).toEqual({ a: [0, 0], b: [-20, 0], c: [-50, 0] });
    expect(planAlign(rects, target, 'bottom').c).toEqual([0, 8]);
    expect(planAlign(rects, target, 'hcenter').b).toEqual([8, 0]);
  });
  it('distributes centres evenly', () => {
    const d = planDistribute(rects, 'x');
    // centres 5, 22, 55 → 5, 30, 55
    expect(d.b).toEqual([8, 0]);
    expect(d.a).toEqual([0, 0]);
    expect(planDistribute({ a: rects.a, b: rects.b }, 'x')).toEqual({});
  });
});

describe('shortcuts', () => {
  const ev = (key: string, mods: Partial<KeyboardEvent> = {}) =>
    ({ key, code: '', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods }) as KeyboardEvent;
  it('normalises key events', () => {
    expect(eventCombo(ev('z', { ctrlKey: true }))).toBe('mod+z');
    expect(eventCombo(ev('Z', { ctrlKey: true, shiftKey: true }))).toBe('mod+shift+z');
    expect(eventCombo(ev('+', { shiftKey: true }))).toBe('+');
    expect(eventCombo(ev('Delete'))).toBe('delete');
    expect(eventCombo(ev('v'))).toBe('v');
  });
  it('formats combos for display', () => {
    expect(formatCombo('mod+shift+s')).toMatch(/S$/);
    expect(formatCombo('+')).toBe('+');
  });
});
