// ui-elements (K4): canvas overlay layer — a thin dashed outline of the frame or monogram being
// previewed (its box in design mm, set by the frame / monogram panels), so the new parts are easy to
// find among the design's stitches. Mounted by canvas/CanvasOverlay.tsx (screen coordinates).

import type { Point } from '@kasnak/engine-api';
import { useElements } from './state';

export function ElementsLayer({ toScreen }: { toScreen: (p: Point) => Point }) {
  const box = useElements((s) => s.previewBox);
  if (!box) return null;
  const a = toScreen(box.min);
  const b = toScreen(box.max);
  const pad = 3;
  const x = Math.min(a.x, b.x) - pad;
  const y = Math.min(a.y, b.y) - pad;
  return (
    <g className="k-el-preview" aria-hidden>
      <rect className="k-el-preview-box" x={x} y={y} width={Math.abs(b.x - a.x) + 2 * pad} height={Math.abs(b.y - a.y) + 2 * pad} rx={3} />
    </g>
  );
}
