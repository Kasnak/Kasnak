// Draws a MarksPreview (tools/marks.ts) in screen space, plus the always-on K1 canvas layer:
// guides (CV-05) and the guide being dragged, snap hints (CV-06), the design start / end points
// (SQ-11), corner-radius handles of a selected rectangle (IN-02), the end points a line tool can
// continue from (IN-13) and the angle lines of the selected object (IN-09).

import { memo, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Path, Point } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { mapPath, pathToSvg } from '../lib/bezier';
import { formatLength } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';
import type { MarksPreview } from './marks';
import { continuableEnds } from './continuePath';
import { radiusHandles, selectedRoundedRect } from './roundedRect';
import { angleLinesOf } from './angleLines';
import { SmartGuides } from '../draw/SmartGuides';

type ToScreen = (p: Point) => Point;

export const MarksOverlay = memo(function MarksOverlay({ marks, toScreen }: { marks: MarksPreview; toScreen: ToScreen }) {
  const sPath = (p: Path, closed?: boolean) => pathToSvg(mapPath(closed ? { subpaths: p.subpaths.map((sp) => ({ ...sp, closed: true })) } : p, toScreen));
  return (
    <g className="k-marks">
      {marks.paths?.map((p, i) => <path key={`p${i}`} className={p.cls} d={sPath(p.path, p.closed)} />)}
      {marks.polylines?.map((l, i) => {
        const pts = l.points.map(toScreen);
        const d = pts.map((p, j) => `${j ? 'L' : 'M'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join('') + (l.closed ? 'Z' : '');
        return <path key={`l${i}`} className={l.cls} d={d} />;
      })}
      {marks.lines?.map((l, i) => {
        const a = toScreen(l.a);
        const b = toScreen(l.b);
        return <line key={`s${i}`} className={l.cls} x1={a.x} y1={a.y} x2={b.x} y2={b.y} />;
      })}
      {marks.dots?.map((d, i) => {
        const s = toScreen(d.p);
        const r = d.r ?? 4;
        if (d.shape === 'square') return <rect key={`d${i}`} className={d.cls} x={s.x - r} y={s.y - r} width={2 * r} height={2 * r} />;
        if (d.shape === 'diamond') return <path key={`d${i}`} className={d.cls} d={`M${s.x} ${s.y - r}L${s.x + r} ${s.y}L${s.x} ${s.y + r}L${s.x - r} ${s.y}Z`} />;
        return <circle key={`d${i}`} className={d.cls} cx={s.x} cy={s.y} r={r} />;
      })}
      {marks.labels?.map((l, i) => {
        const s = toScreen(l.p);
        const w = l.text.length * 6.6 + 16 + (l.swatch ? 18 : 0);
        return (
          <g key={`t${i}`} className={`k-marks-label${l.cls ? ` ${l.cls}` : ''}`}>
            <rect x={s.x + 12} y={s.y + 12} width={w} height={22} rx={6} />
            {l.swatch && <rect className="k-marks-swatch" x={s.x + 18} y={s.y + 17} width={12} height={12} rx={3} style={{ fill: l.swatch }} />}
            <text x={s.x + 20 + (l.swatch ? 18 : 0)} y={s.y + 27}>
              {l.text}
            </text>
          </g>
        );
      })}
    </g>
  );
});

/** Guides, snap hints, design anchors, radius handles, continue points, angle lines. */
export const K1Layer = memo(function K1Layer({ toScreen, viewport }: { toScreen: ToScreen; viewport: { width: number; height: number } }) {
  const { i18n, t } = useTranslation();
  const unit = useLengthUnit();
  const guides = useApp((s) => s.design?.guides);
  const drag = useApp((s) => s.guideDrag);
  const hint = useApp((s) => s.snapHint);
  const settings = useApp((s) => s.design?.settings);
  const tool = useApp((s) => s.tool);
  const sim = useApp((s) => s.simulator.open);
  const design = useApp((s) => s.design);
  const selection = useApp((s) => s.selection);
  const dragging = useApp((s) => s.dragTransform !== null);
  useApp((s) => s.view);
  const rr = useMemo(() => (tool === 'select' && !dragging ? selectedRoundedRect({ design, selection }) : null), [design, selection, tool, dragging]);
  const ends = useMemo(() => continuableEnds({ design, selection, tool }), [design, selection, tool]);
  const angleLines = useMemo(() => angleLinesOf({ design, selection, tool }), [design, selection, tool]);
  if (sim) return null;
  const vline = (x: number, cls: string, key: string) => {
    const s = toScreen({ x, y: 0 });
    return <line key={key} className={cls} x1={s.x} y1={0} x2={s.x} y2={viewport.height} />;
  };
  const hline = (y: number, cls: string, key: string) => {
    const s = toScreen({ x: 0, y });
    return <line key={key} className={cls} x1={0} y1={s.y} x2={viewport.width} y2={s.y} />;
  };
  const anchor = (a: NonNullable<typeof settings>['start'], which: 'start' | 'end') => {
    if (!a || a.type === 'auto') return null;
    const s = toScreen(a.type === 'point' ? a.at : { x: 0, y: 0 });
    return (
      <g key={which} className={`k-design-anchor ${which}`} transform={`translate(${s.x} ${s.y})`}>
        <title>{t(which === 'start' ? 'canvasK1.designStart' : 'canvasK1.designEnd')}</title>
        <circle r={7} />
        <text y={3.5} textAnchor="middle">
          {which === 'start' ? 'S' : 'E'}
        </text>
      </g>
    );
  };
  return (
    <g className="k-k1">
      {guides?.map((g, i) =>
        drag?.index === i ? null : g.orientation === 'vertical' ? vline(g.position, 'k-guide', `g${i}`) : hline(g.position, 'k-guide', `g${i}`),
      )}
      {drag &&
        (() => {
          const cls = `k-guide dragging${drag.remove ? ' remove' : ''}`;
          const line = drag.orientation === 'vertical' ? vline(drag.position, cls, 'gd') : hline(drag.position, cls, 'gd');
          const at = toScreen(drag.orientation === 'vertical' ? { x: drag.position, y: 0 } : { x: 0, y: drag.position });
          const label = drag.remove && drag.index !== null ? t('canvasK1.guideRemove') : formatLength(drag.position, unit, { locale: i18n.language, decimals: 2, withUnit: true });
          const lx = drag.orientation === 'vertical' ? at.x + 8 : 28;
          const ly = drag.orientation === 'vertical' ? 30 : at.y - 26;
          return (
            <>
              {line}
              {!(drag.remove && drag.index === null) && (
                <g className="k-guide-label">
                  <rect x={lx} y={ly} width={label.length * 6.6 + 14} height={20} rx={5} />
                  <text x={lx + 7} y={ly + 14}>
                    {label}
                  </text>
                </g>
              )}
            </>
          );
        })()}
      {hint?.x && vline(hint.x.at, `k-snap-line ${hint.x.kind}`, 'sx')}
      {hint?.y && hline(hint.y.at, `k-snap-line ${hint.y.kind}`, 'sy')}
      {hint?.smart && <SmartGuides hint={hint.smart} toScreen={toScreen} />}
      {hint?.point &&
        (() => {
          const s = toScreen(hint.point.p);
          return hint.point.kind === 'centre' || hint.point.kind === 'hoop' ? (
            <path className="k-snap-mark" d={`M${s.x - 6} ${s.y}H${s.x + 6}M${s.x} ${s.y - 6}V${s.y + 6}`} />
          ) : (
            <rect className="k-snap-mark" x={s.x - 5} y={s.y - 5} width={10} height={10} />
          );
        })()}
      {angleLines.map((l, i) => {
        const a = toScreen(l[0]);
        const b = toScreen(l[1]);
        return <line key={`al${i}`} className="k-angle-line-mark" x1={a.x} y1={a.y} x2={b.x} y2={b.y} />;
      })}
      {rr &&
        tool === 'select' &&
        radiusHandles(rr, toScreen).map((h, i) => <circle key={`rh${i}`} className="k-radius-handle" cx={h.screen.x} cy={h.screen.y} r={4.5} />)}
      {ends.map((p, i) => {
        const s = toScreen(p);
        return <circle key={`ce${i}`} className="k-continue-end" cx={s.x} cy={s.y} r={6} />;
      })}
      {settings && anchor(settings.start, 'start')}
      {settings && anchor(settings.end, 'end')}
    </g>
  );
});
