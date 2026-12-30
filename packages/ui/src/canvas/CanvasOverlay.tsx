// SVG overlay above the stitches: hoop outline, selection/hover outlines, bounding box with
// scale + rotate handles, fill-angle handle, tool previews, warnings and the simulator trim flash.

import { memo, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Affine, Point, Polyline } from '@kasnak/engine-api';
import { useApp, useAppShallow } from '../app/context';
import { pathToSvg, polylinesToSvg } from '../lib/bezier';
import { formatNum } from '../lib/format';
import { worldToScreen } from '../lib/view';
import { decodeBuffer, outOfFieldPath } from '../lib/stitchBuffer';
import { Scissors } from 'lucide-react';
import { currentHoop } from '../store/store';
import { angleHandle, angleObject, applyToPoint, backdropHandles, computeSelectionBox, handlePoints, pinnedObject } from '../tools/handles';
import { manualSegments } from '../tools/digitizeTools';
import { reverseNodes } from '../tools/continuePath';
import { TraceOverlay } from '../tools/traceOverlay';
import { ReshapeOverlay } from '../tools/reshapeOverlay';
import { OvalHoop } from '../shell/OvalHoop'; // ui-shell (HO-03)
import { HoopingOverlay, useHasHoopings } from '../hooping/HoopingOverlay'; // ui-hooping (K5)
import { K1Layer, MarksOverlay } from '../tools/marksOverlay';
import { LetteringLayer } from '../lettering/LetteringLayer'; // ui-lettering (K4)
import { DecorLayer } from '../decor/DecorLayer'; // ui-decor (K5)
import { ElementsLayer } from '../elements/ElementsLayer'; // ui-elements (K4)
import { formatLength } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';
import type { ToolPreview } from '../store/store';
import { useMarkerIssues } from '../issues/issues'; // wave Z (D-66)
import { BrushLayer } from '../brushes/BrushLayer';
import { BuildersLayer } from '../builders/BuildersLayer'; // shaping builders: rotation centre

const svgMatrix = (m: Affine) => `matrix(${m.join(' ')})`;

const Outline = memo(function Outline({ lines, className }: { lines: Polyline[]; className: string }) {
  const d = useMemo(() => polylinesToSvg(lines), [lines]);
  return <path className={className} d={d} vectorEffect="non-scaling-stroke" />;
});

