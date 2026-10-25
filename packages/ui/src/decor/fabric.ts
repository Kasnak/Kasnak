// ui-decor (K5, AP-07): appliqué fabric in the stitch renderer. The renderer draws fabric pieces
// after the background and before every stitch (`setFabrics`, packages/renderer src/fabric.ts), so
// the live realistic view, the sewing simulation and the sew-out video show the sewn piece; with
// `fromCommand` the simulation lays the fabric down at the appliqué's placement stop.
//
//   pieces   – every visible, non-guide appliqué with a fabric: its outline rings from the engine
//              (`objectOutlines`: envelope and transform applied), the fabric colour, the decoded
//              photo once it has loaded (the colour until then), 40 mm tiles, and the command of
//              its first stop (else its first command) from the simulator's object ranges
//   cache    – per app: outlines per object (fetched again when the shape / transform / envelope
//              changes) and decoded photos per asset; a version number tells the canvas to push
//   canvas   – realistic view (or the simulator's realistic thread): `setFabrics(pieces)`; flat:
//              `setFabrics(null)`

import type { Design, KObject, ObjectId, Polyline } from '@kasnak/engine-api';
import type { FabricPiece } from '@kasnak/renderer';
import { CMD_STOP, type DecodedStitches } from '../lib/stitchBuffer';
import type { ObjectRange } from '../lib/sim';
import type { AppState } from '../store/store';
import type { Controller } from '../store/controller';
import type { StitchRenderer } from '../canvas/renderer';
import { fabricOf } from './applique';

/** Size of one tile of a fabric photo (mm), as in the engine's pictures. */
export const FABRIC_TILE_MM = 40;

/** Appliqués that show a fabric: visible, not guides, with a colour, photo or name. */
export function fabricObjects(design: Design | null | undefined): KObject[] {
  return (design?.objects ?? []).filter((o) => o.visible && !o.guide && o.stitch.type === 'applique' && !!fabricOf(o));
}

/** Closed outline rings as flat `x0, y0, x1, y1, …` arrays (≥ 3 points). */
export function ringsOf(lines: readonly Polyline[] | undefined): number[][] {
  const out: number[][] = [];
  for (const l of lines ?? []) {
    if (!l.closed || l.points.length < 3) continue;
    const r: number[] = [];
    for (const p of l.points) r.push(p.x, p.y);
    out.push(r);
  }
  return out;
}

/**
 * The command from which the simulation shows `id`'s fabric: its first stop (the placement stop),
 * else its first command; undefined without the object ranges of the planned stream.
 */
export function fabricFromCommand(id: ObjectId, starts: readonly ObjectRange[] | null | undefined, decoded: DecodedStitches | null | undefined): number | undefined {
  if (!starts?.length || !decoded) return undefined;
  const sorted = [...starts].sort((a, b) => a.start - b.start);
  const k = sorted.findIndex((r) => r.id === id);
  if (k < 0) return undefined;
  const start = sorted[k].start;
  const end = k + 1 < sorted.length ? sorted[k + 1].start : decoded.count;
  for (let i = start; i < end && i < decoded.count; i++) if (decoded.kind[i] === CMD_STOP) return i;
  return start;
}

export interface FabricInputs {
  design: Design | null;
  /** Engine outlines per object (design mm). */
  outlines: ReadonlyMap<ObjectId, readonly Polyline[]>;
  /** Decoded fabric photos per asset name. */
  images: ReadonlyMap<string, CanvasImageSource>;
  /** Planned stream and object ranges (simulation); without them the pieces always show. */
  decoded?: DecodedStitches | null;
  starts?: readonly ObjectRange[] | null;
}

/** The renderer's fabric pieces for a design. Objects whose outlines have not arrived are left out. */
export function buildFabricPieces(inp: FabricInputs): FabricPiece[] {
  const out: FabricPiece[] = [];
  for (const o of fabricObjects(inp.design)) {
    const rings = ringsOf(inp.outlines.get(o.id));
    if (!rings.length) continue;
    const f = fabricOf(o)!;
    const piece: FabricPiece = { rings, color: f.color ?? null, tileMm: FABRIC_TILE_MM };
    const img = f.image ? inp.images.get(f.image) : undefined;
    if (img) piece.image = img;
    const from = fabricFromCommand(o.id, inp.starts, inp.decoded);
    if (from !== undefined) piece.fromCommand = from;
    out.push(piece);
  }
  return out;
}

/** Is the stitch layer realistic now (the canvas' own rule: the simulator's realistic thread, else the view)? */
export function realisticNow(s: Pick<AppState, 'renderMode' | 'simulator'>, realisticRender: boolean): boolean {
  if (s.simulator.open && s.simulator.realistic && realisticRender) return true;
  return s.renderMode === 'realistic';
}

// ----- cache: engine outlines and decoded photos -----------------------------------------------------

