import { describe, expect, it } from 'vitest';
import {
  clampProgress,
  commandCountOf,
  countCommands,
  countStitches,
  decodeStitchBuffer,
  decodeWithDataView,
  needlePosition,
  patternBounds,
} from '../src/buffer';
import { C, E, J, P, S, T, enc } from './helpers';

describe('decodeStitchBuffer', () => {
  it('decodes x, y, kind and block from the 12-byte layout', () => {
    const buf = new ArrayBuffer(24);
    const dv = new DataView(buf);
    dv.setFloat32(0, 1.5, true);
    dv.setFloat32(4, -2.25, true);
    dv.setUint32(8, 0 | (0 << 8), true);
    dv.setFloat32(12, 10, true);
    dv.setFloat32(16, 20, true);
    dv.setUint32(20, 3 | (7 << 8), true);
    const d = decodeStitchBuffer(buf);
    expect(Array.from(d.x)).toEqual([1.5, 10]);
    expect(Array.from(d.y)).toEqual([-2.25, 20]);
    expect(Array.from(d.kind)).toEqual([0, 3]);
    expect(Array.from(d.block)).toEqual([0, 7]);
  });

  it('supports 24-bit block indices', () => {
    const d = decodeStitchBuffer(enc([S(0, 0, 0xabcdef)]));
    expect(d.block[0]).toBe(0xabcdef);
  });

  it('ignores trailing partial commands and handles empty buffers', () => {
    const buf = enc([S(1, 2), S(3, 4)]);
    const longer = new Uint8Array(buf.byteLength + 7);
    longer.set(new Uint8Array(buf));
    const d = decodeStitchBuffer(longer.buffer);
    expect(d.kind.length).toBe(2);
    expect(commandCountOf(longer.buffer)).toBe(2);
    expect(decodeStitchBuffer(new ArrayBuffer(0)).kind.length).toBe(0);
    expect(decodeStitchBuffer(new ArrayBuffer(11)).kind.length).toBe(0);
  });

  it('accepts aligned and unaligned views', () => {
    const buf = enc([S(1, 2), J(3, 4, 2)]);
    for (const pad of [4, 3]) {
      const big = new Uint8Array(buf.byteLength + pad);
      big.set(new Uint8Array(buf), pad);
      const d = decodeStitchBuffer(new Uint8Array(big.buffer, pad, buf.byteLength));
      expect(Array.from(d.x)).toEqual([1, 3]);
      expect(Array.from(d.kind)).toEqual([0, 1]);
      expect(Array.from(d.block)).toEqual([0, 2]);
    }
  });

  it('DataView path matches the fast path', () => {
    const buf = enc([S(1.25, 2), J(-3, 4, 1), T(1), C(1), S(5, 6, 2), E(2)]);
    const a = decodeStitchBuffer(buf);
    const b = decodeWithDataView(buf, 0, 6);
    expect(b).toEqual(a);
  });
});

describe('counts', () => {
  it('counts each command kind and color blocks', () => {
    const buf = enc([S(0, 0), S(1, 0), T(), J(5, 5), S(5, 5), C(), S(6, 6, 1), P(1), S(7, 7, 1), E(1)]);
    expect(countCommands(buf)).toEqual({
      commands: 10,
      stitches: 5,
      jumps: 1,
      trims: 1,
      colorChanges: 1,
      stops: 1,
      ends: 1,
      colorBlocks: 2,
    });
    expect(countStitches(buf)).toBe(5);
    expect(countStitches(decodeStitchBuffer(buf))).toBe(5);
    expect(countCommands(new ArrayBuffer(0)).colorBlocks).toBe(0);
  });
});

describe('patternBounds', () => {
  const buf = enc([J(-100, -100), S(0, 0), S(10, 5), J(50, 50), S(20, -5), T(), E()]);

  it('covers stitch positions only by default', () => {
    expect(patternBounds(buf)).toEqual({ minX: 0, minY: -5, maxX: 20, maxY: 5 });
  });

  it('can include jumps', () => {
    expect(patternBounds(buf, { includeJumps: true })).toEqual({ minX: -100, minY: -100, maxX: 50, maxY: 50 });
  });

  it('respects progress', () => {
    expect(patternBounds(buf, { progress: 3 })).toEqual({ minX: 0, minY: 0, maxX: 10, maxY: 5 });
  });

  it('returns null without stitches and skips non-finite values', () => {
    expect(patternBounds(enc([J(1, 1), T(), E()]))).toBeNull();
    expect(patternBounds(new ArrayBuffer(0))).toBeNull();
    expect(patternBounds(enc([S(NaN, 0), S(1, Infinity), S(2, 3)]))).toEqual({ minX: 2, minY: 3, maxX: 2, maxY: 3 });
  });
});

describe('needlePosition', () => {
  const buf = enc([S(0, 0), S(1, 0), T(), J(5, 5), S(6, 6), E()]);

  it('returns the last stitch/jump before progress', () => {
    expect(needlePosition(buf)).toMatchObject({ x: 6, y: 6, commandIndex: 4, kind: 0 });
    expect(needlePosition(buf, 3)).toMatchObject({ x: 1, y: 0, commandIndex: 1 });
    expect(needlePosition(buf, 4)).toMatchObject({ x: 5, y: 5, commandIndex: 3, kind: 1 });
    expect(needlePosition(buf, 0)).toBeNull();
  });
});

describe('clampProgress', () => {
  it('normalises progress values', () => {
    expect(clampProgress(undefined, 10)).toBe(10);
    expect(clampProgress(NaN, 10)).toBe(10);
    expect(clampProgress(Infinity, 10)).toBe(10);
    expect(clampProgress(-3, 10)).toBe(0);
    expect(clampProgress(4.9, 10)).toBe(4);
    expect(clampProgress(25, 10)).toBe(10);
  });
});
