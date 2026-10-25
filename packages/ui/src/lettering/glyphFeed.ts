// ui-k45 (glyphLayout): asks the engine where the letters of one text object are (`glyphLayout`)
// and keeps the answer current while the tool is open. The first version of an object is asked at
// once; later changes (overrides committed, text edited, object moved) after a short pause
// (debounce). One request at a time: changes made meanwhile are asked for when it returns (the
// newest version wins); answers for an object that is no longer followed (another selection,
// another document) are dropped. Drags never ask: the handles follow the drag analytically from the
// newest answer (`placementsOnCanvas`).

import type { EngineApi, KObject, Rect } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { glyphObjectKey, placementsShapeBox, type EngineLetters } from './placements';
import { textShapeBox } from './layout';
import { measureLayout } from './probe';
import { unwarpBox } from './envelope';

/** Pause after a change before the engine is asked again (ms). */
export const GLYPH_LAYOUT_DEBOUNCE_MS = 40;

export interface GlyphFeed {
  /** Follow this version of a text object (null = none). */
  follow(o: KObject | null): void;
  /** The newest answer for object `id` (null before the first one). */
  current(id: string | null): EngineLetters | null;
  dispose(): void;
}

export interface GlyphFeedEvents {
  /** A fresh answer for the followed object. */
  answer(e: EngineLetters): void;
  /** The engine could not lay out this version (e.g. a missing font). */
  error(ref: KObject, err: unknown): void;
}

/** Does the active document's engine have `glyphLayout`? */
export function hasGlyphLayout(c: Controller): boolean {
  return typeof c.engine.glyphLayout === 'function';
}

export function createGlyphFeed(c: Controller, events: GlyphFeedEvents, debounceMs = GLYPH_LAYOUT_DEBOUNCE_MS): GlyphFeed {
  let target: KObject | null = null;
  let key = '';
  let result: EngineLetters | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let inflight = false;
  let again = false;
  /** Bumped when the followed object (or document) changes: older answers are dropped. */
  let gen = 0;
  let engineOf: EngineApi | null = null;
  let disposed = false;

  const run = async () => {
    timer = null;
    if (inflight) {
      again = true;
      return;
    }
    inflight = true;
    try {
      do {
        again = false;
        const ref = target;
        const engine = c.engine;
        if (!ref || !engine.glyphLayout) break;
        const my = gen;
        let placements: EngineLetters['placements'] | null = null;
        let err: unknown = null;
        try {
          placements = await engine.glyphLayout(ref.id);
        } catch (e) {
          err = e;
        }
        if (disposed) return;
        // Another object or document meanwhile: this answer is stale (the loop asks again).
        if (my !== gen || c.engine !== engine) continue;
        if (placements) {
          result = { ref, placements };
          events.answer(result);
        } else events.error(ref, err);
      } while (again && !disposed);
    } finally {
      inflight = false;
    }
  };

  return {
    follow(o) {
      if (disposed) return;
      if (!o) {
        if (timer) clearTimeout(timer);
        timer = null;
        if (target) gen++;
        target = null;
        key = '';
        result = null;
        return;
      }
      const k = glyphObjectKey(o, c.store.getState().design?.settings.defaults_version ?? 0);
      if (k === key && c.engine === engineOf) return;
      const sameObject = target?.id === o.id && c.engine === engineOf && result?.ref.id === o.id;
      if (!sameObject && (target?.id !== o.id || c.engine !== engineOf)) {
        gen++;
        result = null;
      }
      target = o;
      key = k;
      engineOf = c.engine;
      if (timer) clearTimeout(timer);
      timer = null;
      if (sameObject) timer = setTimeout(() => void run(), debounceMs);
      else void run();
    },
    current(id) {
      return id && result && result.ref.id === id && c.engine === engineOf ? result : null;
    },
    dispose() {
      disposed = true;
      gen++;
      if (timer) clearTimeout(timer);
      timer = null;
    },
  };
}

/**
 * The un-warped box of a text object in shape coordinates (the envelope box, LT-11): from the
 * engine's letter placements when it has `glyphLayout` and the text has no envelope yet (exact),
 * else measured (`measureLayout`); with an envelope and no measurement, the placements' warped box
 * unwarped.
 */
export async function textBox(c: Controller, o: KObject): Promise<Rect | null> {
  if (o.shape.type !== 'text') return null;
  const spec = o.shape;
  const engine = c.engine;
  const fromEngine = async () => (engine.glyphLayout ? placementsShapeBox({ ref: o, placements: await engine.glyphLayout(o.id) }) : null);
  if (engine.glyphLayout && !o.envelope) {
    try {
      const b = await fromEngine();
      if (b) return b;
    } catch {
      /* measured below */
    }
  }
  const l = await measureLayout(c, o, c.store.getState().outlines[o.id]);
  if (l) return textShapeBox(spec, l.letters);
  if (engine.glyphLayout && o.envelope) {
    try {
      const b = await fromEngine();
      return b ? unwarpBox(o.envelope, b) : null;
    } catch {
      return null;
    }
  }
  return null;
}
