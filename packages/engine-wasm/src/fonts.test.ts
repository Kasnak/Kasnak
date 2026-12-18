// Built-in fonts of the web build (D-63): fetched next to the .wasm, registered before 'ready'.
import { describe, expect, it } from 'vitest';
import { fetchFonts, fileOf, fontsForText, LargeFonts, registerFonts, type FontGlue } from './fonts';

const ok = (bytes: number[]) => new Response(new Uint8Array(bytes));

function glue(bundled: boolean, expected: [string, string][], large: [string, string][] = [], wanted: string[] = []) {
  const registered = new Map<string, Uint8Array>();
  const g: FontGlue & { registered: typeof registered } = {
    registered,
    fontsBundled: () => bundled,
    builtinFontFiles: () => JSON.stringify(expected),
    registerBuiltinFont(name, bytes) {
      if (bytes[0] !== 0x4b) throw new Error('invalid input: not a Kasnak font');
      registered.set(name, bytes);
    },
    onDemandFontFiles: () => JSON.stringify(large),
    takeWantedFonts: () => JSON.stringify(wanted.splice(0)),
    missingBuiltinFonts: () => JSON.stringify(bundled ? [] : expected.map(([n]) => n).filter((n) => !registered.has(n))),
  };
  return g;
}

describe('built-in fonts of the web build', () => {
  it('names files by their last path component', () => {
    expect(fileOf('../pkg/fonts/kasnak-script.kasfont')).toBe('kasnak-script.kasfont');
    expect(fileOf('/assets/kasnak-script-AbC123.kasfont?v=1')).toBe('kasnak-script-AbC123.kasfont');
  });

  it('fetches every file in parallel, retries once, leaves out what fails', async () => {
    const calls: string[] = [];
    let flaky = 0;
    const files = await fetchFonts(
      { '../pkg/fonts/a.kasfont': '/x/a-1.kasfont', '../pkg/fonts/b.kasfont': '/x/b-2.kasfont', '../pkg/fonts/c.kasfont': '/x/c-3.kasfont' },
      async (url) => {
        calls.push(url);
        if (url.includes('b-2') && flaky++ === 0) return new Response(null, { status: 503 });
        if (url.includes('c-3')) throw new Error('offline');
        return ok([0x4b, 1]);
      },
    );
    expect([...files.keys()].sort()).toEqual(['a.kasfont', 'b.kasfont']);
    expect(calls.filter((c) => c.includes('b-2'))).toHaveLength(2);
    expect(calls.filter((c) => c.includes('c-3'))).toHaveLength(2);
  });

  it('registers what the module expects, or refuses to start without it', () => {
    const files = new Map([
      ['a.kasfont', new Uint8Array([0x4b])],
      ['b.kasfont', new Uint8Array([0x4b])],
    ]);
    const g = glue(false, [
      ['font-a', 'a.kasfont'],
      ['font-b', 'b.kasfont'],
    ]);
    expect(registerFonts(g, files)).toBe(2);
    expect([...g.registered.keys()]).toEqual(['font-a', 'font-b']);

    const missing = glue(false, [
      ['font-a', 'a.kasfont'],
      ['font-c', 'c.kasfont'],
    ]);
    expect(() => registerFonts(missing, files)).toThrow(/c\.kasfont could not be loaded/);
    const broken = glue(false, [['font-a', 'a.kasfont']]);
    expect(() => registerFonts(broken, new Map([['a.kasfont', new Uint8Array([0])]]))).toThrow(/not a Kasnak font/);
    // A module with the fonts compiled in needs nothing.
    expect(registerFonts(glue(true, [['font-a', 'a.kasfont']]), new Map())).toBe(0);
  });

  it('loads a large font when the engine asks for it, and waits before it tries a failed one again', async () => {
    const wanted = ['kasnak-japanese'];
    const g = glue(false, [], [['kasnak-japanese', 'j.kasfont'], ['kasnak-korean', 'k.kasfont']], wanted);
    let now = 0;
    let online = false;
    const calls: string[] = [];
    const fonts = new LargeFonts(g, { '../pkg/fonts/j.kasfont': '/x/j-1.kasfont', '../pkg/fonts/k.kasfont': '/x/k-1.kasfont' }, async (url) => {
      calls.push(url);
      if (!online) throw new Error('offline');
      return ok([0x4b]);
    }, () => now);
    expect(await fonts.loadWanted()).toBe(false);
    expect(calls).toEqual(['/x/j-1.kasfont', '/x/j-1.kasfont']);
    online = true;
    wanted.push('kasnak-japanese');
    expect(await fonts.loadWanted()).toBe(false);
    expect(calls).toHaveLength(2);
    now = 20_000;
    wanted.push('kasnak-japanese');
    expect(await fonts.loadWanted()).toBe(true);
    expect([...g.registered.keys()]).toEqual(['kasnak-japanese']);
    expect(await fonts.load(['kasnak-sans'])).toBe(false);
  });

  it('knows which large fonts a text may need', () => {
    expect(fontsForText('Anna 2026')).toEqual([]);
    expect(fontsForText('愛してる')).toEqual(['kasnak-japanese']);
    expect(fontsForText('사랑')).toEqual(['kasnak-korean']);
    expect(fontsForText('شكرا')).toEqual(['kasnak-arabic']);
    expect(fontsForText('שלום')).toEqual(['kasnak-hebrew']);
    expect(fontsForText('สวัสดี')).toEqual(['kasnak-thai']);
    expect(fontsForText('नमस्ते')).toEqual(['kasnak-hindi']);
    expect(fontsForText('愛')).toHaveLength(3);
  });
});
