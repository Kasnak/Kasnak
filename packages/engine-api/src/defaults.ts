// Default values mirroring kasnak-core `Default` impls (crates/kasnak-core/src/params.rs,
// object.rs). Keep in sync with Rust when defaults change.

import type {
  AppliqueParams,
  ContourParams,
  CrossParams,
  FillParams,
  KObject,
  LockSettings,
  MotifFillParams,
  MotifRunParams,
  OpenFillParams,
  RoughEdge,
  RunParams,
  SatinParams,
  Shape,
  StitchKind,
  StitchKindName,
  StippleParams,
  RippleParams,
  TartanParams,
  TextSpec,
  UnderlayLayer,
} from './types';

export const DEFAULT_BUILTIN_FONT = 'kasnak-sans';
/** Built-in font made for small lettering (4–14 mm); see `SMALL_TEXT_FONT` in kasnak-core. */
export const SMALL_TEXT_FONT = 'kasnak-small';

export const defaultRun = (): RunParams => ({ length: 2, repeats: 1, style: { type: 'plain' }, passes: 1 });

export const defaultSatin = (): SatinParams => ({
  spacing: 0.4,
  pull_comp: 0.2,
  pull_comp_percent: 0,
  short_stitches: true,
  split_width: 7,
  width: 3,
  centre_line: false,
  angle_deg: null,
  auto_spacing: true,
  pull_comp_sides: null,
  push_comp: null,
  corner: 'fan',
  layers: 1,
  along: false,
  keep_long: false,
  rough_edge: null,
  density_profile: null,
});

export const defaultFill = (): FillParams => ({
  angle_deg: 45,
  spacing: 0.4,
  stitch_length: 4,
  stagger: 4,
  pull_comp: 0.2,
  min_segment: 0.5,
  travel_inset: 0.4,
  random_offset: 0,
  rough_edge: null,
  density_profile: null,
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
  cover: 'satin',
  cut_line: false,
});

export const defaultStipple = (): StippleParams => ({ spacing: 2.5, stitch_length: 2, repeats: 1, style: { type: 'plain' } });

/** Ripple (MA-12), like Rust RippleParams::default. */
export const defaultRipple = (): RippleParams => ({ spacing: 3, stitch_length: 2.5, spiral: false, repeats: 1 });

export const defaultCross = (): CrossParams => ({ cell: 2.5, repeats: 1, coverage: 0.5, design_grid: true });

export const defaultOpenFill = (): OpenFillParams => ({
  pattern: 'zigzag',
  angle_deg: 45,
  spacing: 2,
  stitch_length: 3,
  trapunto: false,
});

/** Motif run (OS-09), like Rust MotifRunParams::default. */
export const defaultMotifRun = (): MotifRunParams => ({
  motif: 'builtin:leaf',
  size: 6,
  spacing: 1,
  flip: false,
  alternate: false,
  repeats: 1,
});

/** Motif fill (FS-10), like Rust MotifFillParams::default. */
export const defaultMotifFill = (): MotifFillParams => ({
  motif: 'builtin:flower',
  size: 6,
  spacing_x: 8,
  spacing_y: 8,
  row_offset: 0.5,
  angle_deg: 0,
  repeats: 1,
});

/** Tartan fill (FS-20), like Rust TartanParams::default: a mirrored three-stripe sett in palette slots 0, 1, 2. */
export const defaultTartan = (): TartanParams => ({
  sett: [
    { width: 6, thread: 0 },
    { width: 1.5, thread: 1 },
    { width: 3, thread: 2 },
  ],
  mirror: true,
  angle_deg: 0,
  spacing: 0.8,
  stitch_length: 3,
});

/** Knockdown base for towels / fleece (FS-16), like Rust `defaults::knockdown_params`. */
export const knockdownParams = (): OpenFillParams => ({ ...defaultOpenFill(), pattern: 'grid' });

/** Default rough edge (DE-01). */
export const defaultRoughEdge = (): RoughEdge => ({ amount: 1.5, randomness: 0.7, sides: 'both' });

/** Generation defaults version (Rust `defaults::DEFAULTS_VERSION`, D-31 / D-45). */
export const DEFAULTS_VERSION = 7; // Rust is at 7: fills without seams or hidden lines (D-103)

/** From this defaults version a missing `remove_overlaps` / `skip_hidden_edge_run` means on. */
export const HIDDEN_STITCHING_VERSION = 6;

/** Shading object (FS-17/FS-18): a fill or satin whose density profile has 2+ stops; it shows through, so it keeps its hidden stitching by default. */
export function showsThrough(o: KObject): boolean {
  return (o.stitch.type === 'fill' || o.stitch.type === 'satin') && (o.stitch.density_profile?.stops.length ?? 0) >= 2;
}

const FILL_LIKE: StitchKindName[] = ['fill', 'contour', 'open_fill', 'stipple', 'cross', 'tartan'];

/** Does the engine cut `o` by default from defaults v6 (Rust `overlaps::cuttable`, minus shading)? */
function cutByDefault(o: KObject): boolean {
  if (o.guide || showsThrough(o)) return false;
  const s = o.shape;
  if (s.type === 'column') return FILL_LIKE.includes(o.stitch.type);
  if (s.type !== 'path' || !s.path.subpaths.length || !s.path.subpaths.every((sp) => sp.closed)) return false;
  return o.stitch.type === 'satin' ? !o.stitch.centre_line : FILL_LIKE.includes(o.stitch.type);
}

/** Effective `remove_overlaps` (EF-20): an explicit value wins, missing follows the design's defaults version. */
export function removesOverlaps(o: KObject, defaultsVersion: number): boolean {
  return o.remove_overlaps ?? (defaultsVersion >= HIDDEN_STITCHING_VERSION && cutByDefault(o));
}

/** Effective `skip_hidden_edge_run` (fills only): an explicit value wins, missing follows the design's defaults version. */
export function skipsHiddenEdgeRun(o: KObject, defaultsVersion: number): boolean {
  return o.skip_hidden_edge_run ?? (defaultsVersion >= HIDDEN_STITCHING_VERSION && o.stitch.type === 'fill' && cutByDefault(o));
}

/** Defaults v2 (D-48): run-back tie-in 2 × 1.0 mm, tie-off one 0.5 mm stitch out and back. */
export const defaultLocks = (): LockSettings => ({
  tie_in: true,
  tie_off: true,
  style: 'run_back',
  length: 1,
  count: 2,
  tie_off_style: 'back_and_forth',
  tie_off_length: 0.5,
  tie_off_count: 2,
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
    case 'stipple':
      return { type: 'stipple', ...defaultStipple() };
    case 'cross':
      return { type: 'cross', ...defaultCross() };
    case 'open_fill':
      return { type: 'open_fill', ...defaultOpenFill() };
    case 'motif_run':
      return { type: 'motif_run', ...defaultMotifRun() };
    case 'motif_fill':
      return { type: 'motif_fill', ...defaultMotifFill() };
    case 'tartan':
      return { type: 'tartan', ...defaultTartan() };
    case 'ripple':
      return { type: 'ripple', ...defaultRipple() };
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
