// Generic tool overlay ("marks"): lines, polylines, paths, dots and labels in world mm, drawn in
// screen space by tools/marksOverlay.tsx. Used by the K1 canvas tools (ring, knife, mirror,
// eyedropper, angle lines, lasso / crossing selection, design start / end pick).

import type { Path, Point } from '@kasnak/engine-api';

export interface MarksPreview {
  kind: 'marks';
  lines?: { a: Point; b: Point; cls: string }[];
  polylines?: { points: Point[]; closed: boolean; cls: string }[];
  paths?: { path: Path; cls: string; closed?: boolean }[];
  dots?: { p: Point; cls: string; r?: number; shape?: 'circle' | 'square' | 'diamond' }[];
  labels?: { p: Point; text: string; cls?: string; swatch?: string }[];
}
