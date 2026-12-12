// Canvas layers of the ui-shell features, above the stitches (mounted next to <CanvasView/> in the
// canvas wrapper, pointer-transparent): the density heat map with its legend and hover readout
// (CV-23) and the object outlines display filter (CV-10). The heat map is one small canvas
// (one pixel per grid cell) scaled with a CSS transform, so panning and zooming cost no redraw.

import { memo, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { X } from 'lucide-react';
import type { KObject, ObjectId, Polyline } from '@kasnak/engine-api';
import { useApp, useAppStore, useController } from '../../app/context';
import { createStitchRenderer, type KasnakStitchRenderer, type OutlineLine } from '@kasnak/renderer';
import { screenToWorld } from '../../lib/view';
import { RULER_SIZE } from '../../canvas/Rulers';
import { blocksAt, DENSITY_BINS, densityPixels, densitySummary, layersAt, stitchSegments } from '../../shell/density';
import { setDisplay } from '../../shell/install';

export function CanvasLayers() {
  const showRulers = useApp((s) => s.showRulers);
  const density = useApp((s) => s.display.density);
  const outlines = useApp((s) => s.display.outlines);
  const sim = useApp((s) => s.simulator.open);
  if (!density && !outlines) return null;
  const clip = showRulers ? `inset(${RULER_SIZE}px 0 0 ${RULER_SIZE}px)` : undefined;
  return (
    <div className="k-canvas-layers" style={{ clipPath: clip }} aria-hidden={density ? undefined : true}>
      {outlines && !sim && <OutlinesLayer />}
      {density && <DensityLayer />}
    </div>
  );
}

// ----- density map --------------------------------------------------------------------------------

/** Threads listed in the hover readout before "+n". */
const MAX_READOUT_THREADS = 5;

const DensityLayer = memo(function DensityLayer() {
  const { t } = useTranslation();
  const data = useApp((s) => s.densityGrid);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<{ x: number; y: number; layers: number | null; blocks: number[] } | null>(null);
  const grid = data?.grid ?? null;
  // The threads under the pointer: colour blocks of the stitches crossing the hovered cell.
  const pattern = useApp((s) => s.pattern);
  const segs = useMemo(() => (pattern ? stitchSegments(pattern.buffer) : null), [pattern]);
  const threads = pattern?.threads;
  const viewRef = useRef({ view, viewport });
  viewRef.current = { view, viewport };

  // Upload the grid once per new map.
  useEffect(() => {
    const cv = canvasRef.current;
    if (!cv || !grid || !grid.cols || !grid.rows) return;
    cv.width = grid.cols;
    cv.height = grid.rows;
    const ctx = cv.getContext('2d');
    if (!ctx || typeof ImageData === 'undefined') return;
    ctx.putImageData(new ImageData(densityPixels(grid) as Uint8ClampedArray<ArrayBuffer>, grid.cols, grid.rows), 0, 0);
  }, [grid]);

  // Hover readout: the canvas wrapper receives the pointer events (this layer lets them through).
  useEffect(() => {
    const host = rootRef.current?.closest('.k-canvas-wrap');
    if (!host || !grid) return;
    let lastCell = -1;
    let lastBlocks: number[] = [];
    const onMove = (e: PointerEvent) => {
      const r = host.getBoundingClientRect();
      const sp = { x: e.clientX - r.left, y: e.clientY - r.top };
      const s = viewRef.current;
      const w = screenToWorld(s.view, s.viewport, sp);
      const layers = layersAt(grid, w.x, w.y);
      // the cell's threads are worked out once per cell, not on every move
      const cell = Math.floor((w.y - grid.origin.y) / grid.cell) * grid.cols + Math.floor((w.x - grid.origin.x) / grid.cell);
      if (cell !== lastCell) {
        lastCell = cell;
        lastBlocks = layers && segs ? blocksAt(segs, grid, w.x, w.y) : [];
      }
      setHover({ x: sp.x, y: sp.y, layers, blocks: lastBlocks });
    };
    const onLeave = () => setHover(null);
    host.addEventListener('pointermove', onMove as EventListener);
    host.addEventListener('pointerleave', onLeave);
    return () => {
      host.removeEventListener('pointermove', onMove as EventListener);
      host.removeEventListener('pointerleave', onLeave);
    };
  }, [grid, segs]);

  const k = grid ? grid.cell * view.zoom : 1;
  const tx = grid ? (grid.origin.x - view.centerX) * view.zoom + viewport.width / 2 : 0;
  const ty = grid ? (grid.origin.y - view.centerY) * view.zoom + viewport.height / 2 : 0;
  return (
    <div ref={rootRef} className="k-density">
      {grid && grid.cols > 0 && (
        <canvas ref={canvasRef} className="k-density-map" style={{ transform: `matrix(${k}, 0, 0, ${k}, ${tx}, ${ty})` }} />
      )}
      {hover && hover.layers !== null && hover.layers > 0 && (
        <div className="k-density-readout" style={{ left: hover.x + 14, top: hover.y + 14 }}>
          <span className="k-density-count">{t('shell.density.layers', { count: hover.layers })}</span>
          {threads && hover.blocks.length > 0 && (
            <span className="k-density-threads">
              {hover.blocks.slice(0, MAX_READOUT_THREADS).map((b) => (
                <span key={b} className="k-density-thread">
                  <span className="k-density-dot" style={{ background: threads[b]?.color }} aria-hidden />
                  {threads[b]?.name ?? '?'}
                </span>
              ))}
              {hover.blocks.length > MAX_READOUT_THREADS && <span className="k-density-more">+{hover.blocks.length - MAX_READOUT_THREADS}</span>}
            </span>
          )}
        </div>
      )}
      <DensityLegend />
    </div>
  );
});

/** Colour legend; `inline` = inside the Show popover (no card, no close button). */
export function DensityLegend({ inline }: { inline?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const grid = useApp((s) => s.densityGrid?.grid ?? null);
  const summary = useMemo(() => (grid ? densitySummary(grid) : null), [grid]);
  const percent = summary && summary.stitched ? Math.round((summary.thick / summary.stitched) * 100) : 0;
  return (
    <div className={`k-density-legend${inline ? ' inline' : ''}`} role="group" aria-label={t('shell.density.legend')}>
      {!inline && (
        <div className="k-density-legend-head">
          <span>{t('shell.density.legend')}</span>
          <button type="button" className="k-icon-btn small" aria-label={t('shell.density.close')} title={t('shell.density.close')} onClick={() => setDisplay(c, { density: false })}>
            <X size={13} />
          </button>
        </div>
      )}
      <div className="k-density-scale">
        {DENSITY_BINS.map((b) => (
          <span key={b.min} className="k-density-bin" title={t('shell.density.layers', { count: b.min })}>
            <span className="k-density-chip" style={{ background: `rgba(${b.rgba[0]}, ${b.rgba[1]}, ${b.rgba[2]}, ${Math.max(0.55, b.rgba[3] / 255)})` }} />
            {b.label}
          </span>
        ))}
      </div>
      <div className="k-density-words">
        <span>{t('shell.density.normal')}</span>
        <span>{t('shell.density.heavy')}</span>
      </div>
      {summary ? summary.stitched > 0 && <p className="k-density-summary">{t('shell.density.thick', { percent })}</p> : <p className="k-density-summary k-muted">{t('shell.density.loading')}</p>}
    </div>
  );
}

// ----- outlines --------------------------------------------------------------------------------------

/** Outline cache per object: refetched only when the object itself changes. */
function useAllOutlines(): Record<ObjectId, Polyline[]> {
  const c = useController();
  const objects = useApp((s) => s.design?.objects);
  const [lines, setLines] = useState<Record<ObjectId, Polyline[]>>({});
  const cache = useRef(new Map<ObjectId, { key: string; lines: Polyline[] }>());
  useEffect(() => {
    if (!objects) return;
    let cancelled = false;
    const engine = c.engine;
    const want = objects.filter((o) => o.visible);
    const keyOf = (o: KObject) => JSON.stringify(o);
    const missing = want.filter((o) => cache.current.get(o.id)?.key !== keyOf(o));
    const publish = () => {
      const out: Record<ObjectId, Polyline[]> = {};
      for (const o of want) {
        const hit = cache.current.get(o.id);
        if (hit) out[o.id] = hit.lines;
      }
      setLines(out);
    };
    if (!missing.length) {
      publish();
      return;
    }
    void Promise.all(missing.map((o) => engine.objectOutlines(o.id).then((l) => [o, l] as const, () => [o, [] as Polyline[]] as const))).then((res) => {
      if (cancelled || engine !== c.engine) return;
      for (const [o, l] of res) cache.current.set(o.id, { key: keyOf(o), lines: l });
      publish();
    });
    return () => {
      cancelled = true;
    };
  }, [objects, c]);
  return lines;
}

/**
 * Outlines of every visible object, drawn by an own stitch-renderer instance (WebGL2 instanced
 * lines, `setOutlines`): uploaded once per change, so panning and zooming stay at frame rate even
 * with hundreds of objects (an SVG of all outlines re-rasterised on every view change).
 */
const OutlinesLayer = memo(function OutlinesLayer() {
  const store = useAppStore();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rendererRef = useRef<KasnakStitchRenderer | null>(null);
  const objects = useApp((s) => s.design?.objects);
  const palette = useApp((s) => s.design?.palette);
  const lines = useAllOutlines();

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const r = createStitchRenderer(canvas);
    rendererRef.current = r;
    r.setOptions({ showStitches: false });
    const push = () => {
      const s = store.getState();
      r.resize(s.viewport.width, s.viewport.height, window.devicePixelRatio || 1);
      r.setView(s.view);
      r.requestRender();
    };
    push();
    const unsub = store.subscribe((s, prev) => {
      if (s.view !== prev.view || s.viewport !== prev.viewport) push();
    });
    return () => {
      unsub();
      r.dispose();
      rendererRef.current = null;
    };
  }, [store]);

  useEffect(() => {
    const r = rendererRef.current;
    if (!r) return;
    const list: OutlineLine[] = [];
    for (const o of objects ?? []) {
      const color = palette?.[o.thread]?.color ?? '#555555';
      for (const l of lines[o.id] ?? []) {
        const pts = new Float32Array(l.points.length * 2);
        l.points.forEach((p, i) => {
          pts[i * 2] = p.x;
          pts[i * 2 + 1] = p.y;
        });
        list.push({ points: pts, closed: l.closed, color });
      }
    }
    r.setOutlines(list);
    r.requestRender();
  }, [objects, palette, lines]);

  return <canvas ref={canvasRef} className="k-outlines-layer" />;
});
