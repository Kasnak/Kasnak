// Right-click curves: true arcs through the clicks, also out of corners, and none of the blow-ups of a naive circle.

import { describe, expect, it } from 'vitest';
import type { PathNode, Point } from '@kasnak/engine-api';
import { cubicAt, segmentCubic } from '../lib/bezier';
import { curveNodes, roundNodes, sharpenNode, type RoundPoint } from './arcs';

type Click = [number, number, 'L' | 'R'];
const on = (deg: number, k: 'L' | 'R' = 'R', r = 20): Click => [r * Math.cos((deg * Math.PI) / 180), r * Math.sin((deg * Math.PI) / 180), k];
const round = (clicks: Click[], closed = false) => roundNodes(clicks.map(([x, y, k]): RoundPoint => ({ p: { x, y }, curve: k === 'R' })), { closed, roundness: 1 });
function sample(nodes: PathNode[], closed: boolean): Point[] {
  const out: Point[] = [];
  for (let i = 0; i < nodes.length - (closed ? 0 : 1); i++) for (let k = 0; k <= 40; k++) out.push(cubicAt(segmentCubic(nodes[i], nodes[(i + 1) % nodes.length]), k / 40));
  return out;
}
/** Farthest the line leaves the circle of radius 20 mm (mm). */
const offCircle = (nodes: PathNode[], closed: boolean) => Math.max(...sample(nodes, closed).map((p) => Math.abs(Math.hypot(p.x, p.y) - 20)));

describe('curve points make true arcs', () => {
  it('three right clicks are a circular arc, with corners at the ends too', () => {
    expect(offCircle(round([on(180), on(250), on(340)]), false)).toBeLessThan(0.05);
    expect(offCircle(round([on(180, 'L'), on(270), on(360, 'L')]), false)).toBeLessThan(0.05);
    expect(offCircle(round([on(0), on(135), on(270)]), false)).toBeLessThan(0.1);
  });

  it('a closed shape of 3, 4 or 5 uneven right clicks around a circle is that circle', () => {
    expect(offCircle(round([on(0), on(120), on(240)], true), true)).toBeLessThan(0.05);
    expect(offCircle(round([on(0), on(90), on(180), on(270)], true), true)).toBeLessThan(0.05);
    expect(offCircle(round([on(10), on(70), on(160), on(205), on(300)], true), true)).toBeLessThan(0.05);
  });

  it('corner to corner stays straight; points on a line stay on it', () => {
    const [a, b] = round([[0, 0, 'L'], [10, 0, 'L'], [15, 8, 'R'], [10, 16, 'L']]);
    expect([a.h_in, a.h_out, b.h_in]).toEqual([undefined, undefined, undefined]);
    expect(b.h_out).toBeTruthy(); // ... and the arc leaves the corner already turning
    for (const p of sample(round([[0, 0, 'L'], [10, 0, 'R'], [30, 0, 'L']]), false)) expect(Math.abs(p.y)).toBeLessThan(1e-9);
  });

  it('a narrow tip stays narrow and a long side does not swell beside a short one', () => {
    const wide = (clicks: Click[]) => Math.max(...sample(round(clicks), false).map((p) => Math.abs(p.y)));
    expect(wide([[-20, 2, 'L'], [20, 0, 'R'], [-20, -2, 'L']])).toBeLessThan(8); // the circle: 20
    expect(wide([[-22, 2, 'L'], [-20, 0, 'R'], [22, 0, 'L']])).toBeLessThan(2.5);
  });

  it('handles pulled by hand are kept, and the other side still rounds', () => {
    const nodes = roundNodes([{ p: { x: 0, y: 0 }, curve: false }, { p: { x: 10, y: 0 }, curve: false, h_in: { x: 6, y: -3 }, h_out: { x: 14, y: 3 } }, { p: { x: 20, y: 10 }, curve: true }, { p: { x: 10, y: 20 }, curve: false }], { closed: false, roundness: 1 });
    expect([nodes[1].h_in, nodes[1].h_out]).toEqual([{ x: 6, y: -3 }, { x: 14, y: 3 }]);
    expect(nodes[2].kind).toBe('smooth');
    expect(nodes[3].h_in).toBeTruthy();
  });

  it('survives points on top of each other and straight back', () => {
    for (const clicks of [[[0, 0, 'R'], [0, 0, 'R'], [0, 0, 'R']], [[0, 0, 'L'], [10, 0, 'R'], [0, 0, 'L']], [[0, 0, 'R']], []] as Click[][])
      for (const closed of [false, true]) for (const n of round(clicks, closed)) for (const h of [n.h_in, n.h_out]) if (h) expect(Number.isFinite(h.x + h.y)).toBe(true);
  });
});

describe('Reshape: corner ↔ curve', () => {
  const corners = (): PathNode[] => [on(180), on(270), on(0)].map(([x, y]) => ({ p: { x, y }, kind: 'corner' }));

  it('a corner made round is the same arc as a right click, and back to a corner is straight again', () => {
    const nodes = corners();
    curveNodes(nodes, [1], false, 1);
    expect(offCircle(nodes, false)).toBeLessThan(0.05);
    expect(nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner']);
    curveNodes(nodes, [1], false, 0.5); // the Smoothness slider: the corners' handles follow
    expect(offCircle(nodes, false)).toBeGreaterThan(1);
    sharpenNode(nodes, 1, false);
    expect(nodes).toEqual(corners());
  });

  it('keeps a handle that was pulled by hand at the next point', () => {
    const nodes = corners();
    nodes[2].h_in = { x: 5, y: 30 };
    curveNodes(nodes, [1], false, 1);
    expect(nodes[2].h_in).toEqual({ x: 5, y: 30 });
    sharpenNode(nodes, 1, false);
    expect(nodes[2].h_in).toEqual({ x: 5, y: 30 });
  });

  it('several points at once round together, as if they had been clicked', () => {
    const nodes: PathNode[] = [on(0), on(100), on(170), on(260)].map(([x, y]) => ({ p: { x, y }, kind: 'corner' }));
    curveNodes(nodes, [0, 1, 2, 3], true, 1);
    expect(offCircle(nodes, true)).toBeLessThan(0.05);
  });
});
