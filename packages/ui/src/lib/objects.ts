// Helpers for working with design objects (pure, no engine calls).

import {
  defaultStitch,
  newId,
  newObject,
  type Affine,
  type Design,
  type KObject,
  type ObjectId,
  type Path,
  type Shape,
  type StitchKind,
  type StitchKindName,
} from '@kasnak/engine-api';
import { isClosedPath } from './bezier';
import { hexDistance } from './color';
import { IDENTITY_AFFINE, isIdentity, multiply, translation } from './geometry';

export function deepClone<T>(v: T): T {
  return structuredClone(v);
}

/** Object with `m` applied after its current transform (world-space edit). */
export function withWorldTransform(obj: KObject, m: Affine): KObject {
  const t = multiply(m, obj.transform ?? IDENTITY_AFFINE);
  const out: KObject = { ...obj, transform: t };
  if (isIdentity(t)) delete out.transform;
  // Pinned entry/exit points are design coordinates: move them along.
  if (obj.entry) out.entry = applyPt(m, obj.entry);
  if (obj.exit) out.exit = applyPt(m, obj.exit);
  // ui-decor (K5, SM-03): pinned machine functions are design coordinates too
  if (obj.pins?.length) out.pins = obj.pins.map((p) => ({ ...p, at: applyPt(m, p.at) }));
  return out;
}

