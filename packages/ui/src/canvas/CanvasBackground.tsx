// Below the stitches: the garment underlay (CV-16), fabric inside the hoop (rectangle or oval,
// HO-03), the tracing image (D-36) and the grid (CV-04: user spacing with major / minor lines, or
// adaptive). All in one SVG, re-drawn with the view; the garment picture is a cached blob URL.

import { memo, useEffect, useMemo, useRef, useState } from 'react';
import { decodeBuffer, stitchPath } from '../lib/stitchBuffer';
import { useApp } from '../app/context';
import { visibleRect } from '../lib/view';
import { currentHoop } from '../store/store';
import { hoopFrameMargin } from './CanvasOverlay';
import { gridPositions, onStep, visibleGrid } from '../shell/grid';
import { hoopShape } from '../shell/hoop';
import { garmentScene } from '../shell/garment';
import type { GarmentUnderlay } from '../shell/prefs';
import { HoopingFabric, useHasHoopings } from '../hooping/HoopingOverlay'; // ui-hooping (K5)
import { AppliqueFabricLayer } from '../decor/AppliqueFabricLayer'; // ui-decor (K5)

export const CanvasBackground = memo(function CanvasBackground() {
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const showGrid = useApp((s) => s.showGrid);
  const gridPrefs = useApp((s) => s.gridPrefs);
  const unit = useApp((s) => s.lengthUnit);
  const fabricColor = useApp((s) => s.fabricColor);
  const hoop = useApp(currentHoop);
  const multiHoop = useHasHoopings(); // ui-hooping (K5): fabric under each hooping instead
  const garment = useApp((s) => s.garment);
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
    const g = visibleGrid(gridPrefs, zoom, unit);
    const vis = visibleRect(view, viewport);
    const step = g.minor ?? g.major;
    for (const x of gridPositions(vis.min.x, vis.max.x, step)) {
      const px = Math.round(sx(x)) + 0.5;
      const seg = `M${px} 0V${viewport.height}`;
      if (onStep(x, g.major)) major += seg;
      else minor += seg;
    }
    for (const y of gridPositions(vis.min.y, vis.max.y, step)) {
      const py = Math.round(sy(y)) + 0.5;
      const seg = `M0 ${py}H${viewport.width}`;
      if (onStep(y, g.major)) major += seg;
      else minor += seg;
    }
  }

  const oval = hoopShape(hoop) === 'oval';
  const fm = hoop ? hoopFrameMargin(hoop) : 0;
  const hw = hoop ? hoop.width / 2 + fm : 0;
  const hh = hoop ? hoop.height / 2 + fm : 0;
  const r = hoop ? (Math.min(hoop.width, hoop.height) / 2) * 0.08 * zoom + fm * zoom : 0;
  // On a garment the fabric inside the hoop is the garment itself (a faint veil marks the hoop).
  const onGarment = garment.on;

  const area = onGarment ? garmentScene(garment)?.placement.maxSize : undefined;
  return (
    <>
      {onGarment && <GarmentRaster underlay={garment} zoom={zoom} tx={tx} ty={ty} />}
    <svg className="k-canvas-bg" width={viewport.width} height={viewport.height} aria-hidden="true">
      {area && (
        // The placement area (largest design size there), upright around the hoop centre.
        <rect className="k-garment-area" x={sx(-area.width / 2)} y={sy(-area.height / 2)} width={area.width * zoom} height={area.height * zoom} />
      )}
      {/* ui-hooping (K5): with hoopings, fabric under each hooping */}
      {multiHoop && <HoopingFabric color={fabricColor} onGarment={onGarment} />}
      {hoop && !multiHoop &&
        (oval ? (
          <ellipse
            className={`k-hoop-fabric${onGarment ? ' on-garment' : ''}`}
            style={onGarment ? undefined : { fill: fabricColor }}
            cx={sx(0)}
            cy={sy(0)}
            rx={hw * zoom}
            ry={hh * zoom}
          />
        ) : (
          <rect
            className={`k-hoop-fabric${onGarment ? ' on-garment' : ''}`}
            style={onGarment ? undefined : { fill: fabricColor }}
            x={sx(-hw)}
            y={sy(-hh)}
            width={2 * hw * zoom}
            height={2 * hh * zoom}
            rx={r}
            ry={r}
          />
        ))}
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
      {/* ui-decor (K5, AP-07): appliqué fabric pieces under the stitches (realistic view) */}
      <AppliqueFabricLayer />
      {showGrid && <path className="k-grid-minor" d={minor} />}
      {showGrid && <path className="k-grid-major" d={major} />}
      {simulator && ghost && (
        <path className="k-sim-ghost" d={ghost} transform={`matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`} vectorEffect="non-scaling-stroke" />
      )}
    </svg>
    </>
  );
});

/** Raster resolution of the garment picture: up to 8 px/mm, at most 4096 px on a side. */
function garmentPxPerMm(w: number, h: number): number {
  return Math.min(8, 4096 / Math.max(w, h, 1));
}

/**
 * The garment artwork at true size, under everything: the SVG is rasterised once per item / colour
 * into a canvas, which is then only moved by a CSS transform (item px → item mm → design mm with the
 * placement centre on the hoop centre and the placement upright → screen), so panning and zooming
 * never re-render the artwork.
 */
function GarmentRaster({ underlay, zoom, tx, ty }: { underlay: GarmentUnderlay; zoom: number; tx: number; ty: number }) {
  const scene = useMemo(() => garmentScene({ ...underlay, opacity: 1, on: true }), [underlay.garmentId, underlay.placementId, underlay.color]); // eslint-disable-line react-hooks/exhaustive-deps
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [ready, setReady] = useState(false);
  const k = scene ? garmentPxPerMm(scene.garment.sizeMm.width, scene.garment.sizeMm.height) : 1;
  useEffect(() => {
    const cv = canvasRef.current;
    setReady(false);
    if (!scene || !cv || typeof URL.createObjectURL !== 'function') return;
    let cancelled = false;
    const svg = scene.garment.svg(scene.color, { idPrefix: `kg-${scene.garment.id}` });
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(url);
      if (cancelled) return;
      cv.width = Math.round(scene.garment.sizeMm.width * k);
      cv.height = Math.round(scene.garment.sizeMm.height * k);
      const ctx = cv.getContext('2d');
      if (!ctx) return;
      ctx.clearRect(0, 0, cv.width, cv.height);
      ctx.drawImage(img, 0, 0, cv.width, cv.height);
      setReady(true);
    };
    img.onerror = () => URL.revokeObjectURL(url);
    img.src = url;
    return () => {
      cancelled = true;
    };
  }, [scene, k]);
  if (!scene) return null;
  // screen = view · itemToDesign · (1 / k)
  const [a, b, c, d, e, f] = scene.matrix;
  const s = zoom / k;
  const m = [a * s, b * s, c * s, d * s, e * zoom + tx, f * zoom + ty];
  return (
    <canvas
      ref={canvasRef}
      className="k-garment-layer"
      aria-hidden="true"
      style={{ transform: `matrix(${m.join(', ')})`, opacity: ready ? underlay.opacity : 0 }}
    />
  );
}
