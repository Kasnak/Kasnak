import { describe, expect, it } from 'vitest';
import { decodePatternFrame, encodePatternFrame, PATTERN_HEADER_LEN } from './frame';

function stitchBuffer(cmds: [number, number, number, number][]): ArrayBuffer {
  const buf = new ArrayBuffer(cmds.length * 12);
  const v = new DataView(buf);
  cmds.forEach(([x, y, kind, block], i) => {
    v.setFloat32(i * 12, x, true);
    v.setFloat32(i * 12 + 4, y, true);
    v.setUint32(i * 12 + 8, kind | (block << 8), true);
  });
  return buf;
}

describe('pattern frame', () => {
  it('round-trips revision, stitch buffer and threads', () => {
    const buffer = stitchBuffer([
      [1, 2, 0, 0],
      [3, 4, 3, 0],
      [5, 6, 0, 1],
    ]);
    const threads = [
      { color: '#ff0000', name: 'Red' },
      { color: '#0000ff', name: 'Blue', brand: 'X', code: '7' },
    ];
    const revision = 2 ** 33 + 5;
    const frame = encodePatternFrame({ revision, buffer, threads });
    expect(frame.byteLength).toBe(PATTERN_HEADER_LEN + 36 + new TextEncoder().encode(JSON.stringify(threads)).length);
    const d = decodePatternFrame(frame);
    expect(d.revision).toBe(revision);
    expect(d.threads).toEqual(threads);
    expect(new Uint8Array(d.buffer)).toEqual(new Uint8Array(buffer));
    expect(new Uint32Array(d.buffer)[8]).toBe(1 << 8);
  });

  it('decodes a frame that is a view into a larger buffer', () => {
    const frame = encodePatternFrame({ revision: 7, buffer: stitchBuffer([[0, 0, 5, 0]]), threads: [] });
    const big = new Uint8Array(frame.byteLength + 16);
    big.set(frame, 8);
    const d = decodePatternFrame(big.subarray(8, 8 + frame.byteLength));
    expect(d.revision).toBe(7);
    expect(d.buffer.byteLength).toBe(12);
    expect(d.threads).toEqual([]);
  });

  it('rejects corrupted frames', () => {
    const frame = encodePatternFrame({ revision: 1, buffer: stitchBuffer([[0, 0, 0, 0]]), threads: [] });
    expect(() => decodePatternFrame(frame.subarray(0, 10))).toThrow(/too short/);
    expect(() => decodePatternFrame(frame.subarray(0, frame.byteLength - 1))).toThrow(/length/);
    const bad = frame.slice();
    bad[0] = 0;
    expect(() => decodePatternFrame(bad)).toThrow(/magic/);
    const v2 = frame.slice();
    v2[4] = 2;
    expect(() => decodePatternFrame(v2)).toThrow(/version/);
  });
});
