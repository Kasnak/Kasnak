import { describe, expect, it } from 'vitest';
import { ciede2000, contrastText, deltaE76, hexDistance, nearestThreads, normalizeHex, parseHex, rgbToLab, toHex } from './color';

describe('color', () => {
  it('parses and formats hex colors', () => {
    expect(parseHex('#fff')).toEqual({ r: 255, g: 255, b: 255 });
    expect(parseHex('0047AB')).toEqual({ r: 0, g: 71, b: 171 });
    expect(parseHex('nope')).toBeNull();
    expect(toHex({ r: 300, g: -2, b: 15.6 })).toBe('#ff0010');
    expect(normalizeHex('#ABC')).toBe('#aabbcc');
  });

  it('converts sRGB to Lab (D65)', () => {
    const white = rgbToLab({ r: 255, g: 255, b: 255 });
    expect(white.L).toBeCloseTo(100, 1);
    expect(Math.abs(white.a)).toBeLessThan(0.01);
    const red = rgbToLab({ r: 255, g: 0, b: 0 });
    expect(red.L).toBeCloseTo(53.24, 1);
    expect(red.a).toBeCloseTo(80.09, 1);
    expect(red.b).toBeCloseTo(67.2, 1);
  });

  // Reference pairs from Sharma, Wu & Dalal (2005), "The CIEDE2000 color-difference formula".
  it.each([
    [{ L: 50, a: 2.6772, b: -79.7751 }, { L: 50, a: 0, b: -82.7485 }, 2.0425],
    [{ L: 50, a: 3.1571, b: -77.2803 }, { L: 50, a: 0, b: -82.7485 }, 2.8615],
    [{ L: 50, a: 2.5, b: 0 }, { L: 50, a: 0, b: -2.5 }, 4.3065],
    [{ L: 50, a: 2.5, b: 0 }, { L: 73, a: 25, b: -18 }, 27.1492],
    [{ L: 60.2574, a: -34.0099, b: 36.2677 }, { L: 60.4626, a: -34.1751, b: 39.4387 }, 1.2644],
    [{ L: 22.7233, a: 20.0904, b: -46.694 }, { L: 23.0331, a: 14.973, b: -42.5619 }, 2.0373],
    [{ L: 2.0776, a: 0.0795, b: -1.135 }, { L: 0.9033, a: -0.0636, b: -0.5514 }, 0.9082],
  ])('CIEDE2000 matches the published value %#', (a, b, expected) => {
    expect(ciede2000(a, b)).toBeCloseTo(expected, 3);
    expect(ciede2000(b, a)).toBeCloseTo(expected, 3);
  });

  it('finds the nearest threads', () => {
    const chart = [
      { color: '#000000', name: 'Black' },
      { color: '#ff0000', name: 'Red' },
      { color: '#cc0000', name: 'Dark red' },
      { color: '#ffffff', name: 'White' },
    ];
    const m = nearestThreads('#dd1111', chart, 2);
    expect(m.map((x) => x.thread.name)).toEqual(['Dark red', 'Red']);
    expect(m[0].distance).toBeLessThan(m[1].distance);
    expect(nearestThreads('zzz', chart)).toEqual([]);
    expect(hexDistance('#123456', '#123456')).toBe(0);
    expect(deltaE76({ L: 0, a: 0, b: 0 }, { L: 3, a: 4, b: 0 })).toBe(5);
  });

  it('picks readable text colors', () => {
    expect(contrastText('#ffffff')).toBe('#000000');
    expect(contrastText('#1b1b1b')).toBe('#ffffff');
  });
});
