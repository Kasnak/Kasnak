// Stitch parameter metadata: labels, units, ranges, and which ones hide behind "Advanced" or
// "Effects". Ranges follow PLAN.md §6 (starting defaults, tuned in Phase 9). Fields with their own
// controls (run style, pull compensation per side, push compensation, corners, rough edges,
// gradient density, appliqué cover, open-fill pattern) live in K2Params.tsx.

import type { KObject, StitchKindName } from '@kasnak/engine-api';

interface ParamBase {
  key: string;
  advanced?: boolean;
  /** Creative effects (raised layers, along, …): shown in the "Effects" disclosure. */
  effects?: boolean;
  /** Needs Features.advancedStitches (web lite hides it). */
  pro?: boolean;
  /** Shown only when this holds for every edited object. */
  when?: (o: KObject) => boolean;
}

export interface NumberParam extends ParamBase {
  kind: 'number';
  unit: 'mm' | '%' | 'deg' | 'x' | '';
  /** Slider / typical range (display units). */
  min: number;
  max: number;
  step: number;
  decimals: number;
  /** Typed values may go this far (display units; default min / max). */
  hardMin?: number;
  hardMax?: number;
  slider?: boolean;
  /** Display = stored × scale (e.g. 100 for a 0..1 fraction shown in %). */
  scale?: number;
  /** Only when the path is a centre line: open paths, or closed satin with `centre_line`. */
  centreLineOnly?: boolean;
}

export interface BoolParam extends ParamBase {
  kind: 'bool';
}

export interface ChoiceParam extends ParamBase {
  kind: 'choice';
  options: number[];
}

export type ParamDef = NumberParam | BoolParam | ChoiceParam;

const n = (key: string, unit: NumberParam['unit'], min: number, max: number, step: number, decimals: number, extra: Partial<NumberParam> = {}): NumberParam => ({
  kind: 'number',
  key,
  unit,
  min,
  max,
  step,
  decimals,
  ...extra,
});

const plainRun = (o: KObject) => o.stitch.type !== 'run' || !o.stitch.style || o.stitch.style.type === 'plain';
const coverIs = (...covers: string[]) => (o: KObject) => o.stitch.type !== 'applique' || covers.includes(o.stitch.cover ?? 'satin');

export const PARAMS: Partial<Record<StitchKindName, ParamDef[]>> = {
  run: [
    n('length', 'mm', 1, 6, 0.1, 1, { slider: true, hardMin: 0.5, hardMax: 12 }),
    { kind: 'choice', key: 'repeats', options: [1, 3], when: plainRun },
    n('passes', '', 1, 9, 1, 0),
  ],
  satin: [
    n('width', 'mm', 0.5, 12, 0.1, 1, { slider: true, centreLineOnly: true }),
    // typed spacing up to 5 mm gives an open zigzag (OS-07)
    n('spacing', 'mm', 0.25, 0.8, 0.01, 2, { slider: true, hardMin: 0.15, hardMax: 5 }),
    { kind: 'bool', key: 'auto_spacing' },
    n('pull_comp_percent', '%', 0, 50, 1, 0, { advanced: true }),
    { kind: 'bool', key: 'short_stitches', advanced: true },
    n('split_width', 'mm', 5, 12, 0.5, 1, { advanced: true, pro: true }),
    { kind: 'bool', key: 'keep_long', advanced: true, pro: true },
    n('layers', '', 1, 5, 1, 0, { effects: true }),
    { kind: 'bool', key: 'along', effects: true },
  ],
  fill: [
    n('spacing', 'mm', 0.25, 1, 0.01, 2, { slider: true, hardMin: 0.15, hardMax: 3 }),
    n('stitch_length', 'mm', 2, 7, 0.1, 1, { slider: true, hardMin: 1, hardMax: 12 }),
    { kind: 'choice', key: 'stagger', options: [2, 3, 4, 5], advanced: true },
    n('pull_comp', 'mm', 0, 1, 0.05, 2, { advanced: true }),
    n('random_offset', '%', 0, 100, 5, 0, { advanced: true, scale: 100 }),
    n('min_segment', 'mm', 0.1, 2, 0.1, 1, { advanced: true }),
    n('travel_inset', 'mm', 0, 2, 0.1, 1, { advanced: true }),
  ],
  contour: [
    n('spacing', 'mm', 0.25, 1.5, 0.01, 2, { slider: true }),
    n('stitch_length', 'mm', 1, 6, 0.1, 1, { slider: true }),
    { kind: 'bool', key: 'spiral' },
    { kind: 'bool', key: 'inward', advanced: true },
  ],
  applique: [
    n('cover_width', 'mm', 1, 8, 0.1, 1, { slider: true, when: coverIs('satin', 'blanket') }),
    n('tack_down_width', 'mm', 0.5, 4, 0.1, 1),
    { kind: 'bool', key: 'cut_line' },
    { kind: 'bool', key: 'stops' },
    n('cover_spacing', 'mm', 0.25, 0.8, 0.01, 2, { advanced: true, when: coverIs('satin') }),
  ],
  stipple: [
    n('spacing', 'mm', 1, 6, 0.1, 1, { slider: true, hardMax: 15 }),
    n('stitch_length', 'mm', 1, 5, 0.1, 1, { slider: true }),
    { kind: 'choice', key: 'repeats', options: [1, 3] },
  ],
  cross: [
    n('cell', 'mm', 1.5, 6, 0.1, 1, { slider: true, hardMin: 1, hardMax: 15 }),
    { kind: 'choice', key: 'repeats', options: [1, 2] },
    n('coverage', '%', 10, 100, 5, 0, { scale: 100, advanced: true }),
    { kind: 'bool', key: 'design_grid', advanced: true },
  ],
  open_fill: [
    n('spacing', 'mm', 0.8, 6, 0.1, 1, { slider: true, hardMax: 15 }),
    n('stitch_length', 'mm', 1, 6, 0.1, 1, { slider: true, hardMax: 12 }),
    { kind: 'bool', key: 'trapunto', advanced: true },
  ],
  // FS-20: each layer (warp, weft) is an open tatami; the sett has its own editor (MultiColour.tsx)
  tartan: [
    n('spacing', 'mm', 0.4, 2, 0.05, 2, { slider: true, hardMax: 3 }),
    n('stitch_length', 'mm', 1.5, 6, 0.1, 1, { slider: true, hardMax: 7 }),
  ],
  // MA-12: open running rows (or one spiral) a few mm apart
  ripple: [
    n('spacing', 'mm', 1, 8, 0.1, 1, { slider: true, hardMax: 15 }),
    n('stitch_length', 'mm', 1, 6, 0.1, 1, { slider: true }),
    { kind: 'bool', key: 'spiral' },
    { kind: 'choice', key: 'repeats', options: [1, 3] },
  ],
};

export const UNDERLAY_KINDS = ['center_run', 'edge_run', 'zig_zag', 'double_zig_zag', 'tatami'] as const;
export const LOCK_STYLES = ['run_back', 'back_and_forth', 'triangle', 'none'] as const;
