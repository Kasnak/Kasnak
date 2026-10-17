// Default values mirroring kasnak-core `Default` impls (crates/kasnak-core/src/params.rs,
// object.rs). Keep in sync with Rust when defaults change.

import type {
  AppliqueParams,
  ContourParams,
  FillParams,
  KObject,
  LockSettings,
  RunParams,
  SatinParams,
  Shape,
  StitchKind,
  StitchKindName,
  TextSpec,
  UnderlayLayer,
} from './types';

export const DEFAULT_BUILTIN_FONT = 'kasnak-sans';

export const defaultRun = (): RunParams => ({ length: 2.5, repeats: 1 });

export const defaultSatin = (): SatinParams => ({
  spacing: 0.4,
  pull_comp: 0.2,
  pull_comp_percent: 0,
  short_stitches: true,
  split_width: 7,
  width: 3,
  centre_line: false,
  angle_deg: null,
});

export const defaultFill = (): FillParams => ({
  angle_deg: 45,
  spacing: 0.4,
  stitch_length: 3.5,
  stagger: 4,
  pull_comp: 0.2,
  min_segment: 0.5,
  travel_inset: 0.4,
});

export const defaultContour = (): ContourParams => ({
  spacing: 0.4,
  stitch_length: 2.5,
  spiral: true,
  inward: true,
});

export const defaultApplique = (): AppliqueParams => ({
  tack_down_width: 1.5,
  cover_width: 3,
  cover_spacing: 0.4,
  stops: true,
});

export const defaultLocks = (): LockSettings => ({
  tie_in: true,
  tie_off: true,
  style: 'back_and_forth',
  length: 0.7,
  count: 3,
});

export const defaultUnderlayLayer = (): UnderlayLayer => ({
  kind: 'center_run',
  spacing: 2,
  stitch_length: 2.5,
  inset: 0.4,
  angle_offset_deg: 90,
});

export const defaultTextSpec = (): TextSpec => ({
  text: '',
  font: { source: 'builtin', name: DEFAULT_BUILTIN_FONT },
  height_mm: 10,
  letter_spacing: 0,
  line_spacing: 1.3,
  baseline: { type: 'straight' },
  align: 'center',
  glyph_stitch: 'auto',
  weight: 1,
  angle_deg: null,
});

/** Default parameters for a stitch type. */
export function defaultStitch(kind: StitchKindName): StitchKind {
  switch (kind) {
    case 'run':
      return { type: 'run', ...defaultRun() };
    case 'satin':
      return { type: 'satin', ...defaultSatin() };
    case 'fill':
      return { type: 'fill', ...defaultFill() };
    case 'contour':
      return { type: 'contour', ...defaultContour() };
    case 'applique':
      return { type: 'applique', ...defaultApplique() };
    case 'manual':
      return { type: 'manual' };
    case 'imported':
      return { type: 'imported' };
  }
}

export function newId(): string {
  return crypto.randomUUID();
}

/** New object with a fresh id and default settings (like Rust `Object::new`). */
export function newObject(shape: Shape, stitch: StitchKind, thread: number, name = ''): KObject {
  return {
    id: newId(),
    name,
    thread,
    shape,
    stitch,
    underlay: { mode: 'auto' },
    locks: defaultLocks(),
    visible: true,
    locked: false,
  };
}
