// Stitch types for newly drawn objects (the "New fills" / "New lines" pickers): closed shapes use
// the fill choice, open paths the line choice. Persisted per user in the host settings.

import { defaultStitch, type RunStyle, type StitchKind } from '@kasnak/engine-api';

export type NewFillKind = 'fill' | 'satin' | 'contour' | 'applique' | 'stipple' | 'cross' | 'open_fill';
export type NewLineKind = 'run' | 'triple' | 'back' | 'stem' | 'blanket' | 'handmade' | 'satin' | 'zigzag';

export const NEW_FILL_KINDS: NewFillKind[] = ['fill', 'satin', 'contour', 'applique', 'stipple', 'cross', 'open_fill'];
export const NEW_LINE_KINDS: NewLineKind[] = ['run', 'triple', 'back', 'stem', 'blanket', 'handmade', 'satin', 'zigzag'];
/** Fill kinds that need the advanced-stitches feature. */
export const ADVANCED_FILLS: NewFillKind[] = ['contour', 'applique', 'stipple', 'cross', 'open_fill'];
/** Line kinds that use the width setting (satin columns). */
export const WIDTH_LINES: NewLineKind[] = ['satin', 'zigzag'];
/** Spacing of an open zigzag (OS-07): a satin line with wide, fixed spacing (mm). */
export const OPEN_ZIGZAG_SPACING = 2;

export interface NewStitchPrefs {
  newFill: NewFillKind;
  newLine: NewLineKind;
  /** Satin line width (mm). */
  newLineWidth: number;
}

const RUN_STYLES: Partial<Record<NewLineKind, RunStyle>> = {
  back: { type: 'back' },
  stem: { type: 'stem', width: 1.2 },
  blanket: { type: 'blanket', tooth_length: 2.5, spacing: 2.5, flip: false },
  handmade: { type: 'handmade', randomness: 0.5 },
};

/** The stitch a new closed (fill choice) or open (line choice) path gets. */
export function stitchForNew(closed: boolean, prefs: NewStitchPrefs, advanced: boolean): StitchKind {
  if (closed) {
    const kind = !advanced && ADVANCED_FILLS.includes(prefs.newFill) ? 'fill' : prefs.newFill;
    // Satin on a closed shape fills it (automatic columns), it is not a border.
    if (kind === 'satin') return { ...defaultStitch('satin'), centre_line: false } as StitchKind;
    return defaultStitch(kind);
  }
  const style = RUN_STYLES[prefs.newLine];
  if (style) {
    const run = defaultStitch('run');
    return run.type === 'run' ? { ...run, style: { ...style } } : run;
  }
  switch (prefs.newLine) {
    case 'triple': {
      const run = defaultStitch('run');
      return run.type === 'run' ? { ...run, repeats: 3 } : run;
    }
    case 'satin': {
      const satin = defaultStitch('satin');
      return satin.type === 'satin' ? { ...satin, width: prefs.newLineWidth } : satin;
    }
    case 'zigzag': {
      const satin = defaultStitch('satin');
      return satin.type === 'satin' ? { ...satin, width: prefs.newLineWidth, spacing: OPEN_ZIGZAG_SPACING, auto_spacing: false } : satin;
    }
    default:
      return defaultStitch('run');
  }
}