interface FabricCache {
  outlines: Map<ObjectId, readonly Polyline[]>;
  /** What the outline was fetched for (shape, transform, envelope). */
  keys: Map<ObjectId, string>;
  images: Map<string, CanvasImageSource>;
  loading: Set<string>;
  version: number;
  listeners: Set<() => void>;
}

const caches = new WeakMap<Controller, FabricCache>();

function cacheOf(c: Controller): FabricCache {
  let k = caches.get(c);
  if (!k) {
    k = { outlines: new Map(), keys: new Map(), images: new Map(), loading: new Set(), version: 0, listeners: new Set() };
    caches.set(c, k);
  }
  return k;
}

function bump(k: FabricCache): void {
  k.version++;
  for (const l of [...k.listeners]) l();
}

const outlineKey = (o: KObject) => JSON.stringify([o.shape, o.transform ?? null, o.envelope ?? null]);

/** Decode a fabric photo: `createImageBitmap` where available, else an `<img>`; null on failure. */
export async function decodeFabricImage(bytes: Uint8Array): Promise<CanvasImageSource | null> {
  const blob = new Blob([bytes as BlobPart]);
  const g = globalThis as unknown as { createImageBitmap?: (b: Blob) => Promise<ImageBitmap> };
  if (typeof g.createImageBitmap === 'function') {
    try {
      return await g.createImageBitmap(blob);
    } catch {
      return null;
    }
  }
  if (typeof Image === 'undefined' || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') return null;
  const url = URL.createObjectURL(blob);
  try {
    return await new Promise<HTMLImageElement | null>((resolve) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = url;
    });
  } finally {
    // the decoded image keeps its pixels; the URL is no longer needed once loaded
    setTimeout(() => URL.revokeObjectURL(url), 0);
  }
}

/** Fetch what the pieces of the current design need (outlines, photos); listeners hear when it changes. */
export function refreshFabricCache(c: Controller): void {
  const k = cacheOf(c);
  const design = c.store.getState().design;
  const engine = c.engine;
  for (const o of fabricObjects(design)) {
    const key = outlineKey(o);
    if (k.keys.get(o.id) !== key) {
      k.keys.set(o.id, key);
      void engine
        .objectOutlines(o.id)
        .then((lines) => {
          if (k.keys.get(o.id) !== key) return; // changed again meanwhile
          k.outlines.set(o.id, lines);
          bump(k);
        })
        .catch(() => undefined);
    }
    const asset = fabricOf(o)?.image;
    const get = engine.getAsset;
    if (asset && get && !k.images.has(asset) && !k.loading.has(asset)) {
      k.loading.add(asset);
      void get
        .call(engine, asset)
        .then((bytes) => decodeFabricImage(bytes))
        .then((img) => {
          k.loading.delete(asset);
          if (img) {
            k.images.set(asset, img);
            bump(k);
          }
        })
        .catch(() => k.loading.delete(asset));
    }
  }
}

/** The fabric pieces of the current design (with the simulator's ranges when it has them). */
export function currentFabricPieces(c: Controller): FabricPiece[] {
  const s = c.store.getState();
  const k = cacheOf(c);
  const data = s.simObjectStarts.length ? c.simData() : null;
  return buildFabricPieces({ design: s.design, outlines: k.outlines, images: k.images, decoded: data?.decoded ?? null, starts: data ? s.simObjectStarts : null });
}

/**
 * Keep the renderer's fabric pieces current (CanvasView, marked "ui-decor (K5)"): realistic →
 * the pieces, flat → none. Returns the uninstaller.
 */
export function installRendererFabrics(c: Controller, r: Pick<StitchRenderer, 'setFabrics' | 'requestRender'>): () => void {
  const k = cacheOf(c);
  let last: string | null = null;
  const push = () => {
    const s = c.store.getState();
    const realistic = realisticNow(s, c.engine.features.realisticRender);
    const pieces = realistic ? currentFabricPieces(c) : null;
    // Unchanged pieces (an edit of another object, a new pattern with the same stops) are not
    // sent again, so the renderer keeps its fabric raster.
    const objs = realistic ? fabricObjects(s.design) : [];
    const sig = pieces && pieces.length ? `${k.version}|${pieces.map((p) => p.fromCommand ?? '-').join(',')}|${JSON.stringify(objs.map((o) => [o.id, fabricOf(o)]))}` : 'none';
    if (sig === last) return;
    last = sig;
    r.setFabrics(pieces && pieces.length ? pieces : null);
    r.requestRender();
  };
  k.listeners.add(push);
  refreshFabricCache(c);
  push();
  const unsub = c.store.subscribe((s, prev) => {
    if (s.design !== prev.design || s.activeTab !== prev.activeTab) refreshFabricCache(c);
    if (
      s.design !== prev.design ||
      s.renderMode !== prev.renderMode ||
      s.simulator.open !== prev.simulator.open ||
      s.simulator.realistic !== prev.simulator.realistic ||
      s.simObjectStarts !== prev.simObjectStarts ||
      s.pattern !== prev.pattern
    )
      push();
  });
  return () => {
    unsub();
    k.listeners.delete(push);
  };
}
