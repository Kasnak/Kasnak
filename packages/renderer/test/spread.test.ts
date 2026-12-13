// Spread of the final-product drawing (D-96): rows of fills and satins close up, running
// stitches and open stitching do not.

import { describe, expect, it } from 'vitest';
import { decodeStitchBuffer } from '../src/buffer';
import { buildSegments, INSTANCE_STRIDE, packInstances } from '../src/segments';
import { bandWidth, coreWidth, CORE_FACTOR, SPREAD_FACTOR, SPREAD_OPEN_MM, spreadOf, writeSpread } from '../src/spread';
import { J, S, enc, type Cmd } from './helpers';

const spread = (cmds: Cmd[]) => {
  const segs = buildSegments(decodeStitchBuffer(enc(cmds))).stitches;
  return { segs, spacing: spreadOf(segs) };
};
const none = (a: Float32Array) => Array.from(a).every((v) => v === 0);

/** Tatami: `rows` rows `gap` mm apart, each `per` stitches of 2 mm, boustrophedon with a turn. */
function tatami(rows: number, gap: number, per = 3, x0 = 0): Cmd[] {
  const out: Cmd[] = [];
  for (let r = 0; r < rows; r++) {
    const y = r * gap;
    const xs = Array.from({ length: per + 1 }, (_, k) => x0 + k * 2);
    if (r % 2) xs.reverse();
    for (const x of xs) out.push(S(x, y));
  }
  return out;
}

/** Satin: `n` stitches across a 3 mm column, `step` mm along the rails per stitch. */
function satin(n: number, step: number): Cmd[] {
  return Array.from({ length: n + 1 }, (_, k) => S(k * step, k % 2 ? 3 : 0));
}

describe('spreadOf', () => {
  it('a fill: its row spacing; the thread never thinner, a little wider than open rows; the band two rows wide', () => {
    const { segs, spacing } = spread(tatami(8, 0.4));
    // rows of 3 stitches + 1 turn between rows: segment 4·r + k
    for (let k = 0; k < 3; k++) expect(spacing[4 * 3 + k]).toBeCloseTo(0.4, 4);
    expect(coreWidth(0.4, 0.4)).toBeCloseTo(CORE_FACTOR * 0.4, 6);
    expect(bandWidth(0.4)).toBeCloseTo(SPREAD_FACTOR * 0.8, 6);
    expect(coreWidth(0.2, 0.4)).toBe(0.4); // packed rows keep the thread width
    expect(coreWidth(0.5, 0.4)).toBeCloseTo(CORE_FACTOR * 0.5, 6); // open rows close up
    // the turns along the edge and the outer rows (neighbours on one side only) get none
    expect(spacing[3]).toBe(0);
    expect(spacing[0]).toBe(0);
    expect(spacing[segs.count - 1]).toBe(0);
  });

  it('uneven rows: the nearer neighbour sets the thread, the band closes the wider gap', () => {
    const rows = [0, 0.2, 0.4, 0.8, 1.0, 1.2].map((y, r) => (r % 2 ? [S(4, y), S(0, y)] : [S(0, y), S(4, y)])).flat();
    const { spacing } = spread(rows);
    // segment 2·r = row r (odd segments are the turns); row 2 has 0.2 on one side, 0.4 on the other
    expect(spacing[4]).toBeCloseTo(0.2, 4);
    expect(bandWidth(spacing[4]) / 2 + bandWidth(spacing[6]) / 2).toBeGreaterThan(0.4);
  });

  it('a satin: half the distance to the next stitch in the same direction; its band spans both, closing the column edges', () => {
    const { spacing } = spread(satin(20, 0.4));
    const across = (0.8 * 3) / Math.hypot(3, 0.4); // the stitches slant: spacing measured across them
    for (let i = 3; i < 17; i++) expect(spacing[i]).toBeCloseTo(across / 2, 4);
    expect(bandWidth(spacing[8])).toBeCloseTo(SPREAD_FACTOR * across, 4);
    expect(spacing[0]).toBe(0);
  });

  it('running stitches, bean stitches, parallel running lines and open stitching stay as they are', () => {
    const run = Array.from({ length: 12 }, (_, k) => S(k * 2, 0));
    expect(none(spread(run).spacing)).toBe(true);
    // a bean stitch: forward, back, forward over the same holes
    const bean = Array.from({ length: 6 }, (_, k) => [S(k * 2, 0), S(k * 2 + 2, 0), S(k * 2, 0), S(k * 2 + 2, 0)]).flat();
    expect(none(spread(bean).spacing)).toBe(true);
    // two outlines 0.5 mm apart, joined by a stitch or a jump
    const back = Array.from({ length: 12 }, (_, k) => S(22 - k * 2, 0.5));
    expect(none(spread([...run, ...back]).spacing)).toBe(true);
    expect(none(spread([...run, J(22, 0.5), ...back]).spacing)).toBe(true);
    // a light fill, rows 1 mm apart; a satin opened up to 1.5 mm per stitch
    expect(none(spread(tatami(8, 1)).spacing)).toBe(true);
    expect(none(spread(satin(20, 1.5)).spacing)).toBe(true);
  });

  it('only the same run counts: a fill next to another fill keeps its own spacing', () => {
    const a = tatami(6, 0.4);
    const b = tatami(6, 0.4).map((c) => ({ ...c, y: c.y + 0.2 })); // interleaved rows of another run
    const { spacing } = spread([...a, J(0, 0.2), ...b]);
    expect(spacing[4 * 2 + 1]).toBeCloseTo(0.4, 4);
  });

  it('stores the spacing in the alpha byte of the packed instances', () => {
    const segs = buildSegments(decodeStitchBuffer(enc(tatami(3, 0.4)))).stitches;
    const inst = packInstances(segs, new Uint8Array([10, 20, 30, 255]));
    const s = new Float32Array(segs.count);
    s[1] = 0.3; // 0.3 / 0.65 × 255 = 117.7
    s[2] = SPREAD_OPEN_MM;
    writeSpread(inst, s);
    const bytes = new Uint8Array(inst);
    expect([bytes[19], bytes[INSTANCE_STRIDE + 19], bytes[2 * INSTANCE_STRIDE + 19]]).toEqual([0, 118, 255]);
    expect(bytes[INSTANCE_STRIDE + 16]).toBe(10); // colour untouched
  });

  it('is quick on a 30,000-stitch design', () => {
    const big: Cmd[] = [];
    for (let k = 0; k < 10; k++) big.push(...(k ? [J(k * 60, 0)] : []), ...tatami(750, 0.4, 3, k * 60));
    const segs = buildSegments(decodeStitchBuffer(enc(big))).stitches;
    expect(segs.count).toBeGreaterThan(29_000);
    const t0 = performance.now();
    const s = spreadOf(segs);
    const ms = performance.now() - t0;
    console.log(`spreadOf: ${segs.count} segments in ${ms.toFixed(1)} ms`);
    expect(Array.from(s).filter((v) => v > 0).length).toBeGreaterThan(segs.count * 0.6);
    expect(ms).toBeLessThan(2000);
  });
});
