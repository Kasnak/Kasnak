// ui-decor (K5): appliqué batching and fabric (AP-06, AP-07; D-60). "Batch appliqués" asks the engine
// to cut the lower pieces where later ones cover them and to sew all placements, one stop, all
// tack-downs, one stop and the covers (`engine.batchApplique`, one undo step). The fabric of a
// piece (colour, photo / print as a design asset, name) is data for previews and reports: the
// canvas shows it under the stitches in the realistic view (decor/AppliqueFabricLayer.tsx).

import type { AppliqueFabric, KObject, ObjectId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { isClosedPath } from '../lib/bezier';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';

export const FABRIC_SWATCHES = ['#f4f1ea', '#d9c7a7', '#c8102e', '#1d4e89', '#2a9d8f', '#f2c14e', '#6d597a', '#26282c'];
/** Largest fabric photo (bytes). */
export const MAX_FABRIC_IMAGE = 8 * 1024 * 1024;

export function isApplique(o: KObject | undefined): boolean {
  return !!o && o.stitch.type === 'applique';
}

/** Appliqués the engine can batch: closed paths, unlocked. */
export function batchable(objs: KObject[]): KObject[] {
  return objs.filter((o) => o.stitch.type === 'applique' && !o.locked && o.shape.type === 'path' && isClosedPath(o.shape.path));
}

export function canBatch(c: Controller, objs: KObject[]): boolean {
  return typeof c.engine.batchApplique === 'function' && batchable(objs).length >= 2;
}

/** AP-06: batch the selected appliqués (one undo step). */
export async function batchAppliques(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const objs = batchable((s.design?.objects ?? []).filter((o) => s.selection.includes(o.id)));
  if (objs.length < 2 || !c.engine.batchApplique) {
    c.toast('info', c.t('decor.applique.batchHow'));
    return false;
  }
  const ok = await c.applyEngineChange((e) => e.batchApplique!(objs.map((o) => o.id)));
  if (ok) c.toast('success', c.t('decor.applique.batched', { count: objs.length }));
  return ok;
}

export function fabricOf(o: KObject): AppliqueFabric | null {
  return o.stitch.type === 'applique' ? (o.stitch.fabric ?? null) : null;
}

/** `o` with fabric `f` (null removes it). */
export function withFabric(o: KObject, f: AppliqueFabric | null): KObject {
  if (o.stitch.type !== 'applique') return o;
  const stitch = { ...o.stitch };
  if (f && (f.color || f.image || f.name.trim())) stitch.fabric = f;
  else delete stitch.fabric;
  return { ...o, stitch };
}

export function setFabric(c: Controller, ids: ObjectId[], patch: Partial<AppliqueFabric> | null): Promise<boolean> {
  return c.updateObjects(
    ids,
    (o) => {
      if (o.stitch.type !== 'applique') return o;
      if (!patch) return withFabric(o, null);
      const cur = fabricOf(o) ?? { color: null, image: null, name: '' };
      return withFabric(o, { ...cur, ...patch });
    },
    cmdLabel('decor.cmd.fabric'),
  );
}

/** AP-07: choose a fabric photo / print (stored in the design as an asset). */
export async function pickFabricImage(c: Controller, ids: ObjectId[]): Promise<boolean> {
  const put = c.engine.putAsset;
  if (!put) return false;
  const f = await c.root.host.openFile({ title: c.t('decor.applique.photo'), filters: [{ name: c.t('files.images'), extensions: ['png', 'jpg', 'jpeg', 'webp'] }] }).catch(() => null);
  if (!f) return false;
  if (f.bytes.length > MAX_FABRIC_IMAGE) {
    c.toast('error', c.t('decor.applique.photoTooBig'));
    return false;
  }
  try {
    const asset = await c.run(() => put.call(c.engine, f.bytes, f.name));
    const name = f.name.replace(/\.[^.]+$/, '').slice(0, 60);
    return await c.updateObjects(
      ids,
      (o) => {
        if (o.stitch.type !== 'applique') return o;
        const cur = fabricOf(o) ?? { color: null, image: null, name: '' };
        return withFabric(o, { ...cur, image: asset, name: cur.name || name });
      },
      cmdLabel('decor.cmd.fabric'),
    );
  } catch (e) {
    c.toast('error', c.t('decor.applique.photoFailed', { message: errorMessage(e) }));
    return false;
  }
}

const urls = new WeakMap<object, Map<string, Promise<string | null>>>();

/** Blob URL of a fabric photo (cached per engine and asset). */
export function fabricImageUrl(c: Controller, asset: string): Promise<string | null> {
  const get = c.engine.getAsset;
  if (!get || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') return Promise.resolve(null);
  let m = urls.get(c.engine);
  if (!m) urls.set(c.engine, (m = new Map()));
  let p = m.get(asset);
  if (!p) {
    p = get
      .call(c.engine, asset)
      .then((bytes) => URL.createObjectURL(new Blob([bytes as BlobPart])))
      .catch(() => null);
    m.set(asset, p);
  }
  return p;
}
