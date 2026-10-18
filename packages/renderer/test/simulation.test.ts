import { describe, expect, it } from 'vitest';
import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STOP, CMD_TRIM, decodeStitchBuffer } from '../src/buffer';
import {
  buildSegments,
  createLayerProgress,
  layerProgress,
  looseProgress,
  NEVER_CUT,
  type LooseThreadList,
} from '../src/segments';
import { blockRanges, buildSimulationIndex, eventsBetween, needleState } from '../src/simulation';
import { DEFAULT_OPTIONS, DEFAULT_RECENT_COLOR, MAX_RECENT, mergeOptions, resolveSimulation } from '../src/style';
import type { ExtendedRenderOptions } from '../src/types';
import { C, type Cmd, E, J, P, S, T, enc, segs } from './helpers';

const build = (cmds: Cmd[]) => buildSegments(decodeStitchBuffer(enc(cmds)));

describe('fractional progress', () => {
  // stitch segments completed by commands 1, 2, 3
  const cmds = [S(0, 0), S(1, 0), S(3, 0), S(3, 2)];
  const s = build(cmds);
  const total = cmds.length;
  const at = (p: number | undefined) => {
    const out = layerProgress(s.stitches.cmd, s.stitches.count, p, total, createLayerProgress());
    return [out.full, out.partial];
  };

  it('splits into full instances and one partial instance', () => {
    expect(at(undefined)).toEqual([3, false]);
    expect(at(0)).toEqual([0, false]);
    expect(at(0.5)).toEqual([0, false]); // command 0 only positions the needle
    expect(at(1.5)).toEqual([0, true]); // first stitch half sewn
    expect(at(2)).toEqual([1, false]);
    expect(at(2.25)).toEqual([1, true]);
    expect(at(3.999)).toEqual([2, true]);
    expect(at(4)).toEqual([3, false]);
    expect(at(99.5)).toEqual([3, false]);
    expect(at(-1)).toEqual([0, false]);
  });

  it('the partial segment runs from its start to the interpolated needle', () => {
    const p = 2.25; // command 2 (stitch to (3,0)) is 25 % done
    const prog = layerProgress(s.stitches.cmd, s.stitches.count, p, total, createLayerProgress());
    expect(prog.partial).toBe(true);
    const [x0, y0, x1, y1] = segs(s.stitches)[prog.full];
    expect([x0, y0, x1, y1]).toEqual([1, 0, 3, 0]);
    const needle = needleState(enc(cmds), p)!;
    expect(needle.x).toBeCloseTo(1.5, 6);
    expect(needle.y).toBeCloseTo(0, 6);
    expect(needle.t).toBeCloseTo(0.25, 6);
    // diagonal stitch, 40 %
    const n2 = needleState(enc(cmds), 3.4)!;
    expect(n2.x).toBeCloseTo(3, 6);
    expect(n2.y).toBeCloseTo(0.8, 6);
  });

  it('jump layer partial too', () => {
    const j = build([S(0, 0), S(1, 0), J(5, 0), S(5, 0)]);
    const out = layerProgress(j.jumps.cmd, j.jumps.count, 2.5, 4, createLayerProgress());
    expect([out.full, out.partial]).toEqual([0, true]);
  });
});

