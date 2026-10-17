// Below the stitches: fabric inside the hoop and the adaptive grid.

import { memo } from 'react';
import { useApp } from '../app/context';
import { gridSteps, visibleRect } from '../lib/view';
import { currentHoop } from '../store/store';

export const CanvasBackground = memo(function CanvasBackground() {
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const showGrid = useApp((s) => s.showGrid);
  const fabricColor = useApp((s) => s.fabricColor);
  const hoop = useApp(currentHoop);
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

  const hw = hoop ? hoop.width / 2 : 0;
  const hh = hoop ? hoop.height / 2 : 0;
  const r = hoop ? Math.min(hw, hh) * 0.08 * zoom : 0;

  return (
    <svg className="k-canvas-bg" width={viewport.width} height={viewport.height} aria-hidden="true">
      {hoop && (
        <rect
          className="k-hoop-fabric"
          style={{ fill: fabricColor }}
          x={sx(-hw)}
          y={sy(-hh)}
          width={hoop.width * zoom}
          height={hoop.height * zoom}
          rx={r}
          ry={r}
        />
      )}
      {showGrid && <path className="k-grid-minor" d={minor} />}
      {showGrid && <path className="k-grid-major" d={major} />}
    </svg>
  );
});
