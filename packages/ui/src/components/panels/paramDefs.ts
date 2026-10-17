// Stitch parameter metadata: labels, units, ranges, and which ones hide behind "Advanced".
// Ranges follow PLAN.md §6 (starting defaults, tuned in Phase 9).

import type { StitchKindName } from '@kasnak/engine-api';

export interface NumberParam {
  kind: 'number';
  key: string;
  unit: 'mm' | '%' | 'deg' | 'x' | '';
  min: number;
  max: number;
  step: number;
  decimals: number;
  slider?: boolean;
  advanced?: boolean;
  /** Needs Features.advancedStitches (web lite hides it). */
  pro?: boolean;
  /** Only when the path is a centre line: open paths, or closed satin with `centre_line`. */
  centreLineOnly?: boolean;
}

export interface BoolParam {
  kind: 'bool';
  key: string;
  advanced?: boolean;
  pro?: boolean;
}

export interface ChoiceParam {
  kind: 'choice';
  key: string;
  options: number[];
  advanced?: boolean;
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

export const PARAMS: Partial<Record<StitchKindName, ParamDef[]>> = {
  run: [n('length', 'mm', 1, 6, 0.1, 1, { slider: true }), { kind: 'choice', key: 'repeats', options: [1, 3] }],
  satin: [
    n('width', 'mm', 0.5, 12, 0.1, 1, { slider: true, centreLineOnly: true }),
    n('spacing', 'mm', 0.25, 0.8, 0.01, 2, { slider: true }),
    n('pull_comp', 'mm', 0, 1, 0.05, 2, { advanced: true }),
    n('pull_comp_percent', '%', 0, 50, 1, 0, { advanced: true }),
    { kind: 'bool', key: 'short_stitches', advanced: true },
    n('split_width', 'mm', 5, 12, 0.5, 1, { advanced: true, pro: true }),
  ],
  fill: [
    n('angle_deg', 'deg', 0, 180, 1, 0, { slider: true }),
    n('spacing', 'mm', 0.25, 1, 0.01, 2, { slider: true }),
    n('stitch_length', 'mm', 2, 7, 0.1, 1, { slider: true }),
    { kind: 'choice', key: 'stagger', options: [2, 3, 4, 5], advanced: true },
    n('pull_comp', 'mm', 0, 1, 0.05, 2, { advanced: true }),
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
    n('cover_width', 'mm', 1, 8, 0.1, 1, { slider: true }),
    n('tack_down_width', 'mm', 0.5, 4, 0.1, 1),
    n('cover_spacing', 'mm', 0.25, 0.8, 0.01, 2, { advanced: true }),
    { kind: 'bool', key: 'stops' },
  ],
};

export const UNDERLAY_KINDS = ['center_run', 'edge_run', 'zig_zag', 'double_zig_zag', 'tatami'] as const;
export const LOCK_STYLES = ['back_and_forth', 'triangle', 'none'] as const;
