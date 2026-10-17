// Top and left rulers in millimetres (origin = hoop centre).

import { memo } from 'react';
import { useApp } from '../app/context';
import { gridSteps, visibleRect } from '../lib/view';

export const RULER_SIZE = 20;

export const Rulers = memo(function Rulers() {
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const { zoom } = view;
  const { minor, major } = gridSteps(zoom, 8);
  const labelStep = major * (major * zoom < 50 ? 2 : 1);
  const vis = visibleRect(view, viewport);
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;

  const ticks = (from: number, to: number) => {
    const out: { v: number; major: boolean; label: boolean }[] = [];
    const start = Math.floor(from / minor) * minor;
    for (let v = start; v <= to; v += minor) {
      const isMajor = Math.abs(v / major - Math.round(v / major)) < 1e-6;
      const isLabel = Math.abs(v / labelStep - Math.round(v / labelStep)) < 1e-6;
      out.push({ v: Math.round(v * 1000) / 1000, major: isMajor, label: isLabel });
      if (out.length > 600) break;
    }
    return out;
  };

  const xt = ticks(vis.min.x, vis.max.x);
  const yt = ticks(vis.min.y, vis.max.y);
  let xd = '';
  for (const tk of xt) {
    const x = Math.round(tk.v * zoom + tx) + 0.5;
    const h = tk.major ? 8 : 4;
    xd += `M${x} ${RULER_SIZE}V${RULER_SIZE - h}`;
  }
  let yd = '';
  for (const tk of yt) {
    const y = Math.round(tk.v * zoom + ty) + 0.5;
    const w = tk.major ? 8 : 4;
    yd += `M${RULER_SIZE} ${y}H${RULER_SIZE - w}`;
  }

  return (
    // Decoration only: screen readers skip the ruler numbers (UX F29).
    <div className="k-rulers" aria-hidden="true">
      <svg className="k-ruler k-ruler-top" width={viewport.width} height={RULER_SIZE} aria-hidden="true">
        <rect width={viewport.width} height={RULER_SIZE} className="k-ruler-bg" />
        <path d={xd} className="k-ruler-ticks" />
        {xt
          .filter((tk) => tk.label)
          .map((tk) => (
            <text key={tk.v} x={tk.v * zoom + tx + 3} y={10} className="k-ruler-label">
              {tk.v}
            </text>
          ))}
      </svg>
      <svg className="k-ruler k-ruler-left" width={RULER_SIZE} height={viewport.height} aria-hidden="true">
        <rect width={RULER_SIZE} height={viewport.height} className="k-ruler-bg" />
        <path d={yd} className="k-ruler-ticks" />
        {yt
          .filter((tk) => tk.label)
          .map((tk) => (
            <text
              key={tk.v}
              x={10}
              y={tk.v * zoom + ty + 3}
              className="k-ruler-label"
              transform={`rotate(-90 10 ${tk.v * zoom + ty + 3})`}
            >
              {tk.v}
            </text>
          ))}
      </svg>
      <div className="k-ruler-corner" />
    </div>
  );
});
