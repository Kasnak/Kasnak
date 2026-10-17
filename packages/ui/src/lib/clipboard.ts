// Copy/paste of objects between tabs and Kasnak windows (D-39).
//
// The clipboard carries the objects plus only the threads they use (`object.thread` indexes
// that list). A paste merges those threads into the target palette — identical threads are
// reused — and remaps the objects' thread indices, all in one undo step. A text form
// (`kasnak-objects/v1:` + JSON) goes to the system clipboard so paste also works between
// windows and instances.

import { newId, type Command, type Design, type KObject, type Point, type Rect, type Thread } from '@kasnak/engine-api';
import { rectCenter, unionRects } from './geometry';
import { deepClone } from './objects';
import type { ClipboardData } from '../store/store';

export const CLIPBOARD_PREFIX = 'kasnak-objects/v1:';

/** Clipboard data for `objects` of `design` (deep copies; threads reduced to the used ones). */
export function makeClipboard(design: Design, objects: KObject[], bounds: Record<string, Rect>, sourceTab: string | null): ClipboardData {
  const used = [...new Set(objects.map((o) => o.thread))].sort((a, b) => a - b);
  const index = new Map(used.map((t, i) => [t, i]));
  const fallback: Thread = { color: '#000000', name: 'Black' };
  return {
    stamp: newId(),
    objects: objects.map((o) => ({ ...deepClone(o), thread: index.get(o.thread) ?? 0 })),
    threads: used.map((t) => ({ ...(design.palette[t] ?? fallback) })),
    bounds: unionRects(objects.map((o) => bounds[o.id]).filter(Boolean)),
    sourceTab,
    machine: design.settings.machine ?? null,
    pastes: 0,
  };
}

const norm = (v: string | undefined) => (v ?? '').trim().toLowerCase();

/** Same thread: colour, name, brand and code match (case-insensitive). */
export function sameThread(a: Thread, b: Thread): boolean {
  return norm(a.color) === norm(b.color) && norm(a.name) === norm(b.name) && norm(a.brand) === norm(b.brand) && norm(a.code) === norm(b.code);
}

/**
 * Merge `threads` into `palette`: identical threads are reused, others appended.
 * Returns the new palette (same array when unchanged) and the index of every thread in it.
 */
export function mergeThreads(palette: Thread[], threads: Thread[]): { palette: Thread[]; map: number[]; changed: boolean } {
  const next = palette.slice();
  const map = threads.map((t) => {
    const i = next.findIndex((p) => sameThread(p, t));
    if (i >= 0) return i;
    next.push({ ...t });
    return next.length - 1;
  });
  const changed = next.length !== palette.length;
  return { palette: changed ? next : palette, map, changed };
}

/**
 * The commands that paste `objects` (clipboard copies with new ids; `thread` indexes
 * `threads`) into `design`: the merged palette when new threads are needed, then the objects
 * with their threads remapped.
 */
export function pasteCommands(design: Design, threads: Thread[], objects: KObject[]): Command[] {
  const { palette, map, changed } = mergeThreads(design.palette, threads);
  const commands: Command[] = [];
  if (changed) commands.push({ type: 'set_palette', palette });
  for (const o of objects) commands.push({ type: 'add_object', object: { ...o, thread: map[o.thread] ?? 0 }, index: null });
  return commands;
}

/** Offset that centres `data` on `center` (or zero without bounds). */
export function centringDelta(data: ClipboardData, center: Point): Point {
  if (!data.bounds) return { x: 0, y: 0 };
  const c = rectCenter(data.bounds);
  return { x: center.x - c.x, y: center.y - c.y };
}

/** Text form for the system clipboard. */
export function serializeClipboard(data: ClipboardData): string {
  const { stamp, objects, threads, bounds, machine } = data;
  return CLIPBOARD_PREFIX + JSON.stringify({ stamp, objects, threads, bounds, machine });
}

/** Parse the system clipboard text; null when it is not (valid) Kasnak objects. */
export function parseClipboard(text: string | null | undefined): ClipboardData | null {
  if (!text || !text.startsWith(CLIPBOARD_PREFIX)) return null;
  try {
    const v = JSON.parse(text.slice(CLIPBOARD_PREFIX.length)) as Partial<ClipboardData>;
    if (!Array.isArray(v.objects) || !Array.isArray(v.threads) || typeof v.stamp !== 'string') return null;
    const okObjects = v.objects.every(
      (o) => o && typeof o === 'object' && typeof o.id === 'string' && typeof o.thread === 'number' && o.shape && o.stitch && o.thread >= 0 && o.thread < v.threads!.length,
    );
    const okThreads = v.threads.every((t) => t && typeof t.color === 'string' && typeof t.name === 'string');
    if (!okObjects || !okThreads || v.objects.length === 0) return null;
    return {
      stamp: v.stamp,
      objects: v.objects,
      threads: v.threads,
      bounds: v.bounds ?? null,
      sourceTab: null,
      machine: v.machine ?? null,
      pastes: 0,
    };
  } catch {
    return null;
  }
}
