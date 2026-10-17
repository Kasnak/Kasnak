import { describe, expect, it } from 'vitest';
import { decodeStitchBuffer } from '../src/buffer';
import { buildSegments, INSTANCE_STRIDE, instanceCountAtProgress, packInstances } from '../src/segments';
import { C, type Cmd, E, J, P, S, T, enc, segs } from './helpers';

const build = (cmds: Cmd[]) => buildSegments(decodeStitchBuffer(enc(cmds)));

describe('buildSegments', () => {
  it('connects consecutive stitches; the first stitch only positions the needle', () => {
    const s = build([S(0, 0), S(1, 0), S(1, 2)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [1, 0, 1, 2],
    ]);
    expect(Array.from(s.stitches.cmd)).toEqual([1, 2]);
    expect(s.jumps.count).toBe(0);
    expect(s.commandCount).toBe(3);
  });

  it('draws jumps only in the jump layer, and stitches continue from the jump target', () => {
    const s = build([S(0, 0), S(1, 0), J(5, 0), J(9, 0), S(10, 0)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [9, 0, 10, 0],
    ]);
    expect(segs(s.jumps)).toEqual([
      [1, 0, 5, 0],
      [5, 0, 9, 0],
    ]);
    expect(Array.from(s.jumps.cmd)).toEqual([2, 3]);
  });

  it('a trim cuts the thread: the next needle move is travel, then stitching resumes', () => {
    // trim + jump to the start + stitch on the jump target (typical planner output)
    const a = build([S(0, 0), S(1, 0), T(), J(5, 5), S(5, 5), S(6, 5)]);
    expect(segs(a.stitches)).toEqual([
      [0, 0, 1, 0],
      [5, 5, 6, 5],
    ]);
    expect(segs(a.jumps)).toEqual([[1, 0, 5, 5]]);

    // trim followed directly by a stitch elsewhere: no thread between them
    const b = build([S(0, 0), S(1, 0), T(), S(5, 5), S(6, 5)]);
    expect(segs(b.stitches)).toEqual([
      [0, 0, 1, 0],
      [5, 5, 6, 5],
    ]);
    expect(segs(b.jumps)).toEqual([[1, 0, 5, 5]]);

    // trim + jump + stitch somewhere else than the jump target: still travel, not a stitch
    const c = build([S(0, 0), S(1, 0), T(), J(5, 5), S(6, 6)]);
    expect(segs(c.stitches)).toEqual([[0, 0, 1, 0]]);
    expect(segs(c.jumps)).toEqual([
      [1, 0, 5, 5],
      [5, 5, 6, 6],
    ]);
  });

  it('a trim does not move the needle (its coordinates are ignored)', () => {
    const s = build([S(0, 0), S(1, 0), { x: 99, y: 99, kind: 2 }, J(2, 0)]);
    expect(segs(s.jumps)).toEqual([[1, 0, 2, 0]]);
  });

  it('color changes switch blocks and never connect across them', () => {
    const s = build([S(0, 0, 0), S(1, 0, 0), C(0), J(4, 0, 1), S(4, 0, 1), S(5, 0, 1)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [4, 0, 5, 0],
    ]);
    expect(Array.from(s.stitches.block)).toEqual([0, 1]);
    expect(segs(s.jumps)).toEqual([[1, 0, 4, 0]]);
    expect(Array.from(s.jumps.block)).toEqual([1]);
  });

  it('a color change without a jump still breaks the thread', () => {
    const s = build([S(0, 0, 0), S(1, 0, 0), C(0), S(2, 0, 1), S(3, 0, 1)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [2, 0, 3, 0],
    ]);
    expect(segs(s.jumps)).toEqual([[1, 0, 2, 0]]);
  });

  it('a block change without a color change command also breaks the thread', () => {
    const s = build([S(0, 0, 0), S(1, 0, 0), S(2, 0, 1), S(2, 1, 1), J(3, 0, 2), S(4, 0, 2), S(5, 0, 2)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [2, 0, 2, 1],
      [4, 0, 5, 0],
    ]);
    expect(segs(s.jumps)).toEqual([
      [1, 0, 2, 0],
      [2, 1, 3, 0],
      [3, 0, 4, 0],
    ]);
  });

  it('a jump into another block disconnects even before the next stitch', () => {
    const s = build([S(0, 0, 0), J(2, 0, 1), S(3, 0, 1), S(4, 0, 1)]);
    expect(segs(s.stitches)).toEqual([[3, 0, 4, 0]]);
    expect(segs(s.jumps)).toEqual([
      [0, 0, 2, 0],
      [2, 0, 3, 0],
    ]);
  });

  it('a stop pauses without breaking the thread', () => {
    const s = build([S(0, 0), S(1, 0), P(), S(2, 0)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [1, 0, 2, 0],
    ]);
    expect(s.jumps.count).toBe(0);
  });

  it('end forgets the needle position', () => {
    const s = build([S(0, 0), S(1, 0), E(), S(5, 0), S(6, 0)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [5, 0, 6, 0],
    ]);
    expect(s.jumps.count).toBe(0);
  });

  it('drops zero-length segments', () => {
    const s = build([S(0, 0), S(0, 0), S(1, 0), S(1, 0), J(1, 0)]);
    expect(segs(s.stitches)).toEqual([[0, 0, 1, 0]]);
    expect(Array.from(s.stitches.cmd)).toEqual([2]);
    expect(s.jumps.count).toBe(0);
  });

  it('ignores unknown kinds and breaks at non-finite coordinates', () => {
    const s = build([S(0, 0), { x: 50, y: 50, kind: 9 }, S(1, 0), S(NaN, 0), S(2, 0), S(3, 0)]);
    expect(segs(s.stitches)).toEqual([
      [0, 0, 1, 0],
      [2, 0, 3, 0],
    ]);
    expect(s.jumps.count).toBe(0);
  });

  it('handles empty input', () => {
    const s = build([]);
    expect(s.stitches.count).toBe(0);
    expect(s.jumps.count).toBe(0);
    expect(s.commandCount).toBe(0);
  });

  it('segment command indices are strictly ascending', () => {
    const cmds: Cmd[] = [];
    for (let i = 0; i < 500; i++) {
      const b = Math.floor(i / 100);
      if (i % 100 === 0 && i > 0) cmds.push(C(b - 1));
      if (i % 37 === 0) cmds.push(T(b), J(i, i % 7, b));
      cmds.push(S(i * 0.5, (i % 2) * 3, b));
    }
    const s = build(cmds);
    for (const list of [s.stitches, s.jumps]) {
      for (let i = 1; i < list.count; i++) expect(list.cmd[i]).toBeGreaterThan(list.cmd[i - 1]);
    }
  });
});

