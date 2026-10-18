// Tracing spline: frozen tangents (earlier segments never move), explicit handles, smoothness.

import { describe, expect, it } from 'vitest';
import type { PathNode, Point } from '@kasnak/engine-api';
import { movePoint, placePoint, removeLastPoint, setHandle, snapHandleAngle, tensionFor, traceNodes, type TracePoint } from './spline';
import { pointsToPath } from '../lib/pointPath';

const T = tensionFor(50);
const seg = (nodes: PathNode[], i: number) => JSON.stringify([nodes[i].p, nodes[i].h_out ?? null, nodes[i + 1].h_in ?? null, nodes[i + 1].p]);

describe('tracing spline', () => {
  it('smoothness 50 is the classic ⅓ tension and matches pointsToPath for a finished open shape', () => {
    expect(tensionFor(50)).toBeCloseTo(1 / 3);
    expect(tensionFor(0)).toBeLessThan(tensionFor(100));
    let pts: TracePoint[] = [];
    const raw = [
      { p: { x: 0, y: 0 }, curve: false },
      { p: { x: 10, y: 10 }, curve: true },
      { p: { x: 20, y: 0 }, curve: true },
      { p: { x: 30, y: 8 }, curve: false },
    ];
    for (const r of raw) pts = placePoint(pts, r);
    // With every tangent frozen from its neighbours, the result is the neighbour rule of pointsToPath.
    expect(traceNodes(pts, { closed: false, tension: T })).toEqual(pointsToPath(raw, false).subpaths[0].nodes);
  });

  it('adding points never moves earlier segments; only the segment into the last point is live', () => {
    // A wiggly trace with mixed corner / curve points.
    const raw: { p: Point; curve: boolean }[] = [];
    for (let i = 0; i < 14; i++) raw.push({ p: { x: i * 7, y: Math.sin(i * 1.3) * 9 + (i % 3) * 2 }, curve: i % 4 !== 1 });
    let pts: TracePoint[] = [];
    const frozenSegs: string[][] = [];
    for (let k = 0; k < raw.length; k++) {
      pts = placePoint(pts, raw[k]);
      // Several pointer positions after this click: none may change segments 0..n-3.
      for (const cursor of [{ x: 200, y: 50 }, { x: -40, y: 3 }, raw[k].p]) {
        const nodes = traceNodes(pts, { closed: false, tension: T, next: cursor });
        const segs: string[] = [];
        for (let i = 0; i + 2 < nodes.length; i++) segs.push(seg(nodes, i));
        frozenSegs.push(segs);
      }
    }
    // Every recorded segment list is a prefix-consistent extension of the earlier ones.
    for (let a = 0; a < frozenSegs.length; a++)
      for (let b = a + 1; b < frozenSegs.length; b++) frozenSegs[a].forEach((s, i) => expect(frozenSegs[b][i]).toBe(s));
  });

  it('the live last tangent follows the pending point, and is frozen exactly as shown on the click', () => {
    let pts: TracePoint[] = [];
    pts = placePoint(pts, { p: { x: 0, y: 0 }, curve: false });
    pts = placePoint(pts, { p: { x: 10, y: 0 }, curve: true });
    const a = traceNodes(pts, { closed: false, tension: T, next: { x: 20, y: 10 } });
    const b = traceNodes(pts, { closed: false, tension: T, next: { x: 20, y: -10 } });
    expect(a[1].h_in).not.toEqual(b[1].h_in); // live
    const rubber = traceNodes([...pts, { p: { x: 20, y: 10 }, curve: false }], { closed: false, tension: T });
    pts = placePoint(pts, { p: { x: 20, y: 10 }, curve: false });
    expect(traceNodes(pts, { closed: false, tension: T, next: { x: 20, y: 10 } })).toEqual(rubber);
    expect(traceNodes(pts, { closed: false, tension: T, next: { x: 99, y: -50 } }).slice(0, 2)).toEqual(rubber.slice(0, 2));
  });

  it('removing the last point makes the new last tangent live again; moving re-freezes neighbours', () => {
    let pts: TracePoint[] = [];
    for (const p of [
      { x: 0, y: 0 },
      { x: 10, y: 5 },
      { x: 20, y: 0 },
      { x: 30, y: 5 },
    ])
      pts = placePoint(pts, { p, curve: true });
    expect(pts[1].tangent && pts[2].tangent).toBeTruthy();
    expect(pts[3].tangent).toBeUndefined();
    const back = removeLastPoint(pts);
    expect(back[2].tangent).toBeUndefined();
    const moved = movePoint(pts, 2, { x: 20, y: 10 });
    expect(moved[1].tangent).not.toEqual(pts[1].tangent);
    expect(moved[0]).toEqual(pts[0]);
  });

  it('an explicit handle makes a symmetric node and overrides the tangent; Shift snaps its angle', () => {
    let pts: TracePoint[] = [];
    pts = placePoint(pts, { p: { x: 0, y: 0 }, curve: false });
    pts = placePoint(pts, { p: { x: 10, y: 0 }, curve: false });
    pts = setHandle(pts, 1, { x: 14, y: 3 });
    const n = traceNodes(pts, { closed: false, tension: T, next: { x: 20, y: 20 } })[1];
    expect(n).toEqual({ p: { x: 10, y: 0 }, kind: 'symmetric', h_in: { x: 6, y: -3 }, h_out: { x: 14, y: 3 } });
    const s = snapHandleAngle({ x: 0, y: 0 }, { x: 10, y: 1.2 });
    expect(s.y).toBeCloseTo(0);
    expect(s.x).toBeCloseTo(Math.hypot(10, 1.2));
    const s30 = snapHandleAngle({ x: 0, y: 0 }, { x: 10, y: 5.5 });
    expect((Math.atan2(s30.y, s30.x) * 180) / Math.PI).toBeCloseTo(30);
  });

  it('a closed shape settles its first point when closing', () => {
    let pts: TracePoint[] = [];
    for (const p of [
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 20, y: 20 },
      { x: 0, y: 20 },
    ])
      pts = placePoint(pts, { p, curve: true });
    const open = traceNodes(pts, { closed: false, tension: T });
    const closed = traceNodes(pts, { closed: true, tension: T });
    expect(open[0].h_in).toBeUndefined();
    expect(closed[0].h_in).toBeTruthy();
    // inner points are unchanged by closing
    expect(closed[1]).toEqual(open[1]);
    expect(closed[2]).toEqual(open[2]);
  });
});
