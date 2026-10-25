import { describe, expect, it } from 'vitest';
import { decodeDensityFrame, decodePatternFrame, encodeDensityFrame, encodePatternFrame, PATTERN_HEADER_LEN } from './frame';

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

describe('density frame (D-46)', () => {
  it('round-trips header and binary layers', () => {
    const grid = { origin: { x: -1.5, y: 2 }, cell: 0.5, cols: 3, rows: 2, layers: new Uint8Array([0, 1, 2, 3, 4, 255]) };
    const d = decodeDensityFrame(encodeDensityFrame(grid));
    expect(d).toMatchObject({ origin: { x: -1.5, y: 2 }, cell: 0.5, cols: 3, rows: 2 });
    expect(Array.from(d.layers)).toEqual([0, 1, 2, 3, 4, 255]);
    // standalone buffer, so the worker can transfer it
    expect(d.layers.byteOffset).toBe(0);
    expect(d.layers.buffer.byteLength).toBe(6);
  });

  it('rejects malformed frames', () => {
    expect(() => decodeDensityFrame(new Uint8Array(2))).toThrow(/too short/);
    const ok = encodeDensityFrame({ origin: { x: 0, y: 0 }, cell: 1, cols: 2, rows: 2, layers: new Uint8Array(4) });
    expect(() => decodeDensityFrame(ok.subarray(0, ok.length - 1))).toThrow(/3 bytes for 2 × 2/);
    const bad = ok.slice();
    new DataView(bad.buffer).setUint32(0, 9999, true);
    expect(() => decodeDensityFrame(bad)).toThrow(/length/);
  });
});

describe('files and JSON frames (K4 / K5)', () => {
  it('round-trips file lists with standalone bytes', async () => {
    const { decodeFilesFrame, encodeFilesFrame, decodeJsonFrame } = await import('./frame');
    const frame = encodeFilesFrame([
      { name: 'Ali.dst', bytes: new Uint8Array([1, 2]) },
      { name: 'Ayşe.dst', bytes: new Uint8Array([3, 4, 5]) },
    ]);
    const files = decodeFilesFrame(frame);
    expect(files.map((f) => f.name)).toEqual(['Ali.dst', 'Ayşe.dst']);
    expect(Array.from(files[1].bytes)).toEqual([3, 4, 5]);
    expect(files[1].bytes.byteOffset).toBe(0);
    expect(files[1].bytes.buffer.byteLength).toBe(3);
    expect(decodeFilesFrame(encodeFilesFrame([]))).toEqual([]);
    expect(() => decodeFilesFrame(frame.subarray(0, frame.length - 1))).toThrow(/exceed/);
    expect(() => decodeJsonFrame(new Uint8Array(2))).toThrow(/too short/);
  });
});
