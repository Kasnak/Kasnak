// SVG overlay above the stitches: hoop outline, selection/hover outlines, bounding box with
// scale + rotate handles, fill-angle handle, tool previews, warnings and the simulator needle.

import { memo, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Affine, Point, Polyline } from '@kasnak/engine-api';
import { useApp, useAppShallow } from '../app/context';
import { pathToSvg, polylinesToSvg } from '../lib/bezier';
import { formatNum } from '../lib/format';
import { worldToScreen } from '../lib/view';
import { decodeBuffer, positionAt } from '../lib/stitchBuffer';
import { currentHoop } from '../store/store';
import { angleHandle, angleObject, applyToPoint, computeSelectionBox, handlePoints, pinnedObject } from '../tools/handles';

const svgMatrix = (m: Affine) => `matrix(${m.join(' ')})`;

const Outline = memo(function Outline({ lines, className }: { lines: Polyline[]; className: string }) {
  const d = useMemo(() => polylinesToSvg(lines), [lines]);
  return <path className={className} d={d} vectorEffect="non-scaling-stroke" />;
});

export const CanvasOverlay = memo(function CanvasOverlay() {
  const { t, i18n } = useTranslation();
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const hoop = useApp(currentHoop);
  const selection = useApp((s) => s.selection);
  const hover = useApp((s) => s.hover);
  const outlines = useApp((s) => s.outlines);
  const dragTransform = useApp((s) => s.dragTransform);
  const preview = useApp((s) => s.toolPreview);
  const tool = useApp((s) => s.tool);
  const simulatorOpen = useApp((s) => s.simulator.open);
  const bounds = useApp((s) => s.bounds);
  const box = useMemo(() => computeSelectionBox(selection, bounds, dragTransform), [selection, bounds, dragTransform]);
  const lockedSel = useAppShallow((s) => s.design?.objects.filter((o) => o.locked && s.selection.includes(o.id)).map((o) => o.id) ?? []);
  const dragAngle = useApp((s) => s.dragAngle);
  const angleObj = useApp((s) => (s.tool === 'select' ? angleObject(s) : null));
  const warnings = useApp((s) => s.warnings);
  const pinObj = useApp((s) => (s.tool === 'select' ? pinnedObject(s) : null));
  const dragPin = useApp((s) => s.dragPin);

  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const world = `matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`;
  const toScreen = (p: Point) => worldToScreen(view, viewport, p);

  const hw = hoop ? hoop.width / 2 : 0;
  const hh = hoop ? hoop.height / 2 : 0;
  const r = hoop ? Math.min(hw, hh) * 0.08 : 0;

  const showHandles = tool === 'select' && box && selection.length > 0 && lockedSel.length < selection.length && !simulatorOpen;
  const smin = box ? toScreen(box.min) : null;
  const smax = box ? toScreen(box.max) : null;
  const ah = !simulatorOpen ? angleHandle(angleObj, bounds, dragTransform, dragAngle, toScreen) : null;

  return (
    <svg className="k-canvas-overlay" width={viewport.width} height={viewport.height} aria-hidden="true">
      <g transform={world}>
        {hoop && (
          <>
            <rect
              className="k-hoop-outline"
              x={-hw}
              y={-hh}
              width={hoop.width}
              height={hoop.height}
              rx={r}
              ry={r}
              vectorEffect="non-scaling-stroke"
            />
            <path className="k-hoop-center" d={`M${-3} 0H3M0 ${-3}V3`} vectorEffect="non-scaling-stroke" />
          </>
        )}
        {hover && !selection.includes(hover) && outlines[hover] && tool === 'select' && (
          <Outline lines={outlines[hover]} className="k-outline-hover" />
        )}
        {!simulatorOpen && (
          <g transform={dragTransform ? svgMatrix(dragTransform) : undefined}>
            {selection.map((id) =>
              outlines[id] ? (
                <Outline key={id} lines={outlines[id]} className={lockedSel.includes(id) ? 'k-outline-locked' : 'k-outline-selected'} />
              ) : null,
            )}
          </g>
        )}
        {preview?.kind === 'path' && (
          <path
            className={preview.editing ? 'k-preview-edit' : 'k-preview-path'}
            d={pathToSvg(preview.closed ? { subpaths: preview.path.subpaths.map((sp) => ({ ...sp, closed: true })) } : preview.path)}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {preview?.kind === 'polyline' && (
          <path
            className="k-preview-path"
            d={polylinesToSvg([{ points: preview.points, closed: preview.closed }])}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {preview?.kind === 'marquee' && (
          <rect
            className="k-marquee"
            x={preview.rect.min.x}
            y={preview.rect.min.y}
            width={preview.rect.max.x - preview.rect.min.x}
            height={preview.rect.max.y - preview.rect.min.y}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {preview?.kind === 'measure' && (
          <line
            className="k-measure"
            x1={preview.a.x}
            y1={preview.a.y}
            x2={preview.b.x}
            y2={preview.b.y}
            vectorEffect="non-scaling-stroke"
          />
        )}
      </g>

      {/* screen-space decorations */}
      {preview?.kind === 'path' &&
        preview.handles?.map(([a, b], i) => {
          const sa = toScreen(a);
          const sb = toScreen(b);
          return (
            <g key={`h${i}`}>
              <line className="k-handle-line" x1={sa.x} y1={sa.y} x2={sb.x} y2={sb.y} />
              <circle className="k-handle-dot" cx={sb.x} cy={sb.y} r={3.5} />
            </g>
          );
        })}
      {preview?.kind === 'path' &&
        preview.nodes?.map((p, i) => {
          const sp = toScreen(p);
          const active = preview.active && Math.abs(preview.active.x - p.x) < 1e-9 && Math.abs(preview.active.y - p.y) < 1e-9;
          return <rect key={`n${i}`} className={active ? 'k-node active' : 'k-node'} x={sp.x - 4} y={sp.y - 4} width={8} height={8} />;
        })}
      {preview?.kind === 'measure' && <MeasureLabel a={preview.a} b={preview.b} toScreen={toScreen} locale={i18n.language} />}

      {showHandles && smin && smax && (
        <g className="k-selection-box">
          <rect
            className="k-bbox"
            x={smin.x - 0.5}
            y={smin.y - 0.5}
            width={Math.max(1, smax.x - smin.x + 1)}
            height={Math.max(1, smax.y - smin.y + 1)}
          />
          <line className="k-rotate-stem" x1={(smin.x + smax.x) / 2} y1={smin.y} x2={(smin.x + smax.x) / 2} y2={smin.y - 26} />
          {handlePoints(smin, smax).map((h) =>
            h.id === 'rotate' ? (
              <circle key={h.id} className="k-rotate-handle" cx={h.p.x} cy={h.p.y} r={5} />
            ) : (
              <rect key={h.id} className="k-scale-handle" x={h.p.x - 4} y={h.p.y - 4} width={8} height={8} rx={1.5} />
            ),
          )}
          {box &&
            (() => {
              const label = `${formatNum(box.max.x - box.min.x, i18n.language)} × ${formatNum(box.max.y - box.min.y, i18n.language)} ${t('units.mm')}`;
              const w = label.length * 6.4 + 12;
              const cx = (smin.x + smax.x) / 2;
              const y = smax.y + 12;
              return (
                <g className="k-size-label">
                  <rect x={cx - w / 2} y={y} width={w} height={18} rx={9} />
                  <text x={cx} y={y + 12.5} textAnchor="middle">
                    {label}
                  </text>
                </g>
              );
            })()}
        </g>
      )}
      {ah && (
        <g className={`k-angle-handle${ah.auto ? " auto" : ""}`}>
          {(() => {
            const c = toScreen(ah.center);
            return (
              <>
                <line className="k-angle-line" x1={c.x - (ah.knob.x - c.x)} y1={c.y - (ah.knob.y - c.y)} x2={ah.knob.x} y2={ah.knob.y} />
                <circle className="k-angle-center" cx={c.x} cy={c.y} r={3} />
                <circle className="k-angle-knob" cx={ah.knob.x} cy={ah.knob.y} r={6} />
                <text className="k-angle-label" x={ah.knob.x + 10} y={ah.knob.y - 8}>
                  {ah.auto ? t('angle.auto') : `${Math.round(ah.angle)}°`}
                </text>
              </>
            );
          })()}
        </g>
      )}
      {!simulatorOpen && <WarningMarkers warnings={warnings} toScreen={toScreen} />}
      {pinObj && !simulatorOpen &&
        (['entry', 'exit'] as const).map((which) => {
          const base = dragPin?.which === which ? dragPin.p : pinObj[which];
          if (!base) return null;
          const p = toScreen(dragPin?.which === which ? base : applyToPoint(dragTransform, base));
          return which === 'entry' ? (
            <circle key={which} className="k-pin entry" cx={p.x} cy={p.y} r={6} />
          ) : (
            <rect key={which} className="k-pin exit" x={p.x - 5.5} y={p.y - 5.5} width={11} height={11} rx={2} />
          );
        })}
      {simulatorOpen && <NeedleMarker toScreen={toScreen} />}
    </svg>
  );
});

function MeasureLabel({ a, b, toScreen, locale }: { a: Point; b: Point; toScreen: (p: Point) => Point; locale: string }) {
  const { t } = useTranslation();
  const len = Math.hypot(b.x - a.x, b.y - a.y);
  const ang = (Math.atan2(-(b.y - a.y), b.x - a.x) * 180) / Math.PI;
  const sb = toScreen(b);
  return (
    <g className="k-measure-label">
      <rect x={sb.x + 10} y={sb.y + 8} width={150} height={22} rx={6} />
      <text x={sb.x + 18} y={sb.y + 23}>
        {formatNum(len, locale, 2)} {t('units.mm')} · {formatNum(ang, locale, 1)}°
      </text>
    </g>
  );
}

function WarningMarkers({
  warnings,
  toScreen,
}: {
  warnings: { position: Point | null; severity: string; object: string | null }[];
  toScreen: (p: Point) => Point;
}) {
  // One marker per object (the first, most important one) keeps the canvas readable.
  const seen = new Set<string>();
  const pts = warnings
    .filter((w) => {
      if (!w.position || w.severity === 'info') return false;
      if (!w.object) return true;
      if (seen.has(w.object)) return false;
      seen.add(w.object);
      return true;
    })
    .slice(0, 30);
  if (!pts.length) return null;
  return (
    <g className="k-warning-markers">
      {pts.map((w, i) => {
        const p = toScreen(w.position!);
        return (
          <g key={i} transform={`translate(${p.x} ${p.y})`} className={`k-warning-marker ${w.severity}`}>
            <path d="M0 -9 L8 5 L-8 5 Z" />
            <text y={3.5} textAnchor="middle">
              !
            </text>
          </g>
        );
      })}
    </g>
  );
}

function NeedleMarker({ toScreen }: { toScreen: (p: Point) => Point }) {
  const pattern = useApp((s) => s.pattern);
  const progress = useApp((s) => s.simulator.progress);
  const decoded = useMemo(() => (pattern ? decodeBuffer(pattern.buffer) : null), [pattern]);
  if (!decoded) return null;
  const p = positionAt(decoded, progress);
  if (!p) return null;
  const s = toScreen(p);
  return (
    <g className="k-needle" transform={`translate(${s.x} ${s.y})`}>
      <circle r={7} />
      <path d="M-11 0H-4M4 0H11M0 -11V-4M0 4V11" />
    </g>
  );
}
