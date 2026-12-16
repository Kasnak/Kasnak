// The "type a name" demo: the real Kasnak engine (WebAssembly), loaded on first use.
import { createWasmEngine, type WasmEngineApi } from '@kasnak/engine-wasm';
import { defaultStitch, defaultTextSpec, newObject } from '@kasnak/engine-api';
import type { Design } from './sew';

/** Stitch buffer of the engine (docs/contracts.md): [f32 x mm, f32 y mm, u32 kind | block << 8]. */
export function fromPattern(buffer: ArrayBuffer, colors: string[], drops = 0): Design {
  const f = new Float32Array(buffer), u = new Uint32Array(buffer), st: number[] = [];
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, sewing = false;
  for (let i = 0; i + 2 < f.length; i += 3) {
    const stitch = (u[i + 2] & 0xff) === 0, x = f[i] * 10, y = f[i + 1] * 10;
    if (stitch) {
      if (sewing) st.push(f[i - 3] * 10, f[i - 2] * 10, x, y, u[i + 2] >>> 8);
      x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
    }
    sewing = stitch;
  }
  return { st, colors, x0: x0 / 10, y0: y0 / 10, w: (x1 - x0) / 10, h: (y1 - y0) / 10, drops };
}

let engine: Promise<WasmEngineApi> | null = null;

/** Digitizes `text`; throws when the engine cannot start. */
export async function sewName(text: string, font: string): Promise<{ design: Design; seconds: number }> {
  // no WebMCP tools on the website: this is a demo, not an open document
  engine ??= createWasmEngine({ modelContext: () => null });
  const e = await engine.catch((err: unknown) => { engine = null; throw err; });
  await e.newDesign();
  const spec = { ...defaultTextSpec(), text, height_mm: 24, font: { source: 'builtin' as const, name: font } };
  await e.apply({ type: 'add_object', object: newObject({ type: 'text', ...spec }, defaultStitch('satin'), 0, text) });
  const [pattern, stats] = await Promise.all([e.pattern(), e.stats()]);
  return { design: fromPattern(pattern.buffer, pattern.threads.map((t) => t.color), stats.stitch_count), seconds: stats.estimated_seconds };
}
