// Built-in fonts of the web build (D-63): the converted `.kasfont` files are not compiled into
// the `.wasm`. `scripts/build-wasm.mjs` copies them to `pkg/fonts/`; the bundler emits them as
// separately cached, hashed assets; the worker fetches them while the module compiles and
// registers them before it reports ready, so text never meets a missing built-in font.

/** The part of the wasm glue that handles built-in fonts. */
export interface FontGlue {
  fontsBundled(): boolean;
  /** `[[name, file], …]` JSON. */
  builtinFontFiles(): string;
  registerBuiltinFont(name: string, bytes: Uint8Array): void;
  /** `string[]` JSON. */
  missingBuiltinFonts(): string;
}

/** File name (last path component) of a URL or module path. */
export function fileOf(path: string): string {
  const clean = path.split(/[?#]/)[0];
  return clean.slice(clean.lastIndexOf('/') + 1);
}

/**
 * Start fetching every font file: `urls` maps module paths (`…/pkg/fonts/<file>`) to their
 * served URLs. Returns file name → bytes; a failed file is retried once, then left out.
 */
export async function fetchFonts(
  urls: Record<string, string>,
  fetcher: (url: string) => Promise<Response> = (u) => fetch(u),
): Promise<Map<string, Uint8Array>> {
  const get = async (url: string): Promise<Uint8Array> => {
    const res = await fetcher(url);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return new Uint8Array(await res.arrayBuffer());
  };
  const entries = await Promise.all(
    Object.entries(urls).map(async ([path, url]) => {
      try {
        return [fileOf(path), await get(url).catch(() => get(url))] as const;
      } catch {
        return null;
      }
    }),
  );
  return new Map(entries.filter((e): e is readonly [string, Uint8Array] => e !== null));
}

/**
 * Register the fetched fonts the module expects. Throws a readable error when the module needs
 * fonts that could not be loaded (or are broken), so the engine never starts without them.
 */
export function registerFonts(glue: FontGlue, files: Map<string, Uint8Array>): number {
  if (glue.fontsBundled()) return 0;
  const expected = JSON.parse(glue.builtinFontFiles()) as [string, string][];
  let registered = 0;
  const problems: string[] = [];
  for (const [name, file] of expected) {
    const bytes = files.get(file);
    if (!bytes) {
      problems.push(`${file} could not be loaded`);
      continue;
    }
    try {
      glue.registerBuiltinFont(name, bytes);
      registered++;
    } catch (e) {
      problems.push(`${file}: ${e instanceof Error ? e.message : String(e)}`);
    }
  }
  const missing = JSON.parse(glue.missingBuiltinFonts()) as string[];
  if (missing.length) {
    throw new Error(`the built-in fonts are missing (${problems.join('; ') || missing.join(', ')})`);
  }
  return registered;
}