export const CanvasOverlay = memo(function CanvasOverlay() {
  const { t, i18n } = useTranslation();
  const unit = useLengthUnit();
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const hoop = useApp(currentHoop);
  const multiHoop = useHasHoopings(); // ui-hooping (K5): hoopings replace the single hoop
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
  const angleObj = useApp((s) => (s.tool === 'select' || s.tool === 'nodes' ? angleObject(s) : null));
  const warnings = useMarkerIssues(); // wave Z (D-66): hidden issues only while "Show hidden" is on, greyed
  const handleMode = useApp((s) => s.handleMode);
  const pinObj = useApp((s) => (s.tool === 'select' ? pinnedObject(s) : null));
  const dragPin = useApp((s) => s.dragPin);
  const angleHover = useApp((s) => s.angleHover);
  const bdState = useAppShallow((s) => ({ design: s.design, backdropDrag: s.backdropDrag, tool: s.tool, view: s.view }));

  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const world = `matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`;
  const toScreen = (p: Point) => worldToScreen(view, viewport, p);

  const hw = hoop ? hoop.width / 2 : 0;
  const hh = hoop ? hoop.height / 2 : 0;
  // The hoop frame sits a little outside the sewing field (the rectangle validation uses).
  const fm = hoop ? hoopFrameMargin(hoop) : 0;
  const r = hoop ? Math.min(hw, hh) * 0.08 : 0;

  const showHandles = tool === 'select' && box && selection.length > 0 && lockedSel.length < selection.length && !simulatorOpen;
  const smin = box ? toScreen(box.min) : null;
  const smax = box ? toScreen(box.max) : null;
  const ah = !simulatorOpen ? angleHandle(angleObj, bounds, dragTransform, dragAngle, toScreen) : null;
  const bd = !simulatorOpen ? backdropHandles(bdState, toScreen) : null;

  return (
    <svg className="k-canvas-overlay" width={viewport.width} height={viewport.height} aria-hidden="true">
      {bd && (
        <g className="k-backdrop-frame">
          <polygon points={bd.corners.map((p) => `${p.x},${p.y}`).join(' ')} />
          <line x1={bd.topMid.x} y1={bd.topMid.y} x2={bd.knob.x} y2={bd.knob.y} />
          <circle className="k-backdrop-knob" cx={bd.knob.x} cy={bd.knob.y} r={5} />
          {bd.corners.map((p, i) => (
            <rect key={i} className="k-backdrop-handle" x={p.x - 5} y={p.y - 5} width={10} height={10} rx={2} />
          ))}
        </g>
      )}
      <g transform={world}>
        {/* ui-shell (HO-03): oval hoops are drawn by shell/OvalHoop.tsx (frame, field, out-of-field tint) */}
        {hoop && !multiHoop && hoop.shape === 'oval' && <OvalHoop hw={hw} hh={hh} fm={fm} />}
        {hoop && !multiHoop && hoop.shape !== 'oval' && (
          <>
            <rect
              className="k-hoop-frame"
              x={-hw - fm}
              y={-hh - fm}
              width={hoop.width + 2 * fm}
              height={hoop.height + 2 * fm}
              rx={r + fm}
              ry={r + fm}
              vectorEffect="non-scaling-stroke"
            />
            <rect className="k-hoop-outline" x={-hw} y={-hh} width={hoop.width} height={hoop.height} vectorEffect="non-scaling-stroke" />
            <OutOfHoop hw={hw} hh={hh} />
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
        {/* Satin column (two rails): shade the band between the rails, not each rail's own chord. */}
        {preview?.kind === 'path' && preview.nodeRails && preview.path.subpaths.length === 2 && (
          <path
            className="k-preview-band"
            d={pathToSvg({ subpaths: [{ closed: true, nodes: [...preview.path.subpaths[0].nodes, ...reverseNodes(preview.path.subpaths[1].nodes)] }] })}
          />
        )}
        {preview?.kind === 'path' && (
          <path
            className={preview.editing ? 'k-preview-edit' : preview.closed ? 'k-preview-path' : 'k-preview-path open'}
            d={pathToSvg(preview.closed ? { subpaths: preview.path.subpaths.map((sp) => ({ ...sp, closed: true })) } : preview.path)}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {preview?.kind === 'polyline' && (
          <path
            className={preview.closed ? 'k-preview-path' : 'k-preview-path open'}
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
      {/* ui-hooping (K5): hoopings, hooping mode and its panel, hoop template grid (hooping/HoopingOverlay.tsx) */}
      <HoopingOverlay />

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
        preview.rungs?.map(([a, b], i) => {
          const sa = toScreen(a);
          const sb = toScreen(b);
          return <line key={`r${i}`} className="k-rung" x1={sa.x} y1={sa.y} x2={sb.x} y2={sb.y} />;
        })}
      {preview?.kind === 'path' &&
        preview.nodes?.map((p, i) => {
          const sp = toScreen(p);
          const active = preview.active && Math.abs(preview.active.x - p.x) < 1e-9 && Math.abs(preview.active.y - p.y) < 1e-9;
          const rail = preview.nodeRails ? (preview.nodeRails[i] === 1 ? ' rail-b' : ' rail-a') : '';
          // Curve points are round, corners square (closed / open shape tools).
          if (preview.curveNodes?.[i]) return <circle key={`n${i}`} className={`k-node curve${active ? ' active' : ''}`} cx={sp.x} cy={sp.y} r={4.5} />;
          return <rect key={`n${i}`} className={`k-node${rail}${active ? ' active' : ''}`} x={sp.x - 4} y={sp.y - 4} width={8} height={8} />;
        })}
      {preview?.kind === 'manual' && <ManualPreview preview={preview} toScreen={toScreen} locale={i18n.language} />}
      {preview?.kind === 'trace' && <TraceOverlay preview={preview} toScreen={toScreen} locale={i18n.language} viewport={viewport} />}
      {preview?.kind === 'reshape' && !simulatorOpen && <ReshapeOverlay preview={preview} toScreen={toScreen} viewport={viewport} />}
      {/* ui-lettering (K4): guide objects (dashed), font size warnings, previewed name-list row */}
      <LetteringLayer toScreen={toScreen} viewport={viewport} />
      {/* ui-canvas (K1): guides, snap hints, design start / end, radius handles, tool marks */}
      <K1Layer toScreen={toScreen} viewport={viewport} />
      {/* ui-decor (K5): linked-copy handles and badges, radial centre, fill lines, machine-function pins (decor/DecorLayer.tsx) */}
      <DecorLayer toScreen={toScreen} viewport={viewport} />
      {/* ui-elements (K4): dashed box of the frame / monogram being previewed (elements/ElementsLayer.tsx) */}
      <ElementsLayer toScreen={toScreen} />
      <BrushLayer toScreen={toScreen} />
      {preview?.kind === 'marks' && <MarksOverlay marks={preview} toScreen={toScreen} />}
      <BuildersLayer toScreen={toScreen} />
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
              handleMode === 'skew' && ['n', 's', 'e', 'w'].includes(h.id) ? (
                <path key={h.id} className="k-skew-handle" d={`M${h.p.x} ${h.p.y - 6}L${h.p.x + 6} ${h.p.y}L${h.p.x} ${h.p.y + 6}L${h.p.x - 6} ${h.p.y}Z`} />
              ) : (
                <rect key={h.id} className="k-scale-handle" x={h.p.x - 4} y={h.p.y - 4} width={8} height={8} rx={1.5} />
              )
            ),
          )}
          {box &&
            (() => {
              const label = `${formatLength(box.max.x - box.min.x, unit, { locale: i18n.language })} × ${formatLength(box.max.y - box.min.y, unit, { locale: i18n.language, withUnit: true })}`;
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
                {(dragAngle !== null || angleHover) && (
                  <text className="k-angle-label" x={ah.knob.x + 10} y={ah.knob.y - 8}>
                    {ah.auto ? t('angle.auto') : `${Math.round(ah.angle)}°`}
                  </text>
                )}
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
      {simulatorOpen && <TrimFlash toScreen={toScreen} />}
    </svg>
  );
});

function MeasureLabel({ a, b, toScreen, locale }: { a: Point; b: Point; toScreen: (p: Point) => Point; locale: string }) {
  // ui-canvas (K1): lengths in the user's unit (CV-07)
  const unit = useLengthUnit();
  const len = Math.hypot(b.x - a.x, b.y - a.y);
  const ang = (Math.atan2(-(b.y - a.y), b.x - a.x) * 180) / Math.PI;
  const sb = toScreen(b);
  return (
    <g className="k-measure-label">
      <rect x={sb.x + 10} y={sb.y + 8} width={150} height={22} rx={6} />
      <text x={sb.x + 18} y={sb.y + 23}>
        {formatLength(len, unit, { locale, decimals: 2, withUnit: true })} · {formatNum(ang, locale, 1)}°
      </text>
    </g>
  );
}

function WarningMarkers({
  warnings,
  toScreen,
}: {
  warnings: { position: Point | null; severity: string; object: string | null; hidden?: boolean }[];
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
          <g key={i} transform={`translate(${p.x} ${p.y})`} className={`k-warning-marker ${w.severity}${w.hidden ? ' hidden' : ''}`}>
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

/** Margin (mm) between the sewing field and the drawn hoop frame. */
export function hoopFrameMargin(hoop: { width: number; height: number }): number {
  return Math.max(3, Math.min(hoop.width, hoop.height) * 0.04);
}

/** Stitches outside the sewing field, tinted red (UX F1). */
const OutOfHoop = memo(function OutOfHoop({ hw, hh }: { hw: number; hh: number }) {
  const pattern = useApp((s) => s.previewPattern ?? s.pattern);
  const simulator = useApp((s) => s.simulator.open);
  const d = useMemo(() => (pattern ? outOfFieldPath(decodeBuffer(pattern.buffer), hw, hh) : ''), [pattern, hw, hh]);
  if (!d || simulator) return null;
  return <path className="k-out-of-hoop" d={d} vectorEffect="non-scaling-stroke" />;
});

/**
 * Simulator (D-41): a small scissors flash where a trim happens. The needle, presser foot, loose
 * jump threads and recent stitches are drawn by the stitch renderer (`simulation` option).
 */
function TrimFlash({ toScreen }: { toScreen: (p: Point) => Point }) {
  useApp((s) => s.simulator.progress); // re-check the flash age while sewing
  const flash = useApp((s) => s.simFlash);
  if (!flash || performance.now() - flash.at >= 700) return null;
  const fp = toScreen(flash);
  return (
    <g className="k-sim-flash" transform={`translate(${fp.x - 9} ${fp.y - 26})`}>
      <Scissors size={18} />
    </g>
  );
}

/** Manual stitches being placed: stitch lines coloured by length check, needle points, length. */
function ManualPreview({
  preview,
  toScreen,
  locale,
}: {
  preview: Extract<ToolPreview, { kind: 'manual' }>;
  toScreen: (p: Point) => Point;
  locale: string;
}) {
  const { t } = useTranslation();
  const segs = manualSegments(preview.points, preview.cursor, preview.min, preview.max);
  const last = segs[segs.length - 1];
  return (
    <g className="k-manual">
      {segs.map((s, i) => {
        const a = toScreen(s.a);
        const b = toScreen(s.b);
        return <line key={i} className={`k-manual-seg ${s.status}${s.pending ? ' pending' : ''}`} x1={a.x} y1={a.y} x2={b.x} y2={b.y} />;
      })}
      {preview.points.map((p, i) => {
        const s = toScreen(p);
        return <circle key={i} className="k-manual-point" cx={s.x} cy={s.y} r={3} />;
      })}
      {last && (
        <g className={`k-manual-label ${last.status}`}>
          {(() => {
            const b = toScreen(last.b);
            const text =
              `${formatNum(last.length, locale, 2)} ${t('units.mm')}` +
              (last.status === 'long' ? ` · ${t('manual.tooLong', { max: formatNum(preview.max, locale) })}` : last.status === 'short' ? ` · ${t('manual.tooShort', { min: formatNum(preview.min, locale) })}` : '');
            return (
              <>
                <rect x={b.x + 10} y={b.y + 8} width={text.length * 6.6 + 14} height={22} rx={6} />
                <text x={b.x + 17} y={b.y + 23}>
                  {last.status !== 'ok' ? '⚠ ' : ''}
                  {text}
                </text>
              </>
            );
          })()}
        </g>
      )}
    </g>
  );
}
