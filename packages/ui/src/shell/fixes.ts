// One-click fixes for validation warnings (CV-22). Each warning code maps to existing actions:
// pick a hoop that fits, shrink or centre the design in the hoop, auto-sequence, remove tiny or
// empty objects, change a too-wide satin to fill, reset a resized stitch-only object, remove a
// missing tracing image, or select the object and show it. Every fix is one undo step.

import type { KObject, ObjectId, Rect, Warning } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { currentHoop, currentMachine, pickHoop } from '../store/store';
import { cmdLabel } from '../app/labels';
import { composeLinear, decomposeAffine, invert, multiply, rectCenter, scaling, translation, unionRects } from '../lib/geometry';
import { switchStitch, withWorldTransform } from '../lib/objects';
import { fitScaleFor, rectInField } from './hoop';
import { laceFixes } from '../decor/laceFixes'; // ui-decor (K5)

export interface Fix {
  /** Stable id (tests, keys). */
  id: string;
  /** i18n key of the button text. */
  label: string;
  /** i18n key of a one-line explanation (tooltip). */
  hint?: string;
  run(): void | Promise<unknown>;
}

const designRect = (c: Controller): Rect | null => unionRects(Object.values(c.store.getState().bounds));

/** Ids of the objects flagged with `code`. */
export function flaggedIds(warnings: readonly Warning[], code: string): ObjectId[] {
  return [...new Set(warnings.filter((w) => w.code === code && w.object).map((w) => w.object as ObjectId))];
}

/** Move (and if needed shrink) the whole design so it sits centred inside the hoop. One undo step. */
export function fitDesignToHoop(c: Controller, shrink: boolean): Promise<boolean> {
  const s = c.store.getState();
  const hoop = currentHoop(s);
  const r = designRect(c);
  if (!hoop || !r || !s.design) return Promise.resolve(false);
  const ctr = rectCenter(r);
  const k = shrink ? fitScaleFor(hoop, r.max.x - r.min.x, r.max.y - r.min.y, 1) : 1;
  // Scale around the design centre, then move that centre onto the hoop centre.
  const m = multiply(translation(-ctr.x, -ctr.y), scaling(k, k, ctr));
  const ids = s.design.objects.filter((o) => !o.locked).map((o) => o.id);
  return c.updateObjects(ids, (o) => withWorldTransform(o, m), cmdLabel(shrink && k < 1 ? 'shell.cmd.fitHoop' : 'shell.cmd.centreHoop'));
}

/** A stitch-only object back at 100 % (rotation kept, centre kept). */
export function unscaled(o: KObject, bounds: Rect | undefined): KObject {
  const m = o.transform;
  if (!m) return o;
  const { rotation } = decomposeAffine(m);
  const lin = composeLinear(rotation, 0, Math.sign(m[0] * m[3] - m[1] * m[2]) < 0 ? -1 : 1, 1);
  const oldLin: [number, number, number, number, number, number] = [m[0], m[1], m[2], m[3], 0, 0];
  const inv = invert(oldLin);
  if (!inv) return o;
  const ctr = bounds ? rectCenter(bounds) : { x: m[4], y: m[5] };
  const w = multiply(translation(ctr.x, ctr.y), multiply(multiply(lin, inv), translation(-ctr.x, -ctr.y)));
  return withWorldTransform(o, w);
}

