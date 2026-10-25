import { describe, expect, it } from 'vitest';
import type { Path, Point } from '@kasnak/engine-api';
import { FRAMES, distanceToPath, getFrame } from '../src/index';
import { flattenPath } from '../src/kit/path';

/** Even-odd point-in-path test on the flattened path. */
function inside(p: Point, path: Path): boolean {
  let c = false;
  for (const l of flattenPath(path, 24)) {
    const pts = l.points;
    for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
      const a = pts[i];
      const b = pts[j];
      if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) c = !c;
    }
  }
  return c;
}

const boxes = [
  { width: 40, height: 40 },
  { width: 70, height: 14 },
  { width: 18, height: 50 },
  { width: 5, height: 5 },
];

describe('frames fit their content (AR-17)', () => {
  for (const f of FRAMES) {
    it(`${f.id}: content inside, margin + border kept, width not scaled`, () => {
      for (const box of boxes) {
        for (const margin of [0, 3, 8]) {
          const centre = { x: 12, y: -7 };
          const built = f.build({ ...box, margin, centre, idPrefix: 'test' });
          const main = built.objects.find((o) => o.name === 'Frame')!;
          expect(main, f.id).toBeTruthy();
          expect(main.stitch.type).toBe('satin');
          if (main.stitch.type === 'satin') {
            expect(main.stitch.centre_line).toBe(true);
            expect(main.stitch.width).toBeCloseTo(f.border, 5);
          }
          const path = (main.shape as { path: Path }).path;
          const corners = [
            { x: centre.x - box.width / 2, y: centre.y - box.height / 2 },
            { x: centre.x + box.width / 2, y: centre.y - box.height / 2 },
            { x: centre.x + box.width / 2, y: centre.y + box.height / 2 },
            { x: centre.x - box.width / 2, y: centre.y + box.height / 2 },
          ];
          for (const c of corners) {
            expect(inside(c, path), `${f.id} ${JSON.stringify(box)} m=${margin}`).toBe(true);
            // the border's inner edge (centre line − width / 2) keeps the margin
            expect(distanceToPath(c, path) - f.border / 2, `${f.id} ${JSON.stringify(box)} m=${margin}`).toBeGreaterThanOrEqual(margin - 0.15);
          }
          // the bounds hold the content
          expect(built.bounds.min.x).toBeLessThan(corners[0].x);
          expect(built.bounds.max.y).toBeGreaterThan(corners[2].y);
          expect(built.threads).toHaveLength(1);
        }
      }
    });
  }

  it('round frames hug the content outline when points are given (tighter than the box corners)', () => {
    const circle = getFrame('circle')!;
    // a round logo of radius 15 in a 30 × 30 box
    const pts = Array.from({ length: 36 }, (_, k) => ({ x: 15 * Math.cos((k * Math.PI) / 18), y: 15 * Math.sin((k * Math.PI) / 18) }));
    const tight = circle.build({ width: 30, height: 30, margin: 3, points: pts });
    const loose = circle.build({ width: 30, height: 30, margin: 3 });
    const w = (b: typeof tight) => b.bounds.max.x - b.bounds.min.x;
    expect(w(tight)).toBeLessThan(w(loose) - 8);
    expect(w(tight)).toBeCloseTo(2 * (15 + 3 + 3), 0);
  });

  it('options: border width, triple / running stitch, thread, deterministic ids', () => {
    const f = getFrame('double-ring')!;
    const satin = f.build({ width: 30, height: 30, margin: 2, border: 5, idPrefix: 'a' });
    expect(satin.objects).toHaveLength(2);
    expect(satin.objects.map((o) => (o.stitch.type === 'satin' ? o.stitch.width : 0))).toEqual([1, 5]);
    const bean = f.build({ width: 30, height: 30, margin: 2, stitch: 'bean', thread: { color: '#ff0000', name: 'Red' } });
    expect(bean.objects.every((o) => o.stitch.type === 'run' && o.stitch.repeats === 3)).toBe(true);
    expect(bean.threads).toEqual([{ color: '#ff0000', name: 'Red' }]);
    const run = getFrame('shield')!.build({ width: 30, height: 30, margin: 2, stitch: 'run' });
    expect(run.objects[0].stitch.type === 'run' && run.objects[0].stitch.repeats).toBe(1);
    const again = f.build({ width: 30, height: 30, margin: 2, border: 5, idPrefix: 'a' });
    expect(again.objects.map((o) => o.id)).toEqual(satin.objects.map((o) => o.id));
    const random = f.build({ width: 30, height: 30, margin: 2 });
    expect(random.objects[0].id).not.toBe(satin.objects[0].id);
  });

  it('the corners frame adds a satin dot at each corner; the badge an inner line', () => {
    const c = getFrame('rectangle-corners')!.build({ width: 40, height: 20, margin: 3 });
    expect(c.objects.filter((o) => o.name === 'Frame corner')).toHaveLength(4);
    expect(c.objects.filter((o) => o.shape.type === 'column')).toHaveLength(4);
    const b = getFrame('rounded-badge')!.build({ width: 40, height: 20, margin: 3 });
    expect(b.objects.map((o) => o.name)).toEqual(['Frame inner line', 'Frame']);
  });

  it('the scalloped circle grows its number of scallops with its size', () => {
    const count = (w: number) => {
      const built = getFrame('scalloped-circle')!.build({ width: w, height: w, margin: 2 });
      return ((built.objects[0].shape as { path: Path }).path.subpaths[0].nodes.length) / 8;
    };
    expect(count(60)).toBeGreaterThan(count(20));
    expect(Number.isInteger(count(33))).toBe(true);
  });
});
