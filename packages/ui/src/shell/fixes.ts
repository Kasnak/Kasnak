// One-click fixes for validation warnings (CV-22). Each warning code maps to existing actions:
// pick a hoop that fits, shrink or centre the design in the hoop, auto-sequence, remove tiny or
// empty objects, change a too-wide satin to fill, reset a resized stitch-only object, remove a
// missing tracing image, or select the object and show it. Every fix is one undo step.
// wave Z (D-66): fixes for the new checks (narrow satin → run, small / narrow fill → satin, trim or
// sew on after an object, bigger letters, hoop margin); command fixes carry `build` for "Fix all"
// (issues/issues.ts), which also takes a fix back when it did not help.

import type { Command, Connector, Design, KObject, ObjectId, Rect, StitchKindName, Warning } from '@kasnak/engine-api';
import { SMALL_TEXT_FONT } from '@kasnak/engine-api';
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
  /** wave Z: the fix as a command on `d` (null = nothing to do); "Fix all" batches these. */
  build?(d: Design): Command | null;
}

const designRect = (c: Controller): Rect | null => unionRects(Object.values(c.store.getState().bounds));

/** wave Z: a fix that is one command (run = apply it as one undo step; "Fix all" batches `build`). */
function cmdFix(c: Controller, id: string, label: string, build: (d: Design) => Command | null, hint?: string): Fix {
  return { id, label, hint, build, run: () => c.exec(build) };
}

/** wave Z: change object `id` with `mutate` (one undo step). */
const objFix = (c: Controller, id: string, label: string, obj: ObjectId, mutate: (o: KObject, d: Design) => KObject, undo: string, hint?: string): Fix =>
  cmdFix(c, id, label, (d) => c.buildUpdate(d, [obj], mutate, cmdLabel(undo)), hint);

const toStitch = (kind: StitchKindName) => (o: KObject) => (o.locked ? o : switchStitch(o, kind));
const withConnector = (connector: Connector) => (o: KObject) => ({ ...o, connector });

/** Ids of the objects flagged with `code`. */
export function flaggedIds(warnings: readonly Warning[], code: string): ObjectId[] {
  return [...new Set(warnings.filter((w) => w.code === code && w.object).map((w) => w.object as ObjectId))];
}

/** Move (and if needed shrink) the whole design so it sits centred inside the hoop. One undo step. */
export function fitDesignToHoop(c: Controller, shrink: boolean): Promise<boolean> {
  return c.exec((d) => fitHoopCommand(c, d, shrink));
}

