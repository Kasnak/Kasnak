// ui-hooping (K5): hooping layouts (HO-07 auto layout, HO-11 repeats). Pure functions.
//
// Auto layout covers the design's box with a grid of hoop fields that overlap by `overlap` mm
// (room for the engine's split line, the split objects' overlap and the registration marks),
// spreads the grid evenly over the box, drops cells with no stitches, and tries the hoop at 0° and
// 90° (and, for oval hoops, a few inscribed rectangles) — the layout with the fewest hoopings wins
// (ties: no rotation, then the larger overlap). Hoopings are numbered row by row from the top left.

import { newId, type Hoop, type Hooping, type Point, type Rect } from '@kasnak/engine-api';

/** Extra field overlap (mm) on top of the split overlap: room for the split line and the marks. */
export const SPLIT_ROOM_MM = 10;
/** Kept free inside the field edge (mm): the presser foot and the frame. */
export const FIELD_MARGIN_MM = 1;

/** Stitch positions (design mm) the layout has to cover. */
export interface PointSet {
  x: ArrayLike<number>;
  y: ArrayLike<number>;
  count: number;
}

export interface AutoLayoutInput {
  /** Box of the design (design mm). */
  box: Rect;
  /** Stitch positions: grid cells without any are dropped. Omitted = keep every cell. */
  points?: PointSet | null;
  hoop: Hoop;
  /** Field overlap between neighbouring hoopings (mm). */
  overlap: number;
  margin?: number;
  /** Rotations to try (default 0 and 90). */
  rotations?: number[];
}

export interface LayoutCell {
  center: Point;
  rotation_deg: number;
}

export interface AutoLayoutResult {
  cells: LayoutCell[];
  rotation: number;
  cols: number;
  rows: number;
  /** Field overlap actually used between neighbours (mm), per axis. */
  overlapX: number;
  overlapY: number;
}

/** Usable rectangles of a hoop's field (local mm): the field itself, or rectangles inside an oval. */
export function usableTiles(hoop: Hoop, box: { w: number; h: number }, margin = FIELD_MARGIN_MM): { w: number; h: number }[] {
  const a = Math.max(0.5, hoop.width / 2 - margin);
  const b = Math.max(0.5, hoop.height / 2 - margin);
  if (hoop.shape !== 'oval') return [{ w: 2 * a, h: 2 * b }];
  const out: { w: number; h: number }[] = [];
  const add = (t: number) => {
    const w = 2 * a * Math.cos(t);
    const h = 2 * b * Math.sin(t);
    if (w > 1 && h > 1 && !out.some((o) => Math.abs(o.w - w) < 0.01 && Math.abs(o.h - h) < 0.01)) out.push({ w, h });
  };
  add(Math.PI / 4);
  // A strip that fits across the oval: the widest rectangle as tall as the design (and the reverse).
  for (const dim of [box.h, box.w]) {
    if (dim > 0 && dim < 2 * b) add(Math.asin(Math.min(1, (dim + 0.01) / (2 * b))));
    if (dim > 0 && dim < 2 * a) add(Math.acos(Math.min(1, (dim + 0.01) / (2 * a))));
  }
  return out;
}

/** Number of tiles of size `tile` with overlap `ov` covering `len`, and their centre spacing. */
export function gridAxis(len: number, tile: number, ov: number): { n: number; step: number } {
  if (len <= tile + 1e-9) return { n: 1, step: 0 };
  const o = Math.min(ov, tile * 0.75);
  const n = Math.ceil((len - o) / (tile - o) - 1e-9);
  return { n, step: (len - tile) / (n - 1) };
}

/**
 * The fewest hoopings covering the design (see the module comment). Cells are row-major from the
 * top left; each cell is a hoop centre and rotation.
 */
export function autoLayout(input: AutoLayoutInput): AutoLayoutResult {
  const { box, hoop } = input;
  const bw = Math.max(0, box.max.x - box.min.x);
  const bh = Math.max(0, box.max.y - box.min.y);
  const rotations = input.rotations ?? [0, 90];
  let best: (AutoLayoutResult & { score: number }) | null = null;
  for (const rot of rotations) {
    const turned = Math.abs(rot % 180) === 90;
    for (const t of usableTiles(hoop, turned ? { w: bh, h: bw } : { w: bw, h: bh }, input.margin)) {
      const tw = turned ? t.h : t.w;
      const th = turned ? t.w : t.h;
      const gx = gridAxis(bw, tw, input.overlap);
      const gy = gridAxis(bh, th, input.overlap);
      const x0 = gx.n === 1 ? (box.min.x + box.max.x) / 2 : box.min.x + tw / 2;
      const y0 = gy.n === 1 ? (box.min.y + box.max.y) / 2 : box.min.y + th / 2;
      const used = markCells(input.points ?? null, gx.n, gy.n, x0, y0, gx.step, gy.step, tw, th);
      const cells: LayoutCell[] = [];
      for (let r = 0; r < gy.n; r++)
        for (let k = 0; k < gx.n; k++) if (!used || used[r * gx.n + k]) cells.push({ center: { x: x0 + k * gx.step, y: y0 + r * gy.step }, rotation_deg: rot });
      if (!cells.length) cells.push({ center: { x: (box.min.x + box.max.x) / 2, y: (box.min.y + box.max.y) / 2 }, rotation_deg: rot });
      const overlapX = gx.n > 1 ? tw - gx.step : tw - bw;
      const overlapY = gy.n > 1 ? th - gy.step : th - bh;
      // fewest hoopings, then no rotation, then the most slack
      const score = cells.length * 1e6 + (rot === 0 ? 0 : 1e5) - Math.min(overlapX, overlapY);
      if (!best || score < best.score) best = { cells, rotation: rot, cols: gx.n, rows: gy.n, overlapX, overlapY, score };
    }
  }
  const { score: _score, ...result } = best!;
  void _score;
  return result;
}

