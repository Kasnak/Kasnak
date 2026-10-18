// Stitch types for newly drawn objects (the "New fills" / "New lines" pickers): closed shapes use
// the fill choice, open paths the line choice. Persisted per user in the host settings.

import { defaultStitch, type StitchKind } from '@kasnak/engine-api';

export type NewFillKind = 'fill' | 'satin' | 'contour' | 'applique';
export type NewLineKind = 'run' | 'triple' | 'satin';

export const NEW_FILL_KINDS: NewFillKind[] = ['fill', 'satin', 'contour', 'applique'];
export const NEW_LINE_KINDS: NewLineKind[] = ['run', 'triple', 'satin'];
/** Fill kinds that need the advanced-stitches feature. */
export const ADVANCED_FILLS: NewFillKind[] = ['contour', 'applique'];

export interface NewStitchPrefs {
  newFill: NewFillKind;
  newLine: NewLineKind;
  /** Satin line width (mm). */
  newLineWidth: number;
}

/** The stitch a new closed (fill choice) or open (line choice) path gets. */
export function stitchForNew(closed: boolean, prefs: NewStitchPrefs, advanced: boolean): StitchKind {
  if (closed) {
    const kind = !advanced && ADVANCED_FILLS.includes(prefs.newFill) ? 'fill' : prefs.newFill;
    // Satin on a closed shape fills it (automatic columns), it is not a border.
    if (kind === 'satin') return { ...defaultStitch('satin'), centre_line: false } as StitchKind;
    return defaultStitch(kind);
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
    default:
      return defaultStitch('run');
  }
}