function applyPt(m: Affine, p: { x: number; y: number }) {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

export function isClosedShape(shape: Shape): boolean {
  switch (shape.type) {
    case 'path':
      return isClosedPath(shape.path);
    case 'column':
    case 'text':
      return true;
    default:
      return false;
  }
}

/** Default stitch type for a freshly drawn path: closed → fill, open → run. */
export function defaultStitchForPath(path: Path): StitchKind {
  return defaultStitch(isClosedPath(path) ? 'fill' : 'run');
}

export function makePathObject(path: Path, thread: number, name: string, stitch?: StitchKind): KObject {
  return newObject({ type: 'path', path }, stitch ?? defaultStitchForPath(path), thread, name);
}

/** Stitch types offered for an object, given the edition's features. */
export function availableStitchKinds(obj: KObject, advanced: boolean): StitchKindName[] {
  const s = obj.shape;
  if (s.type === 'stitches') return ['imported'];
  if (s.type === 'text') return [];
  if (s.type === 'points') return ['manual'];
  // ui-decor (K5): motif column (FS-11) and motif run around a column (OS-09)
  if (s.type === 'column') return advanced ? ['satin', 'motif_fill', 'motif_run'] : ['satin'];
  const closed = isClosedPath(s.path);
  const kinds: StitchKindName[] = closed ? ['fill', 'satin', 'run'] : ['run', 'satin'];
  if (advanced && closed) kinds.push('contour', 'applique');
  // ui-panels (K2): stipple, cross-stitch and open fills (FS-12 / 13 / 14)
  if (advanced && closed) kinds.push('stipple', 'cross', 'open_fill');
  // ui-decor (K5): motif runs on any line (OS-09), motif fills of closed shapes (FS-10)
  if (advanced) kinds.push('motif_run');
  if (advanced && closed) kinds.push('motif_fill');
  // FS-20: tartan (woven stripes of several threads)
  if (advanced && closed) kinds.push('tartan');
  // MA-12: ripple (open rows following the outline)
  if (advanced && closed) kinds.push('ripple');
  return kinds;
}

/** Switch stitch type, keeping the old parameters when the type does not change. */
export function switchStitch(obj: KObject, kind: StitchKindName): KObject {
  if (obj.stitch.type === kind) return obj;
  return { ...obj, stitch: defaultStitch(kind) };
}

/** Copies of objects with fresh ids, optionally offset (mm). */
export function cloneObjects(objs: KObject[], dx = 0, dy = 0): KObject[] {
  return objs.map((o) => {
    const c = deepClone(o);
    c.id = newId();
    return dx || dy ? withWorldTransform(c, translation(dx, dy)) : c;
  });
}

export function objectById(design: Design | null, id: ObjectId): KObject | undefined {
  return design?.objects.find((o) => o.id === id);
}

export function indexOfObject(design: Design, id: ObjectId): number {
  return design.objects.findIndex((o) => o.id === id);
}

/** Group consecutive objects with the same thread (the "color film" blocks). */
export function colorBlocks(objects: KObject[]): { thread: number; objects: KObject[]; start: number }[] {
  const blocks: { thread: number; objects: KObject[]; start: number }[] = [];
  objects.forEach((o, i) => {
    const last = blocks[blocks.length - 1];
    if (last && last.thread === o.thread) last.objects.push(o);
    else blocks.push({ thread: o.thread, objects: [o], start: i });
  });
  return blocks;
}

/** New order of ids after moving `moving` so they sit before index `target` of the old order. */
export function reorderIds(ids: ObjectId[], moving: ObjectId[], target: number): ObjectId[] {
  const set = new Set(moving);
  const before = ids.slice(0, target).filter((id) => !set.has(id));
  const after = ids.slice(target).filter((id) => !set.has(id));
  const moved = ids.filter((id) => set.has(id));
  return [...before, ...moved, ...after];
}

/** Next free numbered name, e.g. "Rectangle 3". */
export function nextName(design: Design | null, base: string): string {
  const names = new Set(design?.objects.map((o) => o.name) ?? []);
  for (let i = 1; i < 10000; i++) {
    const n = `${base} ${i}`;
    if (!names.has(n)) return n;
  }
  return base;
}

/**
 * Remove palette entry `index`: objects using it move to `replacement` (an index in the old
 * palette); later indices shift down. Returns the commands in a safe order (objects first, so
 * every intermediate state has valid thread indices).
 */
/** Every palette slot an object sews: its thread, tartan stripes and satin lanes (FS-20, OS-15). */
export function objectThreads(o: KObject): number[] {
  const s = o.stitch;
  const extra = s.type === 'tartan' ? s.sett.map((x) => x.thread) : s.type === 'satin' ? (s.lanes ?? []).map((l) => l.thread) : [];
  return [o.thread, ...extra];
}

/** The object with every palette slot (see `objectThreads`) mapped by `f`. */
export function mapThreads(o: KObject, f: (t: number) => number): KObject {
  const s = o.stitch;
  if (s.type === 'tartan') return { ...o, thread: f(o.thread), stitch: { ...s, sett: s.sett.map((x) => ({ ...x, thread: f(x.thread) })) } };
  if (s.type === 'satin' && s.lanes?.length) return { ...o, thread: f(o.thread), stitch: { ...s, lanes: s.lanes.map((l) => ({ ...l, thread: f(l.thread) })) } };
  return { ...o, thread: f(o.thread) };
}

export function removeThreadPlan(design: Design, index: number, replacement: number) {
  const remap = (t: number) => {
    const v = t === index ? replacement : t;
    return v > index ? v - 1 : v;
  };
  const updates = design.objects.filter((o) => objectThreads(o).some((t) => remap(t) !== t)).map((o) => mapThreads(o, remap));
  const palette = design.palette.filter((_, i) => i !== index);
  return { updates, palette };
}

/**
 * Is the object's path sewn along its centre line? Open paths always are; a closed path is when
 * it is a satin border (`centre_line`). Only then does `SatinParams.width` apply.
 */
export function isCentreLine(obj: KObject): boolean {
  if (obj.shape.type !== 'path') return false;
  if (!isClosedPath(obj.shape.path)) return true;
  return obj.stitch.type === 'satin' && obj.stitch.centre_line;
}

/** Can "Add satin border" be used on this object (a closed path that is not a border itself)? */
export function canAddBorder(obj: KObject): boolean {
  if (obj.shape.type !== 'path' || !isClosedPath(obj.shape.path)) return false;
  return !(obj.stitch.type === 'satin' && obj.stitch.centre_line);
}

/**
 * Can "Add hole" be used on this object: an unlocked closed path sewn as an area (fill, satin
 * filling the shape, contour or appliqué)? Holes become extra subpaths (even-odd).
 */
export function canAddHole(obj: KObject): boolean {
  if (obj.locked || obj.shape.type !== 'path' || !isClosedPath(obj.shape.path)) return false;
  switch (obj.stitch.type) {
    case 'fill':
    case 'contour':
    case 'applique':
      return true;
    case 'satin':
      return !obj.stitch.centre_line;
    default:
      return false;
  }
}

/** Largest size change of a stitch-only (imported) object, e.g. 0.85 = +85 %; null otherwise. */
export function importedScaleChange(obj: KObject): number | null {
  if (obj.shape.type !== 'stitches') return null;
  const m = obj.transform;
  if (!m) return 0;
  const sx = Math.hypot(m[0], m[1]);
  const sy = Math.hypot(m[2], m[3]);
  return Math.max(Math.abs(sx - 1), Math.abs(sy - 1));
}

/** PLAN §9.3: scaling stitch-only designs by more than ±10 % lowers stitch quality. */
export const IMPORTED_SCALE_LIMIT = 0.1;

/**
 * Thread for an added border: the next palette colour that stands out from both the shape's
 * thread and the fabric (CIEDE2000), else the shape's own thread.
 */
export function borderThread(palette: { color: string }[], thread: number, fabric: string): number {
  const own = palette[thread]?.color ?? '#000000';
  for (let k = 1; k < palette.length; k++) {
    const i = (thread + k) % palette.length;
    const c = palette[i].color;
    if (hexDistance(c, own) >= 15 && hexDistance(c, fabric) >= 20) return i;
  }
  return thread;
}

// ----- stitch angle (fill, satin, text) ------------------------------------------------------------
// Fill: always a fixed angle. Satin and text: `null` = automatic (stitches turn with the shape /
// each glyph), a number = fixed angle in degrees (0 = horizontal, clockwise positive on screen).

export type AngleKind = 'fill' | 'satin' | 'text';

/** Which angle the object has (text objects: their TextSpec angle), or null when none (run, contour…). */
export function angleKind(obj: KObject): AngleKind | null {
  if (obj.shape.type === 'text') return 'text';
  if (obj.stitch.type === 'fill') return 'fill';
  // ui-panels (K2): open fills have a fixed row angle like fills
  if (obj.stitch.type === 'open_fill') return 'fill';
  if (obj.stitch.type === 'tartan') return 'fill'; // FS-20: warp row angle
  if (obj.stitch.type === 'satin') return 'satin';
  return null;
}

/** The object's stitch angle: a number (fixed), null (automatic) or undefined (no angle). */
export function objectAngle(obj: KObject): number | null | undefined {
  if (obj.shape.type === 'text') return obj.shape.angle_deg ?? null;
  if (obj.stitch.type === 'fill') return obj.stitch.angle_deg;
  if (obj.stitch.type === 'open_fill') return obj.stitch.angle_deg; // ui-panels (K2)
  if (obj.stitch.type === 'tartan') return obj.stitch.angle_deg;
  if (obj.stitch.type === 'satin') return obj.stitch.angle_deg ?? null;
  return undefined;
}

/** Normalise an angle to [0, 180): stitch rows and columns are symmetric. */
export function normalizeStitchAngle(deg: number): number {
  const a = ((deg % 180) + 180) % 180;
  return Math.round(a * 10) / 10;
}

/** Object with the given stitch angle (null = automatic; fills have no automatic mode). */
export function withAngle(obj: KObject, angle: number | null): KObject {
  const a = angle === null ? null : normalizeStitchAngle(angle);
  if (obj.shape.type === 'text') return { ...obj, shape: { ...obj.shape, angle_deg: a } };
  if (obj.stitch.type === 'fill') return a === null ? obj : { ...obj, stitch: { ...obj.stitch, angle_deg: a } };
  if (obj.stitch.type === 'open_fill') return a === null ? obj : { ...obj, stitch: { ...obj.stitch, angle_deg: a } }; // ui-panels (K2)
  if (obj.stitch.type === 'tartan') return a === null ? obj : { ...obj, stitch: { ...obj.stitch, angle_deg: a } };
  if (obj.stitch.type === 'satin') return { ...obj, stitch: { ...obj.stitch, angle_deg: a } };
  return obj;
}