describe('loose (untrimmed) jump threads', () => {
  // 0 S, 1 S, 2 J, 3 J, 4 S, 5 S, 6 T, 7 J, 8 S, 9 S, 10 T, 11 E
  const cmds = [S(0, 0), S(1, 0), J(5, 0), J(9, 0), S(9, 0), S(10, 0), T(), J(20, 0), S(20, 0), S(21, 0), T(), E()];
  const s = build(cmds);
  const vis = (list: LooseThreadList, p: number | undefined) => {
    const out = looseProgress(list, p, cmds.length, createLayerProgress());
    return { from: out.first, to: out.full + (out.partial ? 1 : 0), partial: out.partial };
  };

  it('one loose thread per run of jumps made with the thread attached', () => {
    expect(s.loose.count).toBe(1); // the jump after the trim carries no thread
    expect(segs(s.loose)).toEqual([[1, 0, 9, 0]]);
    expect(Array.from(s.loose.start)).toEqual([2]);
    expect(Array.from(s.loose.cmd)).toEqual([3]);
    expect(Array.from(s.loose.cut)).toEqual([6]);
  });

  it('appears with the jump and disappears once the trim is done', () => {
    expect(vis(s.loose, 2)).toEqual({ from: 0, to: 0, partial: false }); // jump not started
    expect(vis(s.loose, 2.5)).toEqual({ from: 0, to: 1, partial: true }); // needle moving
    expect(vis(s.loose, 3.5)).toEqual({ from: 0, to: 1, partial: true });
    expect(vis(s.loose, 4)).toEqual({ from: 0, to: 1, partial: false });
    expect(vis(s.loose, 6)).toEqual({ from: 0, to: 1, partial: false }); // trim next
    expect(vis(s.loose, 6.5)).toEqual({ from: 0, to: 1, partial: false }); // trim in progress
    expect(vis(s.loose, 7)).toEqual({ from: 1, to: 1, partial: false }); // trimmed
    expect(vis(s.loose, undefined)).toEqual({ from: 1, to: 1, partial: false });
  });

  it('is cut by color change and stop, by a block change, and may never be cut', () => {
    const cc = build([S(0, 0), S(1, 0), J(4, 0), S(4, 0), C(), S(5, 0, 1)]);
    expect(Array.from(cc.loose.cut)).toEqual([4]);
    const stop = build([S(0, 0), S(1, 0), J(4, 0), S(4, 0), P(), S(5, 0)]);
    expect(Array.from(stop.loose.cut)).toEqual([4]);
    const block = build([S(0, 0), S(1, 0), J(4, 0), S(4, 0), S(5, 0, 1)]);
    expect(Array.from(block.loose.cut)).toEqual([3]);
    const never = build([S(0, 0), S(1, 0), J(4, 0), S(4, 0), S(5, 0)]);
    expect(Array.from(never.loose.cut)).toEqual([NEVER_CUT]);
    const out = looseProgress(never.loose, undefined, 5, createLayerProgress());
    expect(out.full - out.first).toBe(1); // still visible at the end
  });

  it('no thread before the first stitch, after end or after a color change', () => {
    expect(build([J(1, 1), J(2, 2), S(2, 2), S(3, 2)]).loose.count).toBe(0);
    expect(build([S(0, 0), S(1, 0), E(), J(5, 5), S(5, 5)]).loose.count).toBe(0);
    expect(build([S(0, 0), S(1, 0), C(), J(5, 5, 1), S(5, 5, 1)]).loose.count).toBe(0);
  });

  it('cut and cmd are non-decreasing, so visible threads form one contiguous range', () => {
    const cmds2: Cmd[] = [];
    let seed = 7;
    const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);
    let block = 0;
    for (let i = 0; i < 2000; i++) {
      const r = rnd();
      if (r < 0.6) cmds2.push(S(rnd() * 50, rnd() * 50, block));
      else if (r < 0.8) cmds2.push(J(rnd() * 50, rnd() * 50, block));
      else if (r < 0.88) cmds2.push(T(block));
      else if (r < 0.93) cmds2.push(P(block));
      else if (r < 0.97) cmds2.push(C(block++));
      else cmds2.push(S(rnd() * 50, rnd() * 50, ++block));
    }
    const l = build(cmds2).loose;
    expect(l.count).toBeGreaterThan(10);
    for (let i = 0; i < l.count; i++) {
      expect(l.start[i]).toBeLessThanOrEqual(l.cmd[i]);
      expect(l.cut[i]).toBeGreaterThanOrEqual(l.cmd[i]);
      if (i > 0) {
        expect(l.cmd[i]).toBeGreaterThan(l.cmd[i - 1]);
        expect(l.cut[i]).toBeGreaterThanOrEqual(l.cut[i - 1]);
      }
    }
    // brute force check of the visible range against the definition
    const mismatches: string[] = [];
    const out = createLayerProgress();
    for (let p = 0; p <= cmds2.length; p += 0.5) {
      looseProgress(l, p, cmds2.length, out);
      const whole = Math.floor(p);
      const frac = p - whole;
      for (let i = 0; i < l.count; i++) {
        const started = l.start[i] < whole || (l.start[i] === whole && frac > 0);
        const visible = started && whole <= l.cut[i];
        const drawn = i >= out.first && (i < out.full || (out.partial && i === out.full));
        if (drawn !== visible) mismatches.push(`p=${p} i=${i}`);
      }
    }
    expect(mismatches.slice(0, 5)).toEqual([]);
  });
});

