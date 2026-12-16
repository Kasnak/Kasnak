import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { readExp } from '../src/exp';
import { fromPattern } from '../src/engine';
import { TR } from '../src/i18n';
import { isPhone, pickAssets } from '../src/releases';
import manifest from '../src/sew.json';

const at = (p: string) => fileURLToPath(new URL(p, import.meta.url));

describe('sewn artwork', () => {
  it('matches its manifest: stitch count, size and one colour per block', () => {
    const files = readdirSync(at('../src/sew')).map((f) => f.replace('.exp', ''));
    expect(files.sort()).toEqual(Object.keys(manifest).sort());
    for (const [name, m] of Object.entries(manifest)) {
      const d = readExp(new Uint8Array(readFileSync(at(`../src/sew/${name}.exp`))));
      expect([name, d.st.length / 5, d.drops, d.st.at(-1)! + 1]).toEqual([name, m.n, m.d, m.c.length]);
      expect(d.w).toBeCloseTo(m.w, 1);
      expect(d.h).toBeCloseTo(m.h, 1);
    }
  });

  it('draws engine stitches but not jumps and trims', () => {
    const b = new ArrayBuffer(5 * 12), f = new Float32Array(b), u = new Uint32Array(b);
    [[0, 0, 0], [1, 0, 0], [5, 0, 1], [5, 1, 0], [5, 2, 256]].forEach(([x, y, k], i) => { f[i * 3] = x; f[i * 3 + 1] = y; u[i * 3 + 2] = k; });
    expect(fromPattern(b, ['#111111', '#222222']).st).toEqual([0, 0, 10, 0, 0, 50, 10, 50, 20, 1]);
  });
});

describe('translation', () => {
  it('has Turkish for every marked element, and nothing unused', () => {
    const html = readFileSync(at('../index.html'), 'utf8');
    const used = new Set([...html.matchAll(/data-t(?:-label|-alt)?="([^"]+)"/g)].map((m) => m[1]));
    expect([...used].sort()).toEqual(Object.keys(TR).sort());
  });
});

describe('downloads', () => {
  const asset = (name: string) => ({ name, size: 5, browser_download_url: `https://x/${name}` });
  const rel = (v: string, names: string[], draft = false) => ({ tag_name: `v${v}`, draft, prerelease: false, assets: names.map(asset) });

  it('takes the highest published version that has each file', () => {
    const a = pickAssets([rel('0.9.9', ['Kasnak_0.9.9_x64-setup.exe']), rel('0.11.0', ['Kasnak_0.11.0_x64-setup.exe'], true), rel('0.10.0', ['Kasnak_0.10.0_x64-setup.exe', 'Kasnak_0.10.0_x64-setup.exe.sig']), rel('0.8.0', ['Kasnak_0.8.0_x64-setup.exe', 'Kasnak_0.8.0_aarch64.dmg'])]);
    expect([a.exe?.version, a.exe?.url, a.dmg?.version]).toEqual(['0.10.0', 'https://x/Kasnak_0.10.0_x64-setup.exe', '0.8.0']);
    expect(a.deb).toBeUndefined();
  });

  it('knows a phone or tablet', () => {
    expect(isPhone('Mozilla/5.0 (Windows NT 10.0; Win64; x64)')).toBe(false);
    expect(isPhone('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)')).toBe(false);
    expect(isPhone('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', 5)).toBe(true); // iPad
    expect(isPhone('Mozilla/5.0 (Linux; Android 15)')).toBe(true);
    expect(isPhone('Mozilla/5.0 (X11; Linux x86_64)')).toBe(false);
  });
});
