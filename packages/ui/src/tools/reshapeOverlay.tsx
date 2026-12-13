// Overlay of the Reshape tool (screen space): the edited outline, points (square = corner, round
// = curve; filled = selected), handles of the selected points, satin rungs with their ends, needle
// points of stitch-only objects, the hovered segment with the point a click adds, the box
// selection, the snap target and the sewing start (with direction) / end markers.

import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Path, Point } from '@kasnak/engine-api';
import { mapPath, pathToSvg } from '../lib/bezier';
import type { ReshapePreview } from './reshapeModel';
import { PIN_FLAG } from './reshapeTool';

/** Above this many visible needle points they are drawn as plain dots. */
const MAX_POINT_MARKS = 6000;

export const ReshapeOverlay = memo(function ReshapeOverlay({
  preview,
  toScreen,
  viewport,
}: {
  preview: ReshapePreview;
  toScreen: (p: Point) => Point;
  viewport: { width: number; height: number };
}) {
  const { t } = useTranslation();
  const sPath = (p: Path) => pathToSvg(mapPath(p, toScreen));
  const d = preview.path ? sPath(preview.path) : '';
  const inView = (s: Point) => s.x >= -8 && s.y >= -8 && s.x <= viewport.width + 8 && s.y <= viewport.height + 8;

  // Needle points: one path for all, one for the selected.
  let stitchD = '';
  let stitchSelD = '';
  if (preview.stitches.length) {
    const selected = new Set(preview.stitchSel);
    const screen = preview.stitches.map(toScreen);
    const visible = screen.filter(inView).length;
    const r = visible > MAX_POINT_MARKS ? 1 : 2.5;
    screen.forEach((s, i) => {
      if (inView(s) && !selected.has(i)) stitchD += `M${(s.x - r).toFixed(1)} ${(s.y - r).toFixed(1)}h${2 * r}v${2 * r}h${-2 * r}z`;
    });
    // selected ones are drawn bigger
    for (const i of preview.stitchSel) {
      const s = screen[i];
      if (s && inView(s)) stitchSelD += `M${(s.x - 3.5).toFixed(1)} ${(s.y - 3.5).toFixed(1)}h7v7h-7z`;
    }
  }

  const start = preview.start ? toScreen(preview.start.p) : null;
  const end = preview.end ? toScreen(preview.end.p) : null;

  return (
    <g className="k-reshape">
      {d && <path className="k-reshape-halo" d={d} />}
      {d && <path className="k-reshape-path" d={d} />}
      {preview.hoverSeg && <path className="k-reshape-hover" d={sPath(preview.hoverSeg)} />}
      {preview.rungs.map((r, i) => {
        const a = toScreen(r.a);
        const b = toScreen(r.b);
        return (
          <g key={`r${i}`}>
            <line className={`k-reshape-rung${r.selA && r.selB ? ' selected' : ''}`} x1={a.x} y1={a.y} x2={b.x} y2={b.y} />
            <circle className={`k-reshape-rung-end${r.selA ? ' selected' : ''}`} cx={a.x} cy={a.y} r={3.5} />
            <circle className={`k-reshape-rung-end${r.selB ? ' selected' : ''}`} cx={b.x} cy={b.y} r={3.5} />
          </g>
        );
      })}
      {preview.angleLines.map((r, i) => {
        const a = toScreen(r.a);
        const b = toScreen(r.b);
        return (
          <g key={`g${i}`}>
            <line className={`k-reshape-angle${r.selA && r.selB ? ' selected' : ''}`} x1={a.x} y1={a.y} x2={b.x} y2={b.y} />
            <circle className={`k-reshape-angle-end${r.selA ? ' selected' : ''}`} cx={a.x} cy={a.y} r={3.5} />
            <circle className={`k-reshape-angle-end${r.selB ? ' selected' : ''}`} cx={b.x} cy={b.y} r={3.5} />
          </g>
        );
      })}
      {stitchD && <path className="k-reshape-stitch" d={stitchD} />}
      {stitchSelD && <path className="k-reshape-stitch selected" d={stitchSelD} />}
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
      {preview.nodes.map((n, i) => {
        const s = toScreen(n.p);
        if (!inView(s)) return null;
        const cls = `k-reshape-node${n.selected ? ' selected' : ''}${n.first ? ' first' : ''}`;
        return n.curve ? (
          <circle key={i} className={`${cls} curve`} cx={s.x} cy={s.y} r={4.2} />
        ) : (
          <rect key={i} className={cls} x={s.x - 3.8} y={s.y - 3.8} width={7.6} height={7.6} />
        );
      })}
      {/* shaping builders: round-corner handles (drag into the corner) and the radius */}
      {preview.corners?.map((cn, i) => {
        const s = toScreen(cn.p);
        const r = preview.cornerSize ?? 4.5;
        const k = r * 0.45;
        return (
          <g key={`c${i}`} className={`k-corner-handle${cn.active ? ' active' : ''}`}>
            <circle cx={s.x} cy={s.y} r={r} />
            <path d={`M${s.x - k} ${s.y + k}V${s.y}Q${s.x - k} ${s.y - k} ${s.x} ${s.y - k}H${s.x + k}`} />
          </g>
        );
      })}
      {preview.cornerLabel &&
        (() => {
          const s = toScreen(preview.cornerLabel.p);
          const w = preview.cornerLabel.text.length * 6.4 + 16;
          return (
            <g className="k-trace-readout">
              <rect x={s.x + 12} y={s.y - 11} width={w} height={22} rx={6} />
              <text x={s.x + 20} y={s.y + 4}>
                {preview.cornerLabel.text}
              </text>
            </g>
          );
        })()}
      {preview.hoverPoint &&
        (() => {
          const s = toScreen(preview.hoverPoint);
          return (
            <g className="k-reshape-add">
              <circle cx={s.x} cy={s.y} r={4.5} />
              <path d={`M${s.x - 2.5} ${s.y}H${s.x + 2.5}M${s.x} ${s.y - 2.5}V${s.y + 2.5}`} />
            </g>
          );
        })()}
      {preview.snap &&
        (() => {
          const s = toScreen(preview.snap.p);
          return preview.snap.kind === 'edge' ? (
            <path className="k-reshape-snap" d={`M${s.x} ${s.y - 7}L${s.x + 7} ${s.y}L${s.x} ${s.y + 7}L${s.x - 7} ${s.y}Z`} />
          ) : (
            <circle className="k-reshape-snap" cx={s.x} cy={s.y} r={8} />
          );
        })()}
      {preview.marquee &&
        (() => {
          const a = toScreen(preview.marquee.min);
          const b = toScreen(preview.marquee.max);
          return <rect className="k-marquee-screen" x={a.x} y={a.y} width={b.x - a.x} height={b.y - a.y} />;
        })()}
      {end && (
        <g className={`k-reshape-end${preview.end?.pinned ? ' pinned' : ''}`} transform={`translate(${end.x} ${end.y})`}>
          <title>{t('nodes.exitMark')}</title>
          <circle className="k-reshape-pin-dot" r={2.5} />
          <line className="k-reshape-pin-leader" x1={0} y1={0} x2={PIN_FLAG.exit.x} y2={PIN_FLAG.exit.y} />
          <rect x={PIN_FLAG.exit.x - 5} y={PIN_FLAG.exit.y - 5} width={10} height={10} rx={2} />
        </g>
      )}
      {start && (
        <g className={`k-reshape-start${preview.start?.pinned ? ' pinned' : ''}`} transform={`translate(${start.x} ${start.y})`}>
          <title>{t('nodes.entryMark')}</title>
          {preview.start?.dir && (
            <path
              className="k-reshape-dir"
              d={(() => {
                const dx = preview.start.dir.x;
                const dy = preview.start.dir.y;
                const tip = { x: dx * 22, y: dy * 22 };
                const bx = dx * 14;
                const by = dy * 14;
                return `M${dx * 7} ${dy * 7}L${tip.x} ${tip.y}M${tip.x} ${tip.y}L${bx - dy * 5} ${by + dx * 5}M${tip.x} ${tip.y}L${bx + dy * 5} ${by - dx * 5}`;
              })()}
            />
          )}
          <circle className="k-reshape-pin-dot" r={2.5} />
          <line className="k-reshape-pin-leader" x1={0} y1={0} x2={PIN_FLAG.entry.x} y2={PIN_FLAG.entry.y} />
          <circle cx={PIN_FLAG.entry.x} cy={PIN_FLAG.entry.y} r={5.5} />
        </g>
      )}
      {preview.note &&
        preview.noteAt &&
        (() => {
          const s = toScreen(preview.noteAt);
          const text = t(preview.note);
          const w = text.length * 6.4 + 16;
          return (
            <g className="k-trace-readout">
              <rect x={s.x - w / 2} y={s.y + 12} width={w} height={22} rx={6} />
              <text x={s.x - w / 2 + 8} y={s.y + 27}>
                {text}
              </text>
            </g>
          );
        })()}
    </g>
  );
});
