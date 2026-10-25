// Built-in fonts of the web build (D-63): fetched next to the .wasm, registered before 'ready'.
import { describe, expect, it } from 'vitest';
import { fetchFonts, fileOf, registerFonts, type FontGlue } from './fonts';

const ok = (bytes: number[]) => new Response(new Uint8Array(bytes));

function glue(bundled: boolean, expected: [string, string][]) {
  const registered = new Map<string, Uint8Array>();
  const g: FontGlue & { registered: typeof registered } = {
    registered,
    fontsBundled: () => bundled,
    builtinFontFiles: () => JSON.stringify(expected),
    registerBuiltinFont(name, bytes) {
      if (bytes[0] !== 0x4b) throw new Error('invalid input: not a Kasnak font');
      registered.set(name, bytes);
    },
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
});
