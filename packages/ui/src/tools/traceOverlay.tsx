// Overlay of the closed / open shape tools: a clean tracing line while placing points (no
// stitches unless the stitch-preview option asks for them). Drawn in screen space so the line,
// markers and labels stay crisp at any zoom:
//   placed path (halo + line), rubber band to the pending point (dashed), a faint closing hint,
//   square corner / round curve markers (a dot in the middle = explicit handle), explicit handles,
//   the pending point (diamond when snapped to an image edge, with a pull line from the pointer;
//   a ring around the first point when a click closes) and a length · angle readout.

import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Path, Point } from '@kasnak/engine-api';
import { mapPath, pathToSvg } from '../lib/bezier';
import { formatNum } from '../lib/format';
import { formatLength } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';
import type { TracePreview } from './traceModel';

export const TraceOverlay = memo(function TraceOverlay({
  preview,
  toScreen,
  locale,
  viewport,
}: {
  preview: TracePreview;
  toScreen: (p: Point) => Point;
  locale: string;
  viewport: { width: number; height: number };
}) {
  const { t } = useTranslation();
  const unit = useLengthUnit();
  const sPath = (p: Path) => pathToSvg(mapPath(p, toScreen));
  const d = preview.path.subpaths.length ? sPath(preview.path) : '';
  const pd = preview.pending ? sPath(preview.pending) : '';
  const cur = preview.cursor ? toScreen(preview.cursor) : null;
  const first = preview.points[0] ? toScreen(preview.points[0].p) : null;
  const rawS = preview.raw ? toScreen(preview.raw) : null;

  let label: { x: number; y: number; w: number; text: string; close: boolean } | null = null;
  if (cur && preview.readout) {
    const r = preview.readout;
    const text = r.close ? t('digitize.trace.close') : `${formatLength(r.length, unit, { locale, decimals: 1, withUnit: true })} · ${formatNum(r.angle, locale, 0)}°`;
    const w = text.length * 6.6 + 16;
    // Below-right of the pointer, flipped near the right / bottom edge.
    const x = cur.x + 16 + w > viewport.width ? cur.x - 16 - w : cur.x + 16;
    const y = cur.y + 18 + 22 > viewport.height ? cur.y - 18 - 22 : cur.y + 18;
    label = { x, y, w, text, close: r.close };
  }

  return (
    <g className="k-trace">
      {d && <path className="k-trace-halo" d={d} />}
      {d && <path className={`k-trace-path${preview.closed ? ' closed' : ''}`} d={d} />}
      {pd && <path className="k-trace-halo" d={pd} />}
      {pd && <path className="k-trace-pending" d={pd} />}
      {preview.closingHint && cur && first && <line className="k-trace-closing" x1={cur.x} y1={cur.y} x2={first.x} y2={first.y} />}
      {preview.handles.map(([a, b], i) => {
        const sa = toScreen(a);
        const sb = toScreen(b);
        return (
          <g key={`h${i}`}>
            <line className="k-handle-line" x1={sa.x} y1={sa.y} x2={sb.x} y2={sb.y} />
            <circle className="k-handle-dot" cx={sb.x} cy={sb.y} r={3.5} />
          </g>
        );
      })}
      {preview.points.map((pt, i) => {
        const s = toScreen(pt.p);
        const cls = `k-trace-node${preview.active === i ? ' active' : ''}${i === 0 ? ' first' : ''}`;
        if (!pt.curve) return <rect key={i} className={cls} x={s.x - 3.5} y={s.y - 3.5} width={7} height={7} />;
        return (
          <g key={i}>
            <circle className={`${cls} curve`} cx={s.x} cy={s.y} r={4} />
            {pt.explicit && <circle className="k-trace-node-dot" cx={s.x} cy={s.y} r={1.3} />}
          </g>
        );
      })}
      {preview.snap === 'close' && first && <circle className="k-trace-close-ring" cx={first.x} cy={first.y} r={9} />}
      {cur && preview.snap === 'edge' && (
        <g className="k-trace-snap">
          {rawS && Math.hypot(rawS.x - cur.x, rawS.y - cur.y) > 1.5 && <line x1={rawS.x} y1={rawS.y} x2={cur.x} y2={cur.y} />}
          <path d={`M${cur.x} ${cur.y - 5.5}L${cur.x + 5.5} ${cur.y}L${cur.x} ${cur.y + 5.5}L${cur.x - 5.5} ${cur.y}Z`} />
        </g>
      )}
      {cur && preview.snap === null && <circle className="k-trace-cursor" cx={cur.x} cy={cur.y} r={2.5} />}
      {label && (
        <g className={`k-trace-readout${label.close ? ' close' : ''}`}>
          <rect x={label.x} y={label.y} width={label.w} height={22} rx={6} />
          <text x={label.x + 8} y={label.y + 15}>
            {label.text}
          </text>
        </g>
      )}
    </g>
  );
});
