// Align / distribute (pure planning + controller glue).

import type { ObjectId, Rect } from '@kasnak/engine-api';
import { translation, unionRects } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import type { Controller } from '../store/controller';
import { currentHoop } from '../store/store';
import { cmdLabel } from './labels';

export type AlignKind = 'left' | 'hcenter' | 'right' | 'top' | 'vcenter' | 'bottom';

/** Per-object offsets that align `rects` to `target`. */
export function planAlign(rects: Record<ObjectId, Rect>, target: Rect, kind: AlignKind): Record<ObjectId, [number, number]> {
  const out: Record<ObjectId, [number, number]> = {};
  for (const [id, r] of Object.entries(rects)) {
    let dx = 0;
    let dy = 0;
    switch (kind) {
      case 'left':
        dx = target.min.x - r.min.x;
        break;
      case 'right':
        dx = target.max.x - r.max.x;
        break;
      case 'hcenter':
        dx = (target.min.x + target.max.x) / 2 - (r.min.x + r.max.x) / 2;
        break;
      case 'top':
        dy = target.min.y - r.min.y;
        break;
      case 'bottom':
        dy = target.max.y - r.max.y;
        break;
      case 'vcenter':
        dy = (target.min.y + target.max.y) / 2 - (r.min.y + r.max.y) / 2;
        break;
    }
    out[id] = [dx, dy];
  }
  return out;
}

/** Offsets that space the objects' centres evenly along an axis (outermost stay put). */
export function planDistribute(rects: Record<ObjectId, Rect>, axis: 'x' | 'y'): Record<ObjectId, [number, number]> {
  const items = Object.entries(rects).map(([id, r]) => ({ id, c: axis === 'x' ? (r.min.x + r.max.x) / 2 : (r.min.y + r.max.y) / 2 }));
  items.sort((a, b) => a.c - b.c);
  const out: Record<ObjectId, [number, number]> = {};
  if (items.length < 3) return out;
  const first = items[0].c;
  const step = (items[items.length - 1].c - first) / (items.length - 1);
  items.forEach((it, i) => {
    const d = first + step * i - it.c;
    out[it.id] = axis === 'x' ? [d, 0] : [0, d];
  });
  return out;
}

function applyOffsets(c: Controller, offsets: Record<ObjectId, [number, number]>, label: string) {
  const ids = Object.keys(offsets).filter((id) => Math.abs(offsets[id][0]) > 1e-6 || Math.abs(offsets[id][1]) > 1e-6);
  if (!ids.length) return;
  void c.updateObjects(ids, (o) => withWorldTransform(o, translation(offsets[o.id][0], offsets[o.id][1])), label);
}

function selectedRects(c: Controller): Record<ObjectId, Rect> {
  const s = c.store.getState();
  const locked = new Set(s.design?.objects.filter((o) => o.locked).map((o) => o.id));
  const rects: Record<ObjectId, Rect> = {};
  for (const id of s.selection) if (s.bounds[id] && !locked.has(id)) rects[id] = s.bounds[id];
  return rects;
}

/** Align the selection: several objects → to their common box; one object → to the hoop. */
export function alignSelection(c: Controller, kind: AlignKind): void {
  const rects = selectedRects(c);
  const ids = Object.keys(rects);
  if (!ids.length) return;
  let target: Rect | null;
  if (ids.length === 1) {
    const hoop = currentHoop(c.store.getState());
    target = hoop ? { min: { x: -hoop.width / 2, y: -hoop.height / 2 }, max: { x: hoop.width / 2, y: hoop.height / 2 } } : null;
  } else target = unionRects(Object.values(rects));
  if (!target) return;
  applyOffsets(c, planAlign(rects, target, kind), cmdLabel('cmd.align'));
}

export function distributeSelection(c: Controller, axis: 'x' | 'y'): void {
  applyOffsets(c, planDistribute(selectedRects(c), axis), cmdLabel('cmd.distribute'));
}
