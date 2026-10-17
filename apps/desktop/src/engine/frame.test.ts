import { describe, expect, it } from 'vitest';
import {
  FRAME_MAGIC,
  baseName,
  decodeFrame,
  decodePattern,
  ensureExtension,
  framePayload,
  toArrayBuffer,
} from './frame';

/** Build a frame exactly like `framing::frame` in Rust. */
function makeFrame(header: unknown, payload: Uint8Array): ArrayBuffer {
  let json = new TextEncoder().encode(JSON.stringify(header));
  const padded = Math.ceil(json.length / 4) * 4;
  const headerBytes = new Uint8Array(padded).fill(0x20);
  headerBytes.set(json);
  json = headerBytes;
  const out = new Uint8Array(8 + json.length + payload.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, FRAME_MAGIC, true);
  view.setUint32(4, json.length, true);
  out.set(json, 8);
  out.set(payload, 8 + json.length);
  return out.buffer;
}

function records(points: [number, number, number][]): Uint8Array {
  const out = new Uint8Array(points.length * 12);
  const view = new DataView(out.buffer);
  points.forEach(([x, y, flags], i) => {
    view.setFloat32(i * 12, x, true);
    view.setFloat32(i * 12 + 4, y, true);
    view.setUint32(i * 12 + 8, flags, true);
  });
  return out;
}

describe('frame decoding', () => {
  it('magic spells KSF1', () => {
    expect(new TextDecoder().decode(new Uint8Array(makeFrame({}, new Uint8Array()), 0, 4))).toBe('KSF1');
  });

  it('decodes header and payload', () => {
    const buf = makeFrame({ revision: 3, name: 'çiçek' }, new Uint8Array([1, 2, 3]));
    const frame = decodeFrame<{ revision: number; name: string }>(buf);
    expect(frame.header).toEqual({ revision: 3, name: 'çiçek' });
    expect(frame.payloadOffset % 4).toBe(0);
    const payload = framePayload(buf, frame);
    expect(Array.from(payload)).toEqual([1, 2, 3]);
    expect(payload.buffer.byteLength).toBe(3);
  });

  it('rejects malformed frames', () => {
    expect(() => decodeFrame(new ArrayBuffer(4))).toThrow();
    expect(() => decodeFrame(new Uint8Array([0, 0, 0, 0, 0, 0, 0, 0]).buffer)).toThrow(/magic/);
    const bad = new Uint8Array(makeFrame({}, new Uint8Array()));
    new DataView(bad.buffer).setUint32(4, 1000, true);
    expect(() => decodeFrame(bad.buffer)).toThrow(/exceeds/);
  });
});

describe('pattern decoding', () => {
  it('returns an aligned standalone stitch buffer', () => {
    const threads = [{ color: '#ff0000', name: 'Red' }, { color: '#0000ff', name: 'Blue' }];
    const recs = records([
      [1.5, -2, 0],
      [1.5, -2, 3],
      [4, 5, 0 | (1 << 8)],
    ]);
    const data = decodePattern(makeFrame({ revision: 9, threads, commands: 3 }, recs));
    expect(data.revision).toBe(9);
    expect(data.threads).toEqual(threads);
    expect(data.buffer.byteLength).toBe(36);
    const f = new Float32Array(data.buffer);
    const u = new Uint32Array(data.buffer);
    expect(f[0]).toBe(1.5);
    expect(f[1]).toBe(-2);
    expect(u[5] & 0xff).toBe(3);
    expect(u[8] >>> 8).toBe(1);
  });

  it('handles an empty pattern', () => {
    const data = decodePattern(makeFrame({ revision: 1, threads: [], commands: 0 }, new Uint8Array()));
    expect(data.buffer.byteLength).toBe(0);
  });

  it('rejects truncated records and count mismatches', () => {
    expect(() => decodePattern(makeFrame({ revision: 1, threads: [] }, new Uint8Array(13)))).toThrow(/multiple of 12/);
    expect(() =>
      decodePattern(makeFrame({ revision: 1, threads: [], commands: 2 }, new Uint8Array(12))),
    ).toThrow(/expected 2/);
  });
});

describe('helpers', () => {
  it('normalises binary IPC results', () => {
    const ab = new Uint8Array([1, 2]).buffer;
    expect(toArrayBuffer(ab)).toBe(ab);
    expect(Array.from(new Uint8Array(toArrayBuffer(new Uint8Array([0, 9, 8]).subarray(1))))).toEqual([9, 8]);
    expect(Array.from(new Uint8Array(toArrayBuffer([5, 6])))).toEqual([5, 6]);
    expect(() => toArrayBuffer(null)).toThrow();
  });

  it('base names and extensions', () => {
    expect(baseName('C:\\Users\\me\\rose.kas')).toBe('rose.kas');
    expect(baseName('/home/me/rose.dst')).toBe('rose.dst');
    expect(ensureExtension('C:\\a\\rose', 'kas')).toBe('C:\\a\\rose.kas');
    expect(ensureExtension('C:\\a\\rose.vp3', 'kas')).toBe('C:\\a\\rose.vp3');
    expect(ensureExtension('C:\\a.b\\rose', 'pes')).toBe('C:\\a.b\\rose.pes');
    expect(ensureExtension('rose', undefined)).toBe('rose');
  });
});
