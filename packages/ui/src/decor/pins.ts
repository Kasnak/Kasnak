// ui-decor (K5): function pins and split at the needle (SM-03, SM-04; D-61). A pin is a machine
// function (trim, stop, tie-off) stored with a point of the object's stitching in design mm; the
// planner applies it after the object's needle drop nearest to it, so it survives regeneration.
// The simulator adds pins at the needle ("Insert trim here", "Stop here", "Tie off here") and splits
// the object being sewn there ("Split object here", `engine.splitObjectAt`). Pins are markers on the
// canvas: drag to move (live preview, one step), click + Delete to remove.

import type { FunctionPin, KObject, ObjectId, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { objectAt, needleAt } from '../lib/sim';
import type { Controller } from '../store/controller';

export type PinKind = FunctionPin['kind'];
export const PIN_KINDS: PinKind[] = ['trim', 'stop', 'tie_off'];

/** Pins closer than this (mm) to an existing one of the same kind replace it. */
const SAME_PLACE_MM = 0.05;

export function pinsOf(o: KObject | undefined): FunctionPin[] {
  return o?.pins ?? [];
}

/** `o` with pins `pins` (the field dropped when empty, so objects without pins stay unchanged). */
export function withPins(o: KObject, pins: FunctionPin[]): KObject {
  const out = { ...o };
  if (pins.length) out.pins = pins;
  else delete out.pins;
  return out;
}

/** Add a pin to object `id` at `at` (one undo step). */
export function addPin(c: Controller, id: ObjectId, at: Point, kind: PinKind): Promise<boolean> {
  return c.updateObjects(
    [id],
    (o) => {
      const pins = pinsOf(o).filter((p) => !(p.kind === kind && Math.hypot(p.at.x - at.x, p.at.y - at.y) < SAME_PLACE_MM));
      return withPins(o, [...pins, { at: { x: at.x, y: at.y }, kind }]);
    },
    cmdLabel(`decor.cmd.pin_${kind}`),
  );
}

export function movePin(c: Controller, id: ObjectId, index: number, at: Point): Promise<boolean> {
  return c.updateObjects([id], (o) => withPins(o, pinsOf(o).map((p, i) => (i === index ? { ...p, at: { x: at.x, y: at.y } } : p))), cmdLabel('decor.cmd.movePin'), { endPreview: true });
}

export function previewPin(c: Controller, id: ObjectId, index: number, at: Point): void {
  c.previewBuild((d) => c.buildUpdate(d, [id], (o) => withPins(o, pinsOf(o).map((p, i) => (i === index ? { ...p, at } : p))), ''));
}

export function removePin(c: Controller, id: ObjectId, index: number): Promise<boolean> {
  return c.updateObjects([id], (o) => withPins(o, pinsOf(o).filter((_, i) => i !== index)), cmdLabel('decor.cmd.removePin'));
}

export function removeAllPins(c: Controller, ids: ObjectId[]): Promise<boolean> {
  return c.updateObjects(ids, (o) => (o.pins?.length ? withPins(o, []) : o), cmdLabel('decor.cmd.removePins'));
}

/** Where the simulator's needle is and which object it is sewing (null before the first stitch). */
export function needleTarget(c: Controller): { id: ObjectId; at: Point } | null {
  const s = c.store.getState();
  if (!s.simulator.open) return null;
  const data = c.simData();
  if (!data || !data.decoded.count) return null;
  const at = needleAt(data.decoded, s.simulator.progress);
  const obj = objectAt(s.simObjectStarts, s.simulator.progress);
  if (!at || !obj) return null;
  const o = s.design?.objects.find((x) => x.id === obj.id);
  if (!o || o.locked) return null;
  return { id: o.id, at };
}

/** SM-03: a pin at the needle on the object being sewn. */
export async function pinAtNeedle(c: Controller, kind: PinKind): Promise<boolean> {
  const n = needleTarget(c);
  if (!n) {
    c.toast('info', c.t('decor.pin.noNeedle'));
    return false;
  }
  const progress = c.store.getState().simulator.progress;
  const ok = await addPin(c, n.id, n.at, kind);
  if (ok) {
    // keep the needle where it was (the stream grows by the new function)
    await c.settled();
    c.simSeek(progress);
    c.toast('success', c.t(`decor.pin.added_${kind}`));
  }
  return ok;
}

/** SM-04: split the object being sewn at the needle (engine). */
export async function splitAtNeedle(c: Controller): Promise<boolean> {
  const n = needleTarget(c);
  const fn = c.engine.splitObjectAt;
  if (!fn) return false;
  if (!n) {
    c.toast('info', c.t('decor.pin.noNeedle'));
    return false;
  }
  const o = c.store.getState().design?.objects.find((x) => x.id === n.id);
  if (o?.shape.type === 'text') {
    c.toast('info', c.t('decor.pin.splitText'));
    return false;
  }
  const progress = c.store.getState().simulator.progress;
  const ok = await c.applyEngineChange((e) => e.splitObjectAt!(n.id, n.at));
  if (ok) {
    await c.settled();
    c.simSeek(progress);
    c.toast('success', c.t('decor.pin.splitDone'));
  }
  return ok;
}

/** Remove the pin chosen on the canvas. */
export function selectedPinObject(c: Controller, pin: { id: ObjectId; index: number } | null): KObject | undefined {
  if (!pin) return undefined;
  return c.store.getState().design?.objects.find((o) => o.id === pin.id);
}
