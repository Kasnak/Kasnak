// Overlay data of the closed / open shape tools (store `toolPreview` kind 'trace'), world mm.

import type { Path, Point } from '@kasnak/engine-api';

export type TraceSnapKind = 'edge' | 'close';

export interface TracePreview {
  kind: 'trace';
  /** The placed points' path; its last segment is live until the next click. */
  path: Path;
  /** The path is shown closed (the pointer is on the first point: close preview). */
  closed: boolean;
  /** Rubber band: the segment from the last point to the pending point, as a click would make it. */
  pending: Path | null;
  points: { p: Point; curve: boolean; explicit: boolean }[];
  /** Explicit handles (press-and-drag), drawn as handle lines. */
  handles: [Point, Point][];
  /** The pending point (pointer after snapping / constraining). */
  cursor: Point | null;
  /** The raw pointer when it was snapped (a short pull line shows the snap). */
  raw: Point | null;
  snap: TraceSnapKind | null;
  /** Closed tool: a faint line from the pending point back to the first point. */
  closingHint: boolean;
  /** Next to the pointer: length (mm) and angle (°, counter-clockwise from +x) of the pending segment. */
  readout: { length: number; angle: number; close: boolean } | null;
  /** Point being dragged (highlighted). */
  active: number | null;
}