/** The command of `fitDesignToHoop` on `d` (null when there is nothing to move). */
function fitHoopCommand(c: Controller, d: Design, shrink: boolean): Command | null {
  const s = c.store.getState();
  const hoop = currentHoop(s);
  const r = designRect(c);
  if (!hoop || !r) return null;
  const ctr = rectCenter(r);
  const k = shrink ? fitScaleFor(hoop, r.max.x - r.min.x, r.max.y - r.min.y, 1.5) : 1; // the checks want 1 mm, and the stitches are laid anew
  // Scale around the design centre, then move that centre onto the hoop centre.
  const m = multiply(translation(-ctr.x, -ctr.y), scaling(k, k, ctr));
  const ids = d.objects.filter((o) => !o.locked).map((o) => o.id);
  return c.buildUpdate(d, ids, (o) => withWorldTransform(o, m), cmdLabel(shrink && k < 1 ? 'shell.cmd.fitHoop' : 'shell.cmd.centreHoop'));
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
          build: (d) => {
            const id = pickHoop(machine, size);
            return id && id !== d.settings.hoop ? c.batch([{ type: 'set_settings', settings: { ...d.settings, hoop: id } }], cmdLabel('cmd.hoop')) : null;
          },
        }
      : null;
  const fit: Fix = { id: 'fitHoop', label: 'shell.fix.fitHoop', hint: 'shell.fix.fitHoopHint', run: () => fitDesignToHoop(c, true), build: (d) => fitHoopCommand(c, d, true) };
  const centre: Fix = { id: 'centreHoop', label: 'shell.fix.centreHoop', run: () => fitDesignToHoop(c, false), build: (d) => fitHoopCommand(c, d, false) };
  // (only ids still in `d`: "Fix all" may have removed some already)
  const remove = (ids: ObjectId[]) => (d: Design): Command | null => {
    const live = ids.filter((id) => d.objects.some((o) => o.id === id));
    return live.length ? c.batch([{ type: 'remove_objects', ids: live }], cmdLabel('cmd.delete')) : null;
  };
  switch (w.code) {
    case 'hoop_too_small':
      if (useFittingHoop) out.push(useFittingHoop);
      out.push(fit);
      break;
    case 'outside_hoop':
    case 'near_hoop_edge': {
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
      out.push({ id: 'removeBackdrop', label: 'shell.fix.removeBackdrop', run: () => c.removeBackdrop(), build: (d) => (d.backdrop ? c.batch([{ type: 'set_backdrop', backdrop: null }], cmdLabel('cmd.removeBackdrop')) : null) });
      break;
    case 'tiny_object': {
      const ids = flaggedIds(all, 'tiny_object');
      out.push({ id: 'removeTiny', label: ids.length > 1 ? 'shell.fix.removeTinyAll' : 'shell.fix.removeTiny', run: () => c.deleteObjects(ids), build: remove(ids) });
      break;
    }
    case 'empty_object': {
      const ids = flaggedIds(all, 'empty_object');
      out.push({ id: 'removeEmpty', label: 'shell.fix.removeEmpty', run: () => c.deleteObjects(ids), build: remove(ids) });
      break;
    }
    case 'too_many_color_changes':
    case 'too_many_trims':
      if ((s.design?.objects.length ?? 0) > 1) out.push({ id: 'autoSequence', label: 'shell.fix.autoSequence', hint: 'shell.fix.autoSequenceHint', run: () => c.autoSequence() });
      break;
    case 'satin_too_wide':
      if (w.object) {
        const id = w.object;
        out.push(objFix(c, 'toFill', 'shell.fix.toFill', id, (o) => switchStitch(o, 'fill'), 'shell.cmd.toFill', 'shell.fix.toFillHint'));
      }
      break;
    // ----- wave Z (D-66): the new checks -----
    case 'satin_too_narrow':
      if (w.object) out.push(objFix(c, 'toRun', 'issues.fix.toRun', w.object, toStitch('run'), 'issues.cmd.toRun', 'issues.fix.toRunHint'));
      break;
    case 'fill_too_small':
    case 'fill_too_narrow':
      if (w.object) {
        out.push(objFix(c, 'toSatin', 'issues.fix.toSatin', w.object, toStitch('satin'), 'issues.cmd.toSatin', 'issues.fix.toSatinHint'));
        if (w.code === 'fill_too_small') out.push(cmdFix(c, 'remove', 'issues.fix.remove', remove([w.object])));
      }
      break;
    case 'jump_not_trimmed': {
      // trim every jump longer than the limit the engine names in its message ("longer than 4.0 mm")
      const limit = Number(/longer than ([\d.]+) mm/.exec(w.message)?.[1] ?? machine?.check_limits?.longest_uncut_jump ?? NaN);
      const now = s.design ? (s.design.settings.trim_threshold ?? machine?.trim_threshold ?? Infinity) : Infinity;
      if (Number.isFinite(limit) && limit > 0 && now > limit)
        out.push(cmdFix(c, 'trimJumps', 'issues.fix.trimJumps', (d) => c.batch([{ type: 'set_settings', settings: { ...d.settings, trim_threshold: limit } }], cmdLabel('cmd.settings')), 'issues.fix.trimJumpsHint'));
      break;
    }
    case 'piece_too_short':
      if (w.object) out.push(objFix(c, 'travelAfter', 'issues.fix.travelAfter', w.object, withConnector('travel'), 'issues.cmd.connector', 'issues.fix.travelAfterHint'));
      break;
    case 'text_too_small':
    case 'letters_too_small': {
      // the engine names the capital height and the limit ("has 3.2 mm capitals; letters lower than 5.0 mm"): scale by their ratio
      const m = /([\d.]+) mm capitals; letters lower than ([\d.]+) mm/.exec(w.message);
      const k = m ? (Number(m[2]) / Number(m[1])) * 1.02 : 0;
      const min = machine?.check_limits?.smallest_letters ?? 4;
      const bigger = (h: number) => (k > 1 && Number.isFinite(k) ? Math.round(h * k * 10) / 10 : Math.max(h, min));
      if (w.object) out.push(objFix(c, 'biggerText', 'issues.fix.biggerText', w.object, (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, height_mm: bigger(o.shape.height_mm) } } : o), 'issues.cmd.textSize'));
      break;
    }
    // Zigzag head-to-head: lettering below its font's range, stacked fills with parallel rows
    case 'text_below_font_range':
      if (w.object) {
        out.push(objFix(c, 'smallFont', 'lettering.size.useSmall', w.object, (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, font: { source: 'builtin', name: SMALL_TEXT_FONT } } } : o), 'cmd.text'));
        // "… or make it 6.5 mm."
        const min = Number(/make it ([\d.]+) mm\.$/.exec(w.message)?.[1] ?? NaN);
        if (min > 0) out.push(objFix(c, 'biggerText', 'issues.fix.biggerText', w.object, (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, height_mm: Math.max(o.shape.height_mm, min) } } : o), 'issues.cmd.textSize'));
      }
      break;
    case 'fills_same_direction': {
      // "… Turn "Star" to 90°."
      const angle = Number(/ to (-?[\d.]+)°\.$/.exec(w.message)?.[1] ?? NaN);
      if (w.object && Number.isFinite(angle)) out.push(objFix(c, 'turnFill', 'issues.fix.turnFill', w.object, (o) => (o.stitch.type === 'fill' ? { ...o, stitch: { ...o.stitch, angle_deg: angle } } : o), 'cmd.fillAngle'));
      break;
    }
    case 'imported_scaled':
      if (w.object) {
        const id = w.object;
        out.push(objFix(c, 'unscale', 'shell.fix.unscale', id, (o) => unscaled(o, c.store.getState().bounds[o.id]), 'shell.cmd.unscale'));
      }
      break;
    // ui-decor (K5, SP-02): a crossing layer / the lace lattice for the area the lace check found
    case 'lace_one_direction':
      out.push(...laceFixes(c, w));
      break;
    // D-93: the thread-layer cap (D-81) over the selected unlocked objects, or the whole design ([]) when none
    case 'thread_stack':
      if (typeof c.engine.reduceThreadStacks === 'function')
        out.push({
          id: 'reduceThreadStacks',
          label: 'issues.fix.reduceThreadStacks',
          hint: 'issues.fix.reduceThreadStacksHint',
          run: () => {
            const st = c.store.getState();
            const sel = new Set(st.selection);
            return c.reduceThreadStacks((st.design?.objects ?? []).filter((o) => sel.has(o.id) && !o.locked).map((o) => o.id));
          },
        });
      break;
    case 'thread_out_of_range':
      if (w.object) {
        const id = w.object;
        out.push(objFix(c, 'firstThread', 'shell.fix.firstThread', id, (o, d) => (o.thread >= d.palette.length ? { ...o, thread: 0 } : o), 'shell.cmd.thread'));
      }
      break;
    default:
      break;
  }
  const sh = show();
  if (sh && !out.some((f) => f.id === sh.id)) out.push(sh);
  return out;
}

/** Is the design inside the hoop now (for the fix hints)? */
export function designInHoop(c: Controller): boolean {
  const s = c.store.getState();
  const hoop = currentHoop(s);
  const r = designRect(c);
  return !hoop || !r || rectInField(hoop, r);
}