describe('needleState', () => {
  // 0 S, 1 S, 2 T, 3 J, 4 S, 5 C, 6 S(b1), 7 E
  const buf = enc([S(2, 3), S(4, 3), T(), J(10, 0), S(10, 0), C(), S(11, 0, 1), E(1)]);

  it('rests on the first position before sewing starts', () => {
    expect(needleState(buf, 0)).toEqual({ x: 2, y: 3, commandIndex: -1, kind: -1, block: 0, stitchIndex: 0, t: 0 });
  });

  it('follows commands, interpolates moves and counts stitches', () => {
    expect(needleState(buf, 1)).toMatchObject({ x: 2, y: 3, commandIndex: 0, kind: 0, stitchIndex: 1 });
    expect(needleState(buf, 1.5)).toMatchObject({ x: 3, y: 3, commandIndex: 1, stitchIndex: 1, t: 0.5 });
    expect(needleState(buf, 3)).toMatchObject({ x: 4, y: 3, commandIndex: 2, kind: CMD_TRIM, stitchIndex: 2 });
    expect(needleState(buf, 3.5)).toMatchObject({ x: 7, y: 1.5, commandIndex: 3, kind: CMD_JUMP });
    expect(needleState(buf, 6)).toMatchObject({ x: 10, y: 0, commandIndex: 5, kind: CMD_COLOR_CHANGE, block: 0 });
    expect(needleState(buf, 6.5)).toMatchObject({ x: 10.5, commandIndex: 6, block: 1, stitchIndex: 3 });
    expect(needleState(buf)).toMatchObject({ x: 11, y: 0, commandIndex: 7, kind: CMD_END, block: 1, stitchIndex: 4 });
  });

  it('accepts decoded data or a prebuilt index, and handles empty input', () => {
    const d = decodeStitchBuffer(buf);
    expect(needleState(d, 1.5)).toEqual(needleState(buildSimulationIndex(d), 1.5));
    expect(needleState(new ArrayBuffer(0), 3)).toBeNull();
    expect(needleState(enc([T(), E()]))).toBeNull();
  });
});

describe('eventsBetween', () => {
  // 0 S, 1 S, 2 J, 3 J, 4 S, 5 S, 6 T, 7 J, 8 S, 9 STOP, 10 S, 11 C, 12 S(b1), 13 E
  const buf = enc([S(0, 0), S(1, 0), J(5, 0), J(9, 0), S(9, 0), S(10, 0), T(), J(20, 0), S(20, 0), P(), S(21, 0), C(), S(22, 0, 1), E(1)]);
  const kinds = (from: number | undefined, to: number | undefined) => eventsBetween(buf, from, to).map((e) => [e.index, e.kind]);

  it('lists trims, color changes, stops, end and the first jump of each jump run', () => {
    expect(kinds(0, undefined)).toEqual([
      [2, CMD_JUMP],
      [6, CMD_TRIM],
      [7, CMD_JUMP],
      [9, CMD_STOP],
      [11, CMD_COLOR_CHANGE],
      [13, CMD_END],
    ]);
  });

  it('uses [floor(from), floor(to)) and reports the needle position and block', () => {
    expect(kinds(2.5, 7)).toEqual([
      [2, CMD_JUMP],
      [6, CMD_TRIM],
    ]);
    expect(kinds(3, 6.9)).toEqual([]);
    expect(kinds(7, 6)).toEqual([]);
    const [trim] = eventsBetween(buf, 6, 7);
    expect(trim).toEqual({ index: 6, kind: CMD_TRIM, block: 0, x: 10, y: 0 });
    const [cc] = eventsBetween(buf, 11, 12);
    expect(cc).toMatchObject({ kind: CMD_COLOR_CHANGE, block: 0, x: 21 });
  });
});

describe('blockRanges', () => {
  it('returns contiguous command ranges per block with stitch counts', () => {
    const buf = enc([S(0, 0), S(1, 0), S(2, 0), C(0), J(5, 5, 1), S(5, 5, 1), S(6, 5, 1), C(1), S(7, 7, 2)]);
    expect(blockRanges(buf)).toEqual([
      { block: 0, start: 0, end: 4, stitches: 3 },
      { block: 1, start: 4, end: 8, stitches: 2 },
      { block: 2, start: 8, end: 9, stitches: 1 },
    ]);
    expect(blockRanges(new ArrayBuffer(0))).toEqual([]);
    // a block that comes back gets its own range
    expect(blockRanges(enc([S(0, 0, 0), S(0, 0, 1), S(0, 0, 0)])).map((r) => r.block)).toEqual([0, 1, 0]);
  });
});

describe('simulation options', () => {
  it('resolves defaults and clamps values', () => {
    expect(resolveSimulation({})).toEqual({ untrimmedJumps: true, needle: true, recent: 0, recentColor: DEFAULT_RECENT_COLOR });
    expect(resolveSimulation({ untrimmedJumps: false, needle: false, recent: 1e9, recentColor: 'nope' })).toEqual({
      untrimmedJumps: false,
      needle: false,
      recent: MAX_RECENT,
      recentColor: DEFAULT_RECENT_COLOR,
    });
    expect(resolveSimulation({ recent: -5.5, recentColor: '#00ff00' })).toMatchObject({ recent: 0, recentColor: '#00ff00' });
  });

  it('setOptions replaces the simulation object; null turns it off', () => {
    const o: ExtendedRenderOptions = { ...DEFAULT_OPTIONS };
    mergeOptions(o, { simulation: { recent: 20 } });
    expect(o.simulation).toMatchObject({ recent: 20, needle: true });
    mergeOptions(o, { progress: 3.5 });
    expect(o.simulation).toMatchObject({ recent: 20 });
    expect(o.progress).toBe(3.5);
    mergeOptions(o, { simulation: null });
    expect(o.simulation).toBeUndefined();
  });
});
