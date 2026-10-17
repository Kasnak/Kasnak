// Below the stitches: fabric inside the hoop, the tracing image (D-36) and the adaptive grid.

import { memo, useMemo } from 'react';
import { decodeBuffer, stitchPath } from '../lib/stitchBuffer';
import { useApp } from '../app/context';
import { gridSteps, visibleRect } from '../lib/view';
import { currentHoop } from '../store/store';
import { hoopFrameMargin } from './CanvasOverlay';

export const CanvasBackground = memo(function CanvasBackground() {
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const showGrid = useApp((s) => s.showGrid);
  const fabricColor = useApp((s) => s.fabricColor);
  const hoop = useApp(currentHoop);
  const backdrop = useApp((s) => s.backdropDrag ?? s.design?.backdrop ?? null);
  const image = useApp((s) => s.backdropImage);
  const simulator = useApp((s) => s.simulator.open);
  const pattern = useApp((s) => (s.simulator.open ? s.pattern : null));
  const ghost = useMemo(() => (pattern ? stitchPath(decodeBuffer(pattern.buffer)) : ''), [pattern]);
  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const sx = (x: number) => x * zoom + tx;
  const sy = (y: number) => y * zoom + ty;

  let minor = '';
  let major = '';
  if (showGrid) {
    const { minor: step, major: majorStep } = gridSteps(zoom, 12);
    const vis = visibleRect(view, viewport);
    const x0 = Math.floor(vis.min.x / step) * step;
    const y0 = Math.floor(vis.min.y / step) * step;
    const isMajor = (v: number) => Math.abs(v / majorStep - Math.round(v / majorStep)) < 1e-6;
    for (let x = x0; x <= vis.max.x; x += step) {
      const px = Math.round(sx(x)) + 0.5;
      const seg = `M${px} 0V${viewport.height}`;
      if (isMajor(x)) major += seg;
      else minor += seg;
    }
    for (let y = y0; y <= vis.max.y; y += step) {
      const py = Math.round(sy(y)) + 0.5;
      const seg = `M0 ${py}H${viewport.width}`;
      if (isMajor(y)) major += seg;
      else minor += seg;
    }
  }

  const fm = hoop ? hoopFrameMargin(hoop) : 0;
  const hw = hoop ? hoop.width / 2 + fm : 0;
  const hh = hoop ? hoop.height / 2 + fm : 0;
  const r = hoop ? (Math.min(hoop.width, hoop.height) / 2) * 0.08 * zoom + fm * zoom : 0;

  return (
    <svg className="k-canvas-bg" width={viewport.width} height={viewport.height} aria-hidden="true">
      {hoop && (
        <rect
          className="k-hoop-fabric"
          style={{ fill: fabricColor }}
          x={sx(-hw)}
          y={sy(-hh)}
          width={2 * hw * zoom}
          height={2 * hh * zoom}
          rx={r}
          ry={r}
        />
      )}
      {backdrop && backdrop.visible && image && image.asset === backdrop.asset && image.url && (
        <image
          className="k-backdrop"
          href={image.url}
          x={-backdrop.width / 2}
          y={-backdrop.height / 2}
          width={backdrop.width}
          height={backdrop.height}
          preserveAspectRatio="none"
          opacity={backdrop.opacity}
          transform={`translate(${sx(backdrop.center.x)} ${sy(backdrop.center.y)}) scale(${zoom}) rotate(${backdrop.rotation_deg})`}
        />
      )}
      {showGrid && <path className="k-grid-minor" d={minor} />}
      {showGrid && <path className="k-grid-major" d={major} />}
      {simulator && ghost && (
        <path className="k-sim-ghost" d={ghost} transform={`matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`} vectorEffect="non-scaling-stroke" />
      )}
    </svg>
  );
});
