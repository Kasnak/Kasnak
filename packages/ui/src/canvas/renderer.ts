// Stitch layer factory: @kasnak/renderer (WebGL2, Canvas2D fallback, inert in jsdom).
// Kept as a single import point so tests and the canvas share one place to swap it.

import { createStitchRenderer, type KasnakStitchRenderer } from '@kasnak/renderer';

export type StitchRenderer = KasnakStitchRenderer;

export function createRenderer(canvas: HTMLCanvasElement): StitchRenderer {
  return createStitchRenderer(canvas);
}
