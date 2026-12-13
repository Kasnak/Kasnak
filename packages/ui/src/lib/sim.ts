// Sewing simulation (D-41): the machine time model (mirrors kasnak-engine `TimeModel`, so the
// simulated total equals `stats().estimated_seconds`), a timeline over the planned command
// stream (time ↔ progress), pause events and object ranges. Needle position, events and colour
// block ranges come from @kasnak/renderer (`needleState`, `eventsBetween`, `blockRanges`), the
// same helpers the renderer uses to draw the needle, loose jump threads and recent stitches.

import type { Point } from '@kasnak/engine-api';
import { eventsBetween, needleState } from '@kasnak/renderer';
import { CMD_COLOR_CHANGE, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM, type DecodedStitches } from './stitchBuffer';

export { blockRanges, type BlockRange } from '@kasnak/renderer';

export interface TimeModel {
  stitchesPerMinute: number;
  jumpSeconds: number;
  jumpMmPerSecond: number;
  trimSeconds: number;
  colorChangeSeconds: number;
  stopSeconds: number;
}

/** Same numbers as the engine (docs/engine/engine.md §6): home vs multi-needle machines. */
export function timeModelFor(machine: { needles: number } | null | undefined): TimeModel {
  const multi = (machine?.needles ?? 1) > 1;
  return {
    stitchesPerMinute: multi ? 900 : 650,
    jumpSeconds: 0.2,
    jumpMmPerSecond: 80,
    trimSeconds: multi ? 2 : 6,
    colorChangeSeconds: multi ? 5 : 45,
    stopSeconds: 30,
  };
}

export interface Timeline {
  /** Command count. */
  count: number;
  /** Start time of command i (s); start[count] = total. */
  start: Float64Array;
  total: number;
}

/** Duration of every command like `TimeModel::estimate` (position starts at the origin, moves update it). */
export function buildTimeline(d: DecodedStitches, m: TimeModel): Timeline {
  const start = new Float64Array(d.count + 1);
  let t = 0;
  let px = 0;
  let py = 0;
  for (let i = 0; i < d.count; i++) {
    start[i] = t;
    switch (d.kind[i]) {
      case CMD_STITCH:
        t += 60 / m.stitchesPerMinute;
        break;
      case CMD_JUMP: {
        const dist = Math.hypot(d.x[i] - px, d.y[i] - py);
        if (Number.isFinite(dist)) t += m.jumpSeconds + dist / m.jumpMmPerSecond;
        break;
      }
      case CMD_TRIM:
        t += m.trimSeconds;
        break;
      case CMD_COLOR_CHANGE:
        t += m.colorChangeSeconds;
        break;
      case CMD_STOP:
        t += m.stopSeconds;
        break;
      default:
        break;
    }
    if (d.kind[i] === CMD_STITCH || d.kind[i] === CMD_JUMP) {
      px = d.x[i];
      py = d.y[i];
    }
  }
  start[d.count] = t;
  return { count: d.count, start, total: t };
}

/** Elapsed machine time at a (fractional) progress = commands done. */
export function timeAt(tl: Timeline, progress: number): number {
  if (progress <= 0) return 0;
  if (progress >= tl.count) return tl.total;
  const i = Math.floor(progress);
  return tl.start[i] + (tl.start[i + 1] - tl.start[i]) * (progress - i);
}

/** Fractional progress reached at machine time `t` (inverse of `timeAt`). */
export function progressAt(tl: Timeline, t: number): number {
  if (t <= 0) return 0;
  if (t >= tl.total) return tl.count;
  let lo = 0;
  let hi = tl.count;
  // largest i with start[i] <= t
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (tl.start[mid] <= t) lo = mid;
    else hi = mid - 1;
  }
  const dur = tl.start[lo + 1] - tl.start[lo];
  return dur > 0 ? lo + (t - tl.start[lo]) / dur : lo + 1;
}

export type SimEventKind = 'color' | 'stop' | 'trim';

export interface SimEvent {
  kind: SimEventKind;
  /** Command index of the event. */
  index: number;
}

const EVENT_KIND: Record<number, SimEventKind> = { [CMD_COLOR_CHANGE]: 'color', [CMD_STOP]: 'stop', [CMD_TRIM]: 'trim' };

/** Colour changes, stops and trims in sewing order. */
export function simEvents(d: DecodedStitches): SimEvent[] {
  const out: SimEvent[] = [];
  for (const e of eventsBetween(d, 0, undefined)) {
    const kind = EVENT_KIND[e.kind];
    if (kind) out.push({ kind, index: e.index });
  }
  return out;
}

/** First pause-worthy event (colour change or stop) with from <= index < to. */
export function nextPause(events: SimEvent[], from: number, to: number): SimEvent | null {
  for (const e of events) {
    if (e.index >= to) break;
    if (e.index >= from && e.kind !== 'trim') return e;
  }
  return null;
}

export interface ObjectRange {
  id: string;
  /** First command of the object in the planned stream. */
  start: number;
}

/**
 * Where each object starts in the planned stream: the first command at its first stitch
 * position, searched forward from the previous object's start (the planner adds jumps, trims
 * and lock stitches between objects). `objects` are in list order with their first stitch; an
 * object the planner sews earlier (colour grouping, defaults 6) is found before the cursor. Sorted
 * by start.
 */
export function objectRanges(d: DecodedStitches, objects: { id: string; first: Point | null }[], tolerance = 0.06): ObjectRange[] {
  const out: ObjectRange[] = [];
  const taken = new Set<number>();
  let cursor = 0;
  const scan = (p: Point, from: number, to: number): number => {
    for (let i = from; i < to; i++) {
      if (d.kind[i] !== CMD_STITCH || taken.has(i)) continue;
      if (Math.abs(d.x[i] - p.x) <= tolerance && Math.abs(d.y[i] - p.y) <= tolerance) return i;
    }
    return -1;
  };
  for (const o of objects) {
    if (!o.first) continue;
    let found = scan(o.first, cursor, d.count);
    if (found < 0) found = scan(o.first, 0, cursor);
    if (found < 0) continue;
    out.push({ id: o.id, start: found });
    taken.add(found);
    if (found >= cursor) cursor = found + 1;
  }
  return out.sort((a, b) => a.start - b.start);
}

/** The object being sewn at `progress` (last object starting at or before it; before the first one, the first). */
export function objectAt(ranges: ObjectRange[], progress: number): ObjectRange | null {
  let cur: ObjectRange | null = ranges[0] ?? null;
  for (const r of ranges) {
    if (r.start <= Math.floor(progress)) cur = r;
    else break;
  }
  return cur;
}

/** Needle position at a fractional progress (moving along the current stitch / jump). */
export function needleAt(d: DecodedStitches, progress: number): Point | null {
  const n = needleState(d, progress);
  return n ? { x: n.x, y: n.y } : null;
}

/** "m:ss" or "h:mm:ss". */
export function clockText(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const two = (v: number) => String(v).padStart(2, '0');
  return h > 0 ? `${h}:${two(m)}:${two(sec)}` : `${m}:${two(sec)}`;
}
