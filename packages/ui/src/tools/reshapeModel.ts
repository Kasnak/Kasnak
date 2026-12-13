// Overlay data of the Reshape tool (store `toolPreview` kind 'reshape'), world mm.

import type { Path, Point, Rect } from '@kasnak/engine-api';

export interface ReshapeNodeMark {
  p: Point;
  curve: boolean;
  selected: boolean;
  /** First node of an open subpath (where a line starts). */
  first: boolean;
}

export interface ReshapePreview {
  kind: 'reshape';
  /** Outline being edited (path subpaths, both satin rails, or a text's baseline). */
  path: Path | null;
  nodes: ReshapeNodeMark[];
  /** Handles of the selected nodes: [node, handle]. */
  handles: [Point, Point][];
  /** Satin column rungs (stitch direction) with their end selection. */
  rungs: { a: Point; b: Point; selA: boolean; selB: boolean }[];
  /** Angle lines (IN-09) with their end selection. */
  angleLines: { a: Point; b: Point; selA: boolean; selB: boolean }[];
  /** Stitch-only objects: needle points (world) and which are selected. */
  stitches: Point[];
  stitchSel: number[];
  /** Hovered segment (click adds a point, drag bends) and the point a click would add. */
  hoverSeg: Path | null;
  hoverPoint: Point | null;
  /** Box selection in progress. */
  marquee: Rect | null;
  /** Where the dragged point snapped to (tracing-image edge or another node). */
  snap: { p: Point; kind: 'edge' | 'node' } | null;
  /** Sewing start / end (entry / exit; pinned or where the stitches start / end) and start direction. */
  start: { p: Point; dir: Point | null; pinned: boolean } | null;
  end: { p: Point; pinned: boolean } | null;
  /** i18n key of a note shown near the object (e.g. text without a path baseline). */
  note: string | null;
  noteAt: Point | null;
  /** Round-corner handles of the sharp corners (builders/roundCorners.ts), their size (px) and the radius being dragged. */
  corners?: { p: Point; active: boolean }[];
  cornerSize?: number;
  cornerLabel?: { p: Point; text: string } | null;
}
