// GIF writer: read back with a reader of its own (LZW, colours, what stays from the picture before).

import { describe, expect, it } from 'vitest';
import { gifWriter } from './gif';

/** All pictures as shown (0xRRGGBB), with their time in hundredths of a second. */
function read(gif: Uint8Array): { width: number; pictures: { shown: Uint32Array; delay: number }[] } {
  const word = (i: number) => gif[i] | (gif[i + 1] << 8);
  const width = word(6);
  const canvas = new Uint32Array(width * word(8));
  const pictures: { shown: Uint32Array; delay: number }[] = [];
  let delay = 0;
  let at = 13;
  while (gif[at] !== 0x3b) {
    if (gif[at] === 0x21) {
      if (gif[at + 1] === 0xf9) delay = word(at + 4);
      for (at += 2; gif[at]; at += gif[at] + 1);
      at++;
      continue;
    }
    expect(gif[at]).toBe(0x2c);
    const [left, top, w, h] = [1, 3, 5, 7].map((k) => word(at + k));
    const colors = at + 10;
    at = colors + 768 + 1;
    const data: number[] = [];
    for (; gif[at]; at += gif[at] + 1) data.push(...gif.subarray(at + 1, at + 1 + gif[at]));
    at++;
    let table: number[][] = [];
    const clear = () => (table = Array.from({ length: 258 }, (_, i) => (i < 256 ? [i] : [])));
    clear();
    const pixels: number[] = [];
    let before: number[] | null = null;
    for (let bit = 0, size = 9; ; ) {
      let code = 0;
      for (let k = 0; k < size; k++, bit++) code |= ((data[bit >> 3] >> (bit & 7)) & 1) << k;
      if (code === 257) break;
      if (code === 256) {
        clear();
        size = 9;
        before = null;
        continue;
      }
      const now: number[] = table[code] ?? [...before!, before![0]];
      if (before && table.length < 4096) table.push([...before, now[0]]);
      if (table.length === 1 << size && size < 12) size++;
      for (const p of now) pixels.push(p);
      before = now;
    }
    expect(pixels.length).toBe(w * h);
    pixels.forEach((p, i) => {
      if (p) canvas[(top + Math.floor(i / w)) * width + left + (i % w)] = (gif[colors + 3 * p] << 16) | (gif[colors + 3 * p + 1] << 8) | gif[colors + 3 * p + 2];
    });
    pictures.push({ shown: canvas.slice(), delay });
  }
  return { width, pictures };
}
const rgba = (pixels: ArrayLike<number>) => Uint8ClampedArray.from(Array.from(pixels).flatMap((c) => [c >> 16, (c >> 8) & 255, c & 255, 255]));
/** The largest difference of a colour channel. */
const off = (a: ArrayLike<number>, b: ArrayLike<number>) => Math.max(...Array.from(a, (c, i) => Math.max(...[16, 8, 0].map((k) => Math.abs(((c >> k) & 255) - ((b[i] >> k) & 255))))));

describe('gifWriter', () => {
  it('keeps every picture, stores only what changed, and lets a picture that stays last longer', () => {
    const gif = gifWriter(40, 20, 10);
    const pictures = [0, 1, 2].map((n) => Uint32Array.from({ length: 800 }, (_, i) => (i < n * 41 ? 0xc8102e : 0xf0f0e6)));
    for (const p of [pictures[0], pictures[0], pictures[1], pictures[2], pictures[2]]) gif.add(rgba(p));
    const { width, pictures: shown } = read(gif.end());
    expect(width).toBe(40);
    expect(shown.map((p) => p.delay)).toEqual([20, 10, 20]);
    shown.forEach((p, i) => expect(Array.from(p.shown)).toEqual(Array.from(pictures[i])));
  });

  it('a picture with thousands of colours stays close, also when the code table is full', () => {
    const noise = Uint32Array.from({ length: 120 * 90 }, (_, i) => (((i % 120) * 2) << 16) | ((Math.floor(i / 120) * 2) << 8) | ((i * 7919) % 64));
    const gif = gifWriter(120, 90, 10);
    gif.add(rgba(noise));
    expect(off(read(gif.end()).pictures[0].shown, noise)).toBeLessThan(40);
  });
});
