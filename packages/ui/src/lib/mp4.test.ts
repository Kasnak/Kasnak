// MP4 file: the boxes fit into each other, and the tables lead to the pictures.

import { describe, expect, it } from 'vitest';
import { mp4File } from './mp4';

const INSIDE = ['moov', 'trak', 'mdia', 'minf', 'dinf', 'stbl'];
/** Every box by its path, with what is in it. */
function boxes(file: Uint8Array, from = 0, to = file.length, path = '', found: Record<string, { at: number; data: Uint8Array }> = {}) {
  const view = new DataView(file.buffer, file.byteOffset);
  for (let at = from; at < to; ) {
    const size = view.getUint32(at);
    const type = String.fromCharCode(...file.subarray(at + 4, at + 8));
    expect(size).toBeGreaterThanOrEqual(8);
    expect(at + size).toBeLessThanOrEqual(to);
    found[path + type] = { at: at + 8, data: file.subarray(at + 8, at + size) };
    if (INSIDE.includes(type)) boxes(file, at + 8, at + size, `${path}${type}/`, found);
    at += size;
  }
  return found;
}

describe('mp4File', () => {
  it('finds every picture through its tables', () => {
    const samples = [5, 3, 4].map((length, i) => ({ data: new Uint8Array(length).fill(i + 1), key: i !== 1 }));
    const file = mp4File({ width: 1280, height: 720, fps: 30, avcC: new Uint8Array([1, 66, 224, 40]), color: { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: false }, samples });
    const all = boxes(file);
    expect(Object.keys(all).filter((k) => !k.includes('/'))).toEqual(['ftyp', 'moov', 'mdat']);
    const table = (name: string) => {
      const { data } = all[`moov/trak/mdia/minf/stbl/${name}`];
      return Array.from({ length: data.length / 4 }, (_, i) => new DataView(data.buffer, data.byteOffset).getUint32(4 * i));
    };
    expect(table('stsz')).toEqual([0, 0, 3, 5, 3, 4]);
    expect(table('stss')).toEqual([0, 2, 1, 3]);
    expect(table('stts')).toEqual([0, 1, 3, 1]);
    expect(table('stco')).toEqual([0, 1, all.mdat.at]);
    expect(Array.from(all.mdat.data)).toEqual([1, 1, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3]);
    expect(all['moov/trak/tkhd'].data.length).toBe(84);
    expect(all['moov/mvhd'].data.length).toBe(100);
  });
});