/** Fixes offered for a warning (most useful first; may be empty). */
export function fixesFor(c: Controller, w: Warning, all: readonly Warning[]): Fix[] {
  const s = c.store.getState();
  const out: Fix[] = [];
  const show = (): Fix | null => {
    if (w.object) {
      const id = w.object;
      return {
        id: 'select',
        label: 'shell.fix.select',
        run: () => {
          c.select([id]);
          const b = c.store.getState().bounds[id];
          if (b) c.centerOn(b);
        },
      };
    }
    if (w.position) {
      const p = w.position;
      return { id: 'show', label: 'shell.fix.show', run: () => c.centerOn({ min: p, max: p }) };
    }
    return null;
  };
  const machine = currentMachine(s);
  const r = designRect(c);
  const size = r ? { width: r.max.x - r.min.x, height: r.max.y - r.min.y } : null;
  const hoop = currentHoop(s);
  const fittingHoop = machine && size ? machine.hoops.some((h) => h.width + 1e-6 >= size.width && h.height + 1e-6 >= size.height) : false;
  const useFittingHoop: Fix | null =
    machine && size && fittingHoop
      ? {
          id: 'pickHoop',
          label: 'shell.fix.pickHoop',
          hint: 'shell.fix.pickHoopHint',
          run: () => {
            const id = pickHoop(machine, size);
            return id && id !== s.design?.settings.hoop ? c.setSettings({ hoop: id }, cmdLabel('cmd.hoop')) : undefined;
          },
        }
      : null;
  const fit: Fix = { id: 'fitHoop', label: 'shell.fix.fitHoop', hint: 'shell.fix.fitHoopHint', run: () => fitDesignToHoop(c, true) };
  const centre: Fix = { id: 'centreHoop', label: 'shell.fix.centreHoop', run: () => fitDesignToHoop(c, false) };
  switch (w.code) {
    case 'hoop_too_small':
      if (useFittingHoop) out.push(useFittingHoop);
      out.push(fit);
      break;
    case 'outside_hoop': {
      const fitsCentred = hoop && size ? fitScaleFor(hoop, size.width, size.height, 0, 2) >= 1 : false;
      out.push(fitsCentred ? centre : fit);
      if (!fitsCentred && useFittingHoop) out.push(useFittingHoop);
      break;
    }
    case 'unknown_hoop':
      if (machine) out.push({ id: 'pickHoop', label: 'shell.fix.pickHoop', run: () => c.setMachine(machine.id) });
      break;
    case 'unknown_machine':
    case 'unknown_fabric':
      out.push({
        id: 'designSettings',
        label: 'shell.fix.designSettings',
        run: () => {
          c.select([]);
          c.store.setState({ propsCollapsed: false });
        },
      });
      break;
    case 'backdrop_missing':
      out.push({ id: 'removeBackdrop', label: 'shell.fix.removeBackdrop', run: () => c.removeBackdrop() });
      break;
    case 'tiny_object': {
      const ids = flaggedIds(all, 'tiny_object');
      out.push({ id: 'removeTiny', label: ids.length > 1 ? 'shell.fix.removeTinyAll' : 'shell.fix.removeTiny', run: () => c.deleteObjects(ids) });
      break;
    }
    case 'empty_object': {
      const ids = flaggedIds(all, 'empty_object');
      out.push({ id: 'removeEmpty', label: 'shell.fix.removeEmpty', run: () => c.deleteObjects(ids) });
      break;
    }
    case 'too_many_color_changes':
    case 'too_many_trims':
      if ((s.design?.objects.length ?? 0) > 1) out.push({ id: 'autoSequence', label: 'shell.fix.autoSequence', hint: 'shell.fix.autoSequenceHint', run: () => c.autoSequence() });
      break;
    case 'satin_too_wide':
      if (w.object) {
        const id = w.object;
        out.push({ id: 'toFill', label: 'shell.fix.toFill', hint: 'shell.fix.toFillHint', run: () => c.updateObjects([id], (o) => switchStitch(o, 'fill'), cmdLabel('shell.cmd.toFill')) });
      }
      break;
    case 'imported_scaled':
      if (w.object) {
        const id = w.object;
        out.push({ id: 'unscale', label: 'shell.fix.unscale', run: () => c.updateObjects([id], (o) => unscaled(o, c.store.getState().bounds[o.id]), cmdLabel('shell.cmd.unscale')) });
      }
      break;
    // ui-decor (K5, SP-02): a crossing layer / the lace lattice for the area the lace check found
    case 'lace_one_direction':
      out.push(...laceFixes(c, w));
      break;
    case 'thread_out_of_range':
      if (w.object) {
        const id = w.object;
        out.push({
          id: 'firstThread',
          label: 'shell.fix.firstThread',
          run: () => c.updateObjects([id], (o, d) => (o.thread >= d.palette.length ? { ...o, thread: 0 } : o), cmdLabel('shell.cmd.thread')),
        });
      }
      break;
    default:
      break;
  }
  const sh = show();
  if (sh && !out.some((f) => f.id === sh.id)) out.push(sh);
  return out;
}

/** Fix applied to every warning of the list at once ("Fix all"), when it is safe and the same for all. */
export function fixAllFor(c: Controller, warnings: readonly Warning[]): Fix | null {
  const codes = new Set(warnings.map((w) => w.code));
  if (codes.has('tiny_object')) {
    const ids = flaggedIds(warnings, 'tiny_object');
    if (ids.length > 1) return { id: 'removeTinyAll', label: 'shell.fix.removeTinyAll', run: () => c.deleteObjects(ids) };
  }
  return null;
}

/** Is the design inside the hoop now (for the fix hints)? */
export function designInHoop(c: Controller): boolean {
  const s = c.store.getState();
  const hoop = currentHoop(s);
  const r = designRect(c);
  return !hoop || !r || rectInField(hoop, r);
}
