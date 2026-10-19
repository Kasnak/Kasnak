// A scratch document (D-39 `createDocument`) for measuring and previewing lettering without
// touching the user's design: letter layout probes (LT-10), font previews of the user's text
// (LT-02) and the glyph grid of a converted font (LT-04). One per controller, used by one job at a
// time, closed after a short idle time.

import type { EngineApi, FontRef, KObject, Polyline } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';

interface ScratchState {
  engine: EngineApi | null;
  creating: Promise<EngineApi> | null;
  queue: Promise<unknown>;
  timer: ReturnType<typeof setTimeout> | null;
  /** Embedded font bytes by asset name (read once from the document that uses them). */
  fontBytes: Map<string, Uint8Array>;
  disposed: boolean;
}

const states = new WeakMap<Controller, ScratchState>();
const IDLE_MS = 20_000;

function stateOf(c: Controller): ScratchState {
  let s = states.get(c);
  if (!s) {
    s = { engine: null, creating: null, queue: Promise.resolve(), timer: null, fontBytes: new Map(), disposed: false };
    states.set(c, s);
  }
  return s;
}

export function scratchAvailable(c: Controller): boolean {
  return typeof c.root.createDocument === 'function';
}

/** Run `fn` on the scratch document (serialised). Rejects when scratch documents are not available. */
export function withScratch<T>(c: Controller, fn: (e: EngineApi) => Promise<T>): Promise<T> {
  const s = stateOf(c);
  const job = async (): Promise<T> => {
    if (s.disposed) throw new Error('scratch disposed');
    if (s.timer) clearTimeout(s.timer);
    s.timer = null;
    if (!s.engine) {
      if (!scratchAvailable(c)) throw new Error('no scratch documents');
      s.creating ??= c.root.createDocument!();
      s.engine = await s.creating;
      s.creating = null;
    }
    try {
      return await fn(s.engine);
    } finally {
      s.timer = setTimeout(() => void closeScratch(c), IDLE_MS);
    }
  };
  const next = s.queue.then(job, job);
  s.queue = next.catch(() => undefined);
  return next;
}

/** Free the scratch document (idle timeout, app unmount). */
export async function closeScratch(c: Controller, dispose = false): Promise<void> {
  const s = stateOf(c);
  if (s.timer) clearTimeout(s.timer);
  s.timer = null;
  if (dispose) s.disposed = true;
  const e = s.engine;
  s.engine = null;
  if (e?.closeDocument) await e.closeDocument().catch(() => undefined);
}

/** The font as the scratch document knows it (embedded fonts are copied over as assets). */
async function scratchFont(c: Controller, scratch: EngineApi, font: FontRef): Promise<FontRef> {
  if (font.source !== 'embedded' || !scratch.putAsset) return font;
  const s = stateOf(c);
  let bytes = s.fontBytes.get(font.asset);
  if (!bytes) {
    if (!c.engine.getAsset) return font;
    bytes = await c.engine.getAsset(font.asset);
    s.fontBytes.set(font.asset, bytes);
  }
  const asset = await scratch.putAsset(bytes, 'font.kasfont');
  return { source: 'embedded', asset };
}

/** Remember font bytes for an asset name (fonts converted / embedded by the UI itself). */
export function rememberFontBytes(c: Controller, asset: string, bytes: Uint8Array): void {
  stateOf(c).fontBytes.set(asset, bytes);
}

/**
 * Outlines (shape-free world mm, the objects have no transform) of every object, in one scratch
 * session: the design is reset, the objects are added, their outlines read. A failing object
 * gives null.
 */
export function scratchOutlines(c: Controller, objects: KObject[], opts: { fontBytes?: Uint8Array } = {}): Promise<(Polyline[] | null)[]> {
  return withScratch(c, async (e) => {
    await e.newDesign();
    // `.kasfont` bytes not stored anywhere yet (the font wizard): objects use the asset name UNSAVED_FONT.
    const own = opts.fontBytes && e.putAsset ? await e.putAsset(opts.fontBytes, 'font.kasfont') : null;
    const prepared: KObject[] = [];
    for (const o of objects) {
      if (o.shape.type === 'text') {
        const f = o.shape.font;
        const font: FontRef = f.source === 'embedded' && f.asset === UNSAVED_FONT ? (own ? { source: 'embedded', asset: own } : f) : await scratchFont(c, e, f);
        prepared.push({ ...o, shape: { ...o.shape, font } });
      } else prepared.push(o);
    }
    const ok: boolean[] = [];
    // One add per object: a font the engine can't load fails only its own object.
    for (const o of prepared) {
      try {
        await e.apply({ type: 'add_object', object: { ...o, thread: 0 }, index: null });
        ok.push(true);
      } catch {
        ok.push(false);
      }
    }
    return Promise.all(prepared.map((o, i) => (ok[i] ? e.objectOutlines(o.id).catch(() => null) : Promise.resolve(null))));
  });
}

/** Asset name standing for `scratchOutlines`' `fontBytes`. */
export const UNSAVED_FONT = '@unsaved-font';
