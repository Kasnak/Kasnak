// Canvas layer of the brushes (in CanvasOverlay): the strokes being drawn or applied, as wide
// translucent lines of the brush's width, and the brush circle at the pointer. World mm are drawn in
// screen space, so both follow the zoom.

import { memo } from 'react';
import type { Point } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { useBrush } from './state';
import { BRUSH_TOOLS } from './tools';

const LOOK = {
  paint: 'var(--selection)',
  erase: 'var(--danger)',
  path: 'var(--selection)',
} as const;

export const BrushLayer = memo(function BrushLayer({ toScreen }: { toScreen: (p: Point) => Point }) {
  const tool = useApp((s) => s.tool);
  const zoom = useApp((s) => s.view.zoom);
  const sim = useApp((s) => s.simulator.open);
  const size = useBrush((s) => s.size);
  const cursor = useBrush((s) => s.cursor);
  const strokes = useBrush((s) => s.strokes);
  if (sim || !BRUSH_TOOLS.has(tool)) return null;
  const at = cursor && Number.isFinite(cursor.x) ? toScreen(cursor) : null;
  return (
    <g className="k-brush-layer" pointerEvents="none">
      {strokes.map((s, i) => {
        const pts = (s.points.length > 1 ? s.points : [s.points[0], s.points[0]]).map(toScreen);
        const d = pts.map((p, j) => `${j ? 'L' : 'M'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join('');
        return <path key={i} className={`k-brush-stroke ${s.look}`} d={d} fill="none" stroke={s.color ?? LOOK[s.look]} strokeOpacity={0.45} strokeWidth={Math.max(1, 2 * s.r * zoom)} strokeLinecap="round" strokeLinejoin="round" />;
      })}
      {at && (
        <g className="k-brush-cursor">
          <circle cx={at.x} cy={at.y} r={Math.max(1.5, (size / 2) * zoom)} fill="none" stroke="var(--panel)" strokeWidth={3} strokeOpacity={0.8} />
          <circle cx={at.x} cy={at.y} r={Math.max(1.5, (size / 2) * zoom)} fill="none" stroke="var(--text)" strokeWidth={1.2} />
        </g>
      )}
    </g>
  );
});