describe('instanceCountAtProgress', () => {
  // stitches completed by commands 1, 2, 6, 7; the jump by command 4
  const s = build([S(0, 0), S(1, 0), S(2, 0), T(), J(5, 0), S(5, 0), S(6, 0), S(7, 0)]);
  const { cmd, count } = s.stitches;

  it('maps "first N commands" to an instance count', () => {
    expect(Array.from(cmd)).toEqual([1, 2, 6, 7]);
    const expected = [0, 0, 1, 2, 2, 2, 2, 3, 4, 4];
    expected.forEach((want, n) => expect(instanceCountAtProgress(cmd, count, n)).toBe(want));
  });

  it('treats undefined / NaN as all, clamps out-of-range values, floors fractions', () => {
    expect(instanceCountAtProgress(cmd, count, undefined)).toBe(4);
    expect(instanceCountAtProgress(cmd, count, NaN)).toBe(4);
    expect(instanceCountAtProgress(cmd, count, Infinity)).toBe(4);
    expect(instanceCountAtProgress(cmd, count, 1e12)).toBe(4);
    expect(instanceCountAtProgress(cmd, count, -1)).toBe(0);
    expect(instanceCountAtProgress(cmd, count, 2.99)).toBe(1);
    expect(instanceCountAtProgress(new Uint32Array(0), 0, 5)).toBe(0);
  });

  it('jump layer progress', () => {
    expect(Array.from(s.jumps.cmd)).toEqual([4]);
    expect(instanceCountAtProgress(s.jumps.cmd, s.jumps.count, 4)).toBe(0);
    expect(instanceCountAtProgress(s.jumps.cmd, s.jumps.count, 5)).toBe(1);
  });
});

describe('packInstances', () => {
  it('interleaves coordinates, RGBA colour bytes per block and the run number', () => {
    const s = build([S(0, 0, 0), S(1, 2, 0), C(0), S(3, 4, 1), S(5, 6, 1), C(1), S(7, 8, 2), S(9, 10, 2)]);
    const palette = new Uint8Array([10, 20, 30, 255, 40, 50, 60, 255]);
    const buf = packInstances(s.stitches, palette);
    expect(INSTANCE_STRIDE).toBe(24);
    expect(buf.byteLength).toBe(3 * INSTANCE_STRIDE);
    const f = new Float32Array(buf);
    const b = new Uint8Array(buf);
    expect(Array.from(f.subarray(0, 4))).toEqual([0, 0, 1, 2]);
    expect(Array.from(b.subarray(16, 20))).toEqual([10, 20, 30, 255]);
    expect(Array.from(f.subarray(6, 10))).toEqual([3, 4, 5, 6]);
    expect(Array.from(b.subarray(40, 44))).toEqual([40, 50, 60, 255]);
    // block 2 wraps around a 2-entry palette
    expect(Array.from(b.subarray(64, 68))).toEqual([10, 20, 30, 255]);
    // run numbers: one per uninterrupted run, increasing
    const runs = [f[5], f[11], f[17]];
    expect(runs).toEqual(Array.from(s.stitches.run));
    expect(runs[0]).toBeLessThan(runs[1]);
    expect(runs[1]).toBeLessThan(runs[2]);
  });
});

describe('runs', () => {
  it('stay constant while the thread is uninterrupted and grow at every interruption', () => {
    const s = build([S(0, 0), S(1, 0), P(), S(2, 0), J(5, 0), S(6, 0), T(), J(8, 0), S(8, 0), S(9, 0), E(), S(20, 0), S(21, 0)]);
    const r = Array.from(s.stitches.run);
    expect(segs(s.stitches).length).toBe(5);
    expect(r[0]).toBe(r[1]); // a stop does not interrupt the run
    expect(r[2]).toBeGreaterThan(r[1]); // jump
    expect(r[3]).toBeGreaterThan(r[2]); // trim + jump
    expect(r[4]).toBeGreaterThan(r[3]); // end
    expect(s.runCount).toBeGreaterThan(r[4]);
    for (let i = 1; i < s.jumps.count; i++) expect(s.jumps.run[i]).toBeGreaterThanOrEqual(s.jumps.run[i - 1]);
  });
});
