// Built-in fonts of the web build (D-63): the converted `.kasfont` files are not compiled into
// the `.wasm`. `scripts/build-wasm.mjs` copies them to `pkg/fonts/`; the bundler emits them as
// separately cached, hashed assets; the worker fetches them while the module compiles and
// registers them before it reports ready, so text never meets a missing built-in font. The large
// Chinese, Japanese and Korean fonts (D-112) and those of other writings (D-117) are fetched when a
// text first uses one (LargeFonts).

/** The part of the wasm glue that handles built-in fonts. */
export interface FontGlue {
  fontsBundled(): boolean;
  /** `[[name, file], …]` JSON. */
  builtinFontFiles(): string;
  registerBuiltinFont(name: string, bytes: Uint8Array): void;
  /** `string[]` JSON. */
  missingBuiltinFonts(): string;
  /** `[[name, file], …]` JSON: the large fonts. */
  onDemandFontFiles(): string;
  /** `string[]` JSON: large fonts asked for since the last call and not registered yet. */
  takeWantedFonts(): string;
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

/** The large fonts a text with these characters may need (the engine picks one of them). */
export function fontsForText(text: string): string[] {
  if (/[\u0600-\u06ff\u0750-\u077f\ufb50-\ufdff\ufe70-\ufefc]/.test(text)) return ['kasnak-arabic'];
  if (/[\u0590-\u05ff\ufb1d-\ufb4f]/.test(text)) return ['kasnak-hebrew'];
  if (/[\u0e00-\u0e7f]/.test(text)) return ['kasnak-thai'];
  if (/[\u0900-\u097f]/.test(text)) return ['kasnak-hindi'];
  if (/[\u3041-\u30ff]/.test(text)) return ['kasnak-japanese'];
  if (/[\uac00-\ud7a3\u3131-\u318e]/.test(text)) return ['kasnak-korean'];
  return /[\u3400-\u9fff\uf900-\ufaff]/.test(text) ? ['kasnak-chinese-simplified', 'kasnak-chinese-traditional', 'kasnak-japanese'] : [];
}

/** A font that could not be fetched (offline) is tried again after this long. */
const RETRY_MS = 15_000;

/** Fetches and registers the large fonts when a text asks for one. `urls`: as for fetchFonts. */
export class LargeFonts {
  private readonly failed = new Map<string, number>();

  constructor(
    private readonly glue: FontGlue,
    private readonly urls: Record<string, string>,
    private readonly fetcher?: (url: string) => Promise<Response>,
    private readonly now: () => number = Date.now,
  ) {}

  /** Load `names` that are large fonts; true when at least one was registered. */
  async load(names: string[]): Promise<boolean> {
    const files = new Map(JSON.parse(this.glue.onDemandFontFiles()) as [string, string][]);
    const wanted = names.filter((n) => files.has(n) && this.now() - (this.failed.get(n) ?? -Infinity) > RETRY_MS);
    if (!wanted.length) return false;
    const want = new Set(wanted.map((n) => files.get(n)));
    const urls = Object.fromEntries(Object.entries(this.urls).filter(([path]) => want.has(fileOf(path))));
    const got = await fetchFonts(urls, this.fetcher);
    let any = false;
    for (const name of wanted) {
      const bytes = got.get(files.get(name)!);
      try {
        if (!bytes) throw new Error('not loaded');
        this.glue.registerBuiltinFont(name, bytes);
        this.failed.delete(name);
        any = true;
      } catch {
        this.failed.set(name, this.now());
      }
    }
    return any;
  }

  /** Load what the engine asked for since the last call. */
  loadWanted(): Promise<boolean> {
    return this.load(JSON.parse(this.glue.takeWantedFonts()) as string[]);
  }
}