/** Which grid cells hold at least one point (null = no points given: keep all). */
function markCells(points: PointSet | null, nx: number, ny: number, x0: number, y0: number, sx: number, sy: number, tw: number, th: number): Uint8Array | null {
  if (!points || points.count === 0) return null;
  const used = new Uint8Array(nx * ny);
  const range = (v: number, v0: number, step: number, n: number, half: number): [number, number] => {
    if (n === 1) return Math.abs(v - v0) <= half + 1e-6 ? [0, 0] : [1, 0];
    const lo = Math.max(0, Math.ceil((v - half - v0) / step - 1e-9));
    const hi = Math.min(n - 1, Math.floor((v + half - v0) / step + 1e-9));
    return [lo, hi];
  };
  for (let i = 0; i < points.count; i++) {
    const [c0, c1] = range(points.x[i], x0, sx, nx, tw / 2);
    if (c0 > c1) continue;
    const [r0, r1] = range(points.y[i], y0, sy, ny, th / 2);
    for (let r = r0; r <= r1; r++) for (let k = c0; k <= c1; k++) used[r * nx + k] = 1;
  }
  return used;
}

/** Hoopings from layout cells (new ids, a copy of the hoop each, automatic names). */
export function hoopingsFromCells(cells: LayoutCell[], hoop: Hoop): Hooping[] {
  return cells.map((cell) => ({ id: newId(), name: '', hoop: { ...hoop }, center: { ...cell.center }, rotation_deg: cell.rotation_deg }));
}

/** Field overlap used by layouts for a split overlap of `splitOverlap` mm. */
export function layoutOverlap(splitOverlap: number): number {
  return Math.max(0, splitOverlap) + SPLIT_ROOM_MM;
}

/**
 * Where a new hooping goes: the design centre for the first one, else next to the last one along
 * its width (field overlap `overlap`), keeping its rotation.
 */
export function nextPlacement(existing: Hooping[], hoop: Hoop, designBox: Rect | null, overlap: number): LayoutCell {
  const last = existing[existing.length - 1];
  if (!last) {
    const c = designBox ? { x: (designBox.min.x + designBox.max.x) / 2, y: (designBox.min.y + designBox.max.y) / 2 } : { x: 0, y: 0 };
    return { center: c, rotation_deg: 0 };
  }
  const r = (last.rotation_deg * Math.PI) / 180;
  const d = Math.max(10, (last.hoop.width + hoop.width) / 2 - overlap);
  return { center: { x: last.center.x + Math.cos(r) * d, y: last.center.y + Math.sin(r) * d }, rotation_deg: last.rotation_deg };
}

export type RepeatDirection = 'right' | 'down' | 'left' | 'up';

export interface RepeatParams {
  count: number;
  direction: RepeatDirection;
  /** Distance between hoop centres (mm). */
  step: number;
}

export const REPEAT_MIN = 2;
export const REPEAT_MAX = 30;

export function repeatVector(direction: RepeatDirection, step: number): Point {
  switch (direction) {
    case 'right':
      return { x: step, y: 0 };
    case 'left':
      return { x: -step, y: 0 };
    case 'down':
      return { x: 0, y: step };
    case 'up':
      return { x: 0, y: -step };
  }
}

/** The step that makes neighbouring fields overlap by `overlap` mm along `direction` (HO-11). */
export function defaultRepeatStep(base: Pick<Hooping, 'hoop' | 'rotation_deg'>, direction: RepeatDirection, overlap: number): number {
  const turned = Math.abs(Math.round(base.rotation_deg / 90)) % 2 === 1;
  const along = direction === 'right' || direction === 'left' ? (turned ? base.hoop.height : base.hoop.width) : turned ? base.hoop.width : base.hoop.height;
  return Math.max(10, Math.round((along - overlap) * 10) / 10);
}

/**
 * Repeat layout (HO-11): `count` hoopings of the same hoop, the first at `base`, each next one
 * shifted by the step along the direction (continuous borders). The first keeps `base`'s id.
 */
export function repeatLayout(base: Hooping, p: RepeatParams): Hooping[] {
  const n = Math.max(REPEAT_MIN, Math.min(REPEAT_MAX, Math.round(p.count)));
  const v = repeatVector(p.direction, p.step);
  const out: Hooping[] = [];
  for (let i = 0; i < n; i++) {
    out.push({
      id: i === 0 ? base.id : newId(),
      name: i === 0 ? base.name : '',
      hoop: { ...base.hoop },
      center: { x: base.center.x + v.x * i, y: base.center.y + v.y * i },
      rotation_deg: base.rotation_deg,
    });
  }
  return out;
}
