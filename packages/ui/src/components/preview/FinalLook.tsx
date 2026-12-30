// Final look ("Son hali"): the finished embroidery in a view that covers the window, with no
// editing marks. Scenes: on fabric (default, the design's fabric colour with a woven texture drawn
// in code), on every garment or item from @kasnak/garments (the product preview of D-37: fabric
// colour, front / back, placement presets, fits / too-large hint, drag to nudge) and on the user's
// own photo. Zoom and pan in every scene; PNG export and the approval sheet.
//
// Drawing: background (fabric / garment SVG / photo) → stitch layer (the design's render through
// the scene matrix; on garments the shading mask is composited `source-atop` onto the stitches
// only) → placement outline (screen only). The screen shows the scene's fit times a zoom / pan
// (`view`); export draws the whole scene into a larger canvas. Stitches come from cached rasters
// (raster.ts): the whole design once, then the visible part at screen resolution after zooming
// stops, so close-ups are sharp and the view never waits for the renderer.
//
// Final product (D-96, default): only the stitching the finished piece shows (the engine's
// `topPattern`: no underlay, travel or lock stitches), its fill and satin rows closed up as sewn
// thread lies (the renderer's spread bands). "Show all stitches" draws every stitch as the canvas does.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Camera, Download, Laptop, LoaderCircle, Move, Ruler, Shirt } from 'lucide-react';
import {
  FABRIC_COLORS,
  GARMENTS,
  getGarment,
  normalizeColor,
  placementCorners,
  placementTransform,
  productViews,
  type Garment,
} from '@kasnak/garments';
import type { PatternData, Point } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { currentFabricPieces } from '../../decor/fabric';
import { unionRects } from '../../lib/geometry';
import { errorMessage, safeFileStem } from '../../lib/format';
import { isMouseWheel, PX_PER_MM } from '../../lib/view';
import {
  applyMatrix,
  calibrate,
  compose,
  fitBounds,
  fitMatrix,
  invertPoint,
  photoMatrix,
  productName,
  rectToBounds,
  withOffset,
  type BoundsLike,
  type Fit,
  type Matrix,
} from '../../lib/preview';
import { documentName } from '../../store/store';
import { Modal } from '../common/Modal';
import { NumberField, Segmented, SwitchRow } from '../common/controls';
import { NumberInput } from '../common/NumberInput';
import { drawFabric, rasterPpm, StitchRaster, type Raster } from './raster';
// ui-production (K3, OU-05): this mock-up on the customer approval sheet
import { BadgeCheck } from 'lucide-react';
import { sendMockupToApproval } from '../../production/mockup';
import { colorwayViewCommand } from '../../production/colorways';

type Mode = 'fabric' | 'product' | 'photo';
/** The scene the view opens on. */
export type FinalScene = 'fabric' | 'garment';
interface Photo {
  name: string;
  url: string;
  img: HTMLImageElement;
  width: number;
  height: number;
}
/** Zoom / pan on top of the scene's fit: screen = (x, y) + z · fitted. */
interface View {
  z: number;
  x: number;
  y: number;
}
type Preset = 'fit' | 'true' | 'x2' | 'x4';

const FIT_VIEW: View = { z: 1, x: 0, y: 0 };
/** Zoom limits: a tenth of the fit, and 16 × real size (or 64 × the fit without a design). */
const MIN_Z = 0.1;
const MAX_REAL = 16;
/** Design → raster resolution of the whole-design raster (px per mm, and its largest side). */
const BASE_PPM = 16;
const BASE_PX = 2048;
/** One entry per product (its first view). */
const PRODUCTS = GARMENTS.filter((g, i) => GARMENTS.findIndex((x) => x.productId === g.productId) === i);
let thumbCache: Record<string, string> | null = null;
/** Scene strip pictures: every product in its default colour (our own garment drawings), made once. */
const thumbs = () =>
  (thumbCache ??= Object.fromEntries(PRODUCTS.map((g) => [g.id, `data:image/svg+xml;charset=utf-8,${encodeURIComponent(g.svg(g.defaultColors[0], { idPrefix: `kt-${g.id}` }))}`])));

/** Placement that fits the design, else the first one. */
export function bestPlacement(g: Garment, design: BoundsLike | null): string {
  if (!design) return g.placements[0].id;
  const fit = g.placements.find((p) => placementTransform(g, p.id, design).fits);
  return (fit ?? g.placements[0]).id;
}

/** Design mm visible in the canvas rectangle (x0, y0)–(x1, y1) through `m`, clipped to `within`. */
function visibleArea(m: Matrix, x0: number, y0: number, x1: number, y1: number, within: BoundsLike): BoundsLike | null {
  const pts = [
    { x: x0, y: y0 },
    { x: x1, y: y0 },
    { x: x0, y: y1 },
    { x: x1, y: y1 },
  ].map((p) => invertPoint(m, p));
  const r = {
    minX: Math.max(within.minX, Math.min(...pts.map((p) => p.x))),
    minY: Math.max(within.minY, Math.min(...pts.map((p) => p.y))),
    maxX: Math.min(within.maxX, Math.max(...pts.map((p) => p.x))),
    maxY: Math.min(within.maxY, Math.max(...pts.map((p) => p.y))),
  };
  return r.maxX > r.minX && r.maxY > r.minY ? r : null;
}

const contains = (a: BoundsLike, b: BoundsLike) => a.minX <= b.minX + 1e-6 && a.minY <= b.minY + 1e-6 && a.maxX >= b.maxX - 1e-6 && a.maxY >= b.maxY - 1e-6;

export function FinalLook({ onClose, scene: startScene = 'fabric' }: { onClose: () => void; scene?: FinalScene }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const lang = i18n.language.startsWith('tr') ? 'tr' : 'en';
  const pattern = useApp((s) => s.pattern);
  const boundsMap = useApp((s) => s.bounds);
  const fabricColor = useApp((s) => s.fabricColor);
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const design = useMemo(() => {
    const r = unionRects(Object.values(boundsMap));
    return r ? rectToBounds(r) : null;
  }, [boundsMap]);
  const realistic = c.engine.features.realisticRender;
  // Focus goes back to what opened the view (the top bar button) once it has closed; after the
  // dialog's own focus handling, which has no trigger to return to.
  const [opener] = useState(() => (typeof document === 'undefined' ? null : (document.activeElement as HTMLElement | null)));
  useEffect(() => () => void setTimeout(() => opener?.isConnected && opener.focus(), 0), [opener]);
  const rmode = realistic ? 'realistic' : 'flat';
  // Final product (D-96): the top stitching, fetched once per pattern; every stitch on request.
  const [allStitches, setAllStitches] = useState(false);
  const [top, setTop] = useState<{ of: PatternData; p: PatternData } | null>(null);
  useEffect(() => {
    if (!pattern || allStitches || !c.engine.topPattern || top?.of === pattern) return;
    let alive = true;
    c.engine
      .topPattern(colorwayViewCommand(c.store.getState()))
      .catch(() => pattern) // shortcut: on an engine error every stitch is closed up instead
      .then((p) => alive && setTop({ of: pattern, p }));
    return () => void (alive = false);
  }, [c, pattern, allStitches, top]);
  // While the top stitching comes (a big design on the web: a second or two), every stitch, closed up.
  const topPending = !allStitches && !!c.engine.topPattern && top?.of !== pattern;
  const stitches = allStitches || topPending || !top ? pattern : top.p;
  /** The fabric scene's area: the design with a margin of fabric around it. */
  const fabricArea = useMemo(() => {
    if (!design) return { minX: -50, minY: -50, maxX: 50, maxY: 50 };
    const m = Math.max(6, 0.15 * Math.max(design.maxX - design.minX, design.maxY - design.minY));
    return { minX: design.minX - m, minY: design.minY - m, maxX: design.maxX + m, maxY: design.maxY + m };
  }, [design]);

  // ----- choices ---------------------------------------------------------------------------
  const [mode, setMode] = useState<Mode>(startScene === 'garment' ? 'product' : 'fabric');
  const [viewId, setViewId] = useState(GARMENTS[0].id);
  const garment = getGarment(viewId) ?? GARMENTS[0];
  const views = productViews(garment.productId);
  const [colour, setColour] = useState(garment.defaultColors[0]);
  const [placementId, setPlacementId] = useState(() => bestPlacement(garment, design));
  const [offset, setOffset] = useState<Point>({ x: 0, y: 0 });
  const placement = garment.placements.find((p) => p.id === placementId) ?? garment.placements[0];
  const pt = design ? placementTransform(garment, placement.id, design) : null;

  const chooseView = (id: string, keepColour: boolean) => {
    const g = getGarment(id);
    if (!g) return;
    setViewId(id);
    if (!keepColour) setColour(g.defaultColors[0]);
    setPlacementId(bestPlacement(g, design));
    setOffset({ x: 0, y: 0 });
  };

  // own photo
  const [photo, setPhoto] = useState<Photo | null>(null);
  const [photoTool, setPhotoTool] = useState<'move' | 'calibrate'>('move');
  const [line, setLine] = useState<{ a: Point; b: Point } | null>(null);
  const [lineMm, setLineMm] = useState(100);
  const [pxPerMm, setPxPerMm] = useState<number | null>(null);
  const [photoPos, setPhotoPos] = useState<Point | null>(null);
  const [photoRot, setPhotoRot] = useState(0);

  // ----- images ----------------------------------------------------------------------------
  const [baseImg, setBaseImg] = useState<HTMLImageElement | null>(null);
  const [maskImg, setMaskImg] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    let alive = true;
    const urls: string[] = [];
    setBaseImg(null);
    setMaskImg(null);
    // Only the garment scene draws them.
    if (mode !== 'product' || typeof URL.createObjectURL !== 'function' || typeof Image === 'undefined') return;
    const load = (svg: string, set: (i: HTMLImageElement) => void) => {
      const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
      urls.push(url);
      const img = new Image();
      img.onload = () => alive && set(img);
      img.src = url;
    };
    const hex = normalizeColor(colour) ?? garment.defaultColors[0];
    load(garment.svg(hex, { idPrefix: `kp-${garment.id}` }), setBaseImg);
    if (garment.shadingMask) load(garment.shadingMask(hex, { idPrefix: `km-${garment.id}` }), setMaskImg);
    return () => {
      alive = false;
      urls.forEach((u) => URL.revokeObjectURL(u));
    };
  }, [garment, colour, mode]);

  // ----- drawing ---------------------------------------------------------------------------
  // Callback ref: the dialog content mounts after the first effect pass (portal).
  const [stage, setStage] = useState<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const layerRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState({ w: 800, h: 600 });
  const raster = useRef(new StitchRaster());
  raster.current.spread = !allStitches; // the final product: rows closed up as sewn (D-96)
  const [, setTick] = useState(0);
  const redraw = useCallback(() => setTick((n) => n + 1), []);
  useEffect(() => () => raster.current.dispose(), []);
  // ui-decor (K5, AP-07): appliqué fabric under the realistic stitches, as on the canvas
  useEffect(() => {
    raster.current.fabrics = realistic ? currentFabricPieces(c) : null;
  }, [c, realistic, pattern]);
  useEffect(() => {
    const el = stage;
    if (!el) return;
    const measure = () => setSize({ w: Math.max(100, el.clientWidth), h: Math.max(100, el.clientHeight) });
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [stage]);

  const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
  const W = Math.round(size.w * dpr);
  const H = Math.round(size.h * dpr);
  const PAD = 28 * dpr;

  // ----- zoom and pan ----------------------------------------------------------------------
  const [view, setView] = useState<View>(FIT_VIEW);
  const [preset, setPreset] = useState<Preset | null>('fit');

  /**
   * The scene's geometry for a canvas of w×h px: the base placement (`fit`, zoom / pan included on
   * screen) and the design → canvas matrix.
   */
  const scene = (w: number, h: number, pad: number, forExport: boolean, v: View = forExport ? FIT_VIEW : view) => {
    const fitIn = (r: BoundsLike): Fit => {
      const f = fitBounds(r, w, h, pad);
      return { zoom: f.zoom * v.z, ox: f.ox * v.z + v.x, oy: f.oy * v.z + v.y };
    };
    if (mode === 'fabric') {
      const fit = fitIn(fabricArea);
      return { fit, base: null, mask: null, m: design ? fitMatrix(fit) : null };
    }
    if (mode === 'photo' && !photo) return { fit: { zoom: 1, ox: 0, oy: 0 }, base: null, mask: null, m: null };
    if (mode === 'photo' && photo) {
      const fit = forExport ? { zoom: 1, ox: 0, oy: 0 } : fitIn({ minX: 0, minY: 0, maxX: photo.width, maxY: photo.height });
      const center = photoPos ?? { x: photo.width / 2, y: photo.height / 2 };
      const ppm = pxPerMm ?? photo.width / 400; // before calibration: the photo is ~40 cm wide
      const m = design ? compose(fitMatrix(fit), photoMatrix(design, center, ppm, photoRot)) : null;
      return { fit, base: { img: photo.img as CanvasImageSource, w: photo.width, h: photo.height }, mask: null, m };
    }
    const b = garment.itemBoundsMm;
    const margin = 0.04 * Math.max(b.maxX - b.minX, b.maxY - b.minY);
    const fit = fitIn({ minX: b.minX - margin, minY: b.minY - margin, maxX: b.maxX + margin, maxY: b.maxY + margin });
    const m = pt ? compose(fitMatrix(fit), withOffset(pt.matrix, offset.x, offset.y)) : null;
    return {
      fit,
      base: baseImg ? { img: baseImg as CanvasImageSource, w: garment.sizeMm.width, h: garment.sizeMm.height } : null,
      mask: maskImg,
      m,
    };
  };

  const zoomAt = (p: Point, factor: number) => {
    setPreset(null);
    const m1 = scene(W, H, PAD, false, FIT_VIEW).m;
    const maxZ = m1 ? Math.max(1, (MAX_REAL * PX_PER_MM * dpr) / Math.hypot(m1[0], m1[1])) : 64;
    setView((v) => {
      const z = Math.min(Math.max(maxZ, v.z), Math.max(MIN_Z, v.z * factor));
      const k = z / v.z;
      return { z, x: p.x - (p.x - v.x) * k, y: p.y - (p.y - v.y) * k };
    });
  };
  const panBy = (dx: number, dy: number) => {
    setPreset(null);
    setView((v) => ({ ...v, x: v.x + dx, y: v.y + dy }));
  };
  /** Fit, or the design centred at true size (1:1 on this screen, calibrated) × 1, 2 or 4. */
  const zoomTo = (p: Preset) => {
    setPreset(p);
    if (p === 'fit') return setView(FIT_VIEW);
    const sc = scene(W, H, PAD, false, FIT_VIEW);
    if (!sc.m || !design) return setView(FIT_VIEW);
    const target = PX_PER_MM * dpr * (p === 'x4' ? 4 : p === 'x2' ? 2 : 1);
    const z = target / Math.hypot(sc.m[0], sc.m[1]);
    const mid = applyMatrix(sc.m, { x: (design.minX + design.maxX) / 2, y: (design.minY + design.maxY) / 2 });
    setView({ z, x: W / 2 - z * mid.x, y: H / 2 - z * mid.y });
  };

  // Wheel: zoom (mouse wheel, Ctrl / pinch on a touchpad) or pan (two-finger scroll), as on the canvas.
  const zoomAtNow = useRef(zoomAt);
  zoomAtNow.current = zoomAt; // the listener below lives longer than one render
  useEffect(() => {
    const el = stage;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const p = { x: (e.clientX - r.left) * dpr, y: (e.clientY - r.top) * dpr };
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
      const dx = e.deltaX * unit;
      const dy = e.deltaY * unit;
      if (e.ctrlKey || e.metaKey || (isMouseWheel(e) && !e.shiftKey)) zoomAtNow.current(p, Math.exp(-dy * (e.ctrlKey && !isMouseWheel(e) ? 0.01 : 0.0015)));
      else if (e.shiftKey && dx === 0) panBy(-dy * dpr, 0);
      else panBy(-dx * dpr, -dy * dpr);
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
    // panBy only uses state setters
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stage, dpr]);

  /** The design's stitches on `l` through `m` (design mm → canvas px). */
  const drawStitches = (l: CanvasRenderingContext2D, m: Matrix, w: number, h: number, forExport: boolean) => {
    if (!stitches || !design) return;
    const rb = { minX: design.minX - 2, minY: design.minY - 2, maxX: design.maxX + 2, maxY: design.maxY + 2 }; // pull compensation, thread width
    const scale = Math.hypot(m[0], m[1]);
    const R = raster.current;
    const layers: Raster[] = [];
    if (forExport) {
      const r = R.render('export', stitches, rb, scale, rmode);
      if (r) layers.push(r);
    } else {
      const base = R.get('base', stitches, rmode);
      if (base) layers.push(base);
      else R.schedule('base', stitches, rb, Math.min(BASE_PPM, BASE_PX / Math.max(rb.maxX - rb.minX, rb.maxY - rb.minY)), rmode, redraw, 30);
      // Closer than the whole-design raster: the visible part at screen resolution, once zooming stops.
      const vis = base && scale > base.ppm * 1.1 ? visibleArea(m, 0, 0, w, h, rb) : null;
      if (vis) {
        const area = visibleArea(m, -0.15 * w, -0.15 * h, 1.15 * w, 1.15 * h, rb)!;
        const d = R.get('detail', stitches, rmode);
        if (d) layers.push(d);
        if (!d || !contains(d.area, vis) || d.ppm < rasterPpm(area, scale) * 0.85) R.schedule('detail', stitches, area, scale, rmode, redraw);
      }
    }
    l.setTransform(...m);
    l.imageSmoothingQuality = 'high';
    for (const r of layers) l.drawImage(r.canvas, r.area.minX, r.area.minY, r.area.maxX - r.area.minX, r.area.maxY - r.area.minY);
  };

  const drawScene = (ctx: CanvasRenderingContext2D, w: number, h: number, pad: number, forExport: boolean) => {
    const sc = scene(w, h, pad, forExport);
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (mode === 'fabric') drawFabric(ctx, w, h, fabricColor, sc.fit);
    if (forExport && mode === 'product') {
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, w, h);
    }
    if (sc.base) ctx.drawImage(sc.base.img, sc.fit.ox, sc.fit.oy, sc.base.w * sc.fit.zoom, sc.base.h * sc.fit.zoom);
    if (stitches && design && sc.m) {
      const layer = !forExport && layerRef.current ? layerRef.current : document.createElement('canvas');
      if (!forExport) layerRef.current = layer;
      layer.width = w;
      layer.height = h;
      const l = layer.getContext('2d');
      if (l) {
        drawStitches(l, sc.m, w, h, forExport);
        if (sc.mask) {
          // Folds and volume on the stitches only.
          l.setTransform(1, 0, 0, 1, 0, 0);
          l.globalCompositeOperation = 'source-atop';
          l.globalAlpha = 0.85;
          l.drawImage(sc.mask, sc.fit.ox, sc.fit.oy, garment.sizeMm.width * sc.fit.zoom, garment.sizeMm.height * sc.fit.zoom);
        }
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        if (mode === 'fabric') {
          // Raised thread: a soft shadow on the fabric.
          ctx.shadowColor = 'rgba(0,0,0,0.35)';
          ctx.shadowBlur = Math.min(8, 0.3 * sc.fit.zoom);
          ctx.shadowOffsetY = Math.min(3, 0.12 * sc.fit.zoom);
        }
        ctx.drawImage(layer, 0, 0);
        ctx.shadowColor = 'transparent';
        ctx.shadowBlur = 0;
        ctx.shadowOffsetY = 0;
      }
    }
    if (!forExport && mode === 'product') {
      const corners = placementCorners(placement).map((p) => applyMatrix(fitMatrix(sc.fit), p));
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.setLineDash([6 * dpr, 4 * dpr]);
      ctx.lineWidth = 1.5 * dpr;
      ctx.strokeStyle = pt && !pt.fits ? '#d63c3c' : '#14a38b';
      ctx.beginPath();
      corners.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
      ctx.closePath();
      ctx.stroke();
      ctx.setLineDash([]);
    }
    if (!forExport && mode === 'photo' && photo && line && photoTool === 'calibrate') {
      const a = applyMatrix(fitMatrix(sc.fit), line.a);
      const b = applyMatrix(fitMatrix(sc.fit), line.b);
      ctx.strokeStyle = '#f59e0b';
      ctx.lineWidth = 2 * dpr;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
      for (const p of [a, b]) {
        ctx.beginPath();
        ctx.arc(p.x, p.y, 4 * dpr, 0, Math.PI * 2);
        ctx.fillStyle = '#f59e0b';
        ctx.fill();
      }
    }
    return sc;
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = canvas.getContext('2d');
    } catch {
      ctx = null;
    }
    if (!ctx) return;
    canvas.width = W;
    canvas.height = H;
    drawScene(ctx, W, H, PAD, false);
  });

  // ----- pointer: pan, pinch, drag the design / photo tools -------------------------------------
  const pointers = useRef(new Map<number, Point>());
  const pinch = useRef(0);
  const drag = useRef<{ kind: 'pan' | 'move' | 'line'; x: number; y: number; start: Point } | null>(null);
  const canvasPoint = (e: React.PointerEvent) => {
    const r = canvasRef.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left) * dpr, y: (e.clientY - r.top) * dpr };
  };
  /** Is canvas point `p` on the design (garment and photo scenes: dragging it moves the design)? */
  const onDesign = (p: Point, sc: ReturnType<typeof scene>) => {
    if (mode === 'fabric' || !design || !sc.m) return false;
    const q = invertPoint(sc.m, p);
    return q.x >= design.minX && q.x <= design.maxX && q.y >= design.minY && q.y <= design.maxY;
  };
  const onPointerDown = (e: React.PointerEvent) => {
    if ((e.button !== 0 && e.button !== 1) || !canvasRef.current) return;
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    const p = canvasPoint(e);
    pointers.current.set(e.pointerId, p);
    if (pointers.current.size === 2) {
      const [a, b] = [...pointers.current.values()];
      pinch.current = Math.hypot(a.x - b.x, a.y - b.y);
      drag.current = null;
      return;
    }
    const sc = scene(W, H, PAD, false);
    const local = { x: (p.x - sc.fit.ox) / sc.fit.zoom, y: (p.y - sc.fit.oy) / sc.fit.zoom };
    if (e.button === 0 && mode === 'photo' && photo && photoTool === 'calibrate') {
      drag.current = { kind: 'line', x: p.x, y: p.y, start: local };
      setLine({ a: local, b: local });
      return;
    }
    if (e.button === 0 && onDesign(p, sc)) {
      const start = mode === 'photo' ? (photoPos ?? { x: (photo?.width ?? 0) / 2, y: (photo?.height ?? 0) / 2 }) : offset;
      drag.current = { kind: 'move', x: p.x, y: p.y, start };
      return;
    }
    drag.current = { kind: 'pan', x: p.x, y: p.y, start: { x: view.x, y: view.y } };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    if (!canvasRef.current) return;
    const p = canvasPoint(e);
    if (pointers.current.has(e.pointerId)) pointers.current.set(e.pointerId, p);
    if (pointers.current.size >= 2) {
      const [a, b] = [...pointers.current.values()];
      const dist = Math.hypot(a.x - b.x, a.y - b.y);
      if (pinch.current > 0 && dist > 0) zoomAt({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, dist / pinch.current);
      pinch.current = dist;
      return;
    }
    const d = drag.current;
    const sc = scene(W, H, PAD, false);
    if (!d) {
      // The cursor tells what a drag does: move the design, or look around.
      if (!(mode === 'photo' && photoTool === 'calibrate')) canvasRef.current.style.cursor = onDesign(p, sc) ? 'move' : 'grab';
      return;
    }
    if (d.kind === 'line') {
      setLine({ a: d.start, b: { x: (p.x - sc.fit.ox) / sc.fit.zoom, y: (p.y - sc.fit.oy) / sc.fit.zoom } });
      return;
    }
    if (d.kind === 'pan') {
      setPreset(null);
      setView((v) => ({ ...v, x: d.start.x + p.x - d.x, y: d.start.y + p.y - d.y }));
      return;
    }
    const dx = (p.x - d.x) / sc.fit.zoom;
    const dy = (p.y - d.y) / sc.fit.zoom;
    if (mode === 'photo') setPhotoPos({ x: d.start.x + dx, y: d.start.y + dy });
    else setOffset({ x: Math.round((d.start.x + dx) * 10) / 10, y: Math.round((d.start.y + dy) * 10) / 10 });
  };
  const onPointerUp = (e: React.PointerEvent) => {
    pointers.current.delete(e.pointerId);
    if (pointers.current.size < 2) pinch.current = 0;
    drag.current = null;
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const zoomKey = { '+': 1.25, '=': 1.25, '-': 0.8 }[e.key];
    if (zoomKey) {
      e.preventDefault();
      zoomAt({ x: W / 2, y: H / 2 }, zoomKey);
      return;
    }
    if (e.key === '0') {
      e.preventDefault();
      zoomTo('fit');
      return;
    }
    const step = e.shiftKey ? 10 : 1;
    const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = dirs[e.key];
    if (!dir || mode !== 'product') return;
    e.preventDefault();
    setOffset((o) => ({ x: o.x + dir[0] * step, y: o.y + dir[1] * step }));
  };

  // ----- actions ---------------------------------------------------------------------------
  const pickScene = (id: string) => {
    setView(FIT_VIEW);
    setPreset('fit');
    if (id === 'fabric' || id === 'photo') setMode(id);
    else {
      setMode('product');
      chooseView(id, false);
    }
  };
  const pickPhoto = async () => {
    const f = await c.root.host
      .openFile({ title: t('preview.pickPhoto'), filters: [{ name: t('files.images'), extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }] })
      .catch(() => null);
    if (!f || typeof URL.createObjectURL !== 'function') return;
    const url = URL.createObjectURL(new Blob([f.bytes as BlobPart]));
    const img = new Image();
    img.onload = () => {
      setPhoto((old) => {
        if (old) URL.revokeObjectURL(old.url);
        return { name: f.name, url, img, width: img.naturalWidth, height: img.naturalHeight };
      });
      setPhotoPos(null);
      setPxPerMm(null);
      setLine(null);
      setPhotoTool('calibrate');
    };
    img.src = url;
    setMode('photo');
    setView(FIT_VIEW);
    setPreset('fit');
  };
  useEffect(() => () => void (photo && URL.revokeObjectURL(photo.url)), [photo]);

  // Export: a busy state and a size choice (UX F11).
  const [exporting, setExporting] = useState(false);
  const [exportSize, setExportSize] = useState<'1600' | '4000'>('1600');
  const exportPng = async () => {
    if (exporting) return;
    setExporting(true);
    try {
      // Let the button show its busy state before the heavy drawing starts.
      await new Promise((r) => setTimeout(r, 30));
      await doExport(Number(exportSize));
    } finally {
      setExporting(false);
    }
  };
  const doExport = async (maxPx: number) => {
    const data = await sceneBytes(maxPx);
    if (!data) return;
    const what = mode === 'product' ? garment.id : mode;
    const saved = await c.root.host
      .saveFile({ title: t('preview.export'), defaultName: `${safeFileStem(name, 'design')}-${what}.png`, filters: [{ name: 'PNG', extensions: ['png'] }], data })
      .catch((e) => c.toast('error', t('errors.export', { message: errorMessage(e) })));
    if (saved) c.toast('success', t('export.done', { name: saved.name }));
  };

  /** ui-production (K3, OU-05): the mock-up goes on the next approval sheet (Print / PDF). */
  const onApprovalSheet = async () => {
    if (exporting) return;
    setExporting(true);
    try {
      await new Promise((r) => setTimeout(r, 30));
      const data = await sceneBytes(1600);
      if (!data) return;
      const label = mode === 'photo' ? t('preview.myPhoto') : mode === 'fabric' ? t('finalLook.onFabric') : `${garment.name[lang]} · ${placement.name[lang]}`;
      sendMockupToApproval(c, data, label);
    } finally {
      setExporting(false);
    }
  };

  /** The export scene as PNG bytes (null after an error toast). */
  const sceneBytes = async (maxPx: number): Promise<Uint8Array | null> => {
    let w: number;
    let h: number;
    if (mode === 'photo' && photo) {
      const s = Math.min(1, maxPx / Math.max(photo.width, photo.height));
      w = Math.round(photo.width * s);
      h = Math.round(photo.height * s);
    } else {
      const b = mode === 'fabric' ? fabricArea : garment.itemBoundsMm;
      const k = mode === 'fabric' ? 1 : 1.08; // the garment with a margin
      const ppm = maxPx / (k * Math.max(b.maxX - b.minX, b.maxY - b.minY));
      w = Math.round((b.maxX - b.minX) * ppm * k);
      h = Math.round((b.maxY - b.minY) * ppm * k);
    }
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = canvas.getContext('2d');
    } catch {
      ctx = null;
    }
    if (!ctx || typeof canvas.toBlob !== 'function') {
      c.toast('error', t('preview.exportFailed'));
      return null;
    }
    if (mode === 'photo' && photo) {
      // Photo export at photo resolution (fit = identity scaled).
      const s = w / photo.width;
      const sc = scene(w, h, 0, true);
      ctx.setTransform(s, 0, 0, s, 0, 0);
      ctx.drawImage(photo.img, 0, 0);
      if (stitches && design && sc.m) {
        const exp = document.createElement('canvas');
        exp.width = w;
        exp.height = h;
        const e2 = exp.getContext('2d');
        if (e2) {
          const m = sc.m;
          drawStitches(e2, [m[0] * s, m[1] * s, m[2] * s, m[3] * s, m[4] * s, m[5] * s], w, h, true);
          ctx.setTransform(1, 0, 0, 1, 0, 0);
          ctx.drawImage(exp, 0, 0);
        }
      }
    } else drawScene(ctx, w, h, 0, true);
    const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/png'));
    if (!blob) {
      c.toast('error', t('preview.exportFailed'));
      return null;
    }
    return new Uint8Array(await blob.arrayBuffer());
  };

  // ----- layout ----------------------------------------------------------------------------
  const colours = [...new Set([...garment.defaultColors, ...FABRIC_COLORS.map((f) => f.hex)])];
  const colourName = (hex: string) => FABRIC_COLORS.find((f) => f.hex.toLowerCase() === hex.toLowerCase())?.name[lang] ?? hex;
  const designSize = design ? { w: Math.round((design.maxX - design.minX) * 10) / 10, h: Math.round((design.maxY - design.minY) * 10) / 10 } : null;
  const busy = !!(pattern && design && (mode !== 'photo' || photo) && (topPending || !stitches || !raster.current.get('base', stitches, rmode)));
  const shown = scene(W, H, PAD, false);
  const percent = shown.m ? Math.round((Math.hypot(shown.m[0], shown.m[1]) / (PX_PER_MM * dpr)) * 100) : null;

  const scenes = [
    { id: 'fabric', label: t('finalLook.onFabric') },
    ...PRODUCTS.map((g) => ({ id: g.id, label: productName(g.name[lang]) })),
    { id: 'photo', label: t('preview.onPhoto') },
  ];
  const sceneId = mode === 'product' ? views[0].id : mode;
  // Arrow keys move through the strip (one tab stop, radio group pattern).
  const onStripKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const i = scenes.findIndex((s) => s.id === sceneId);
    const next = { ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i - 1, ArrowUp: i - 1, Home: 0, End: scenes.length - 1 }[e.key];
    if (next === undefined) return;
    e.preventDefault();
    const k = (next + scenes.length) % scenes.length;
    pickScene(scenes[k].id);
    e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')[k]?.focus();
  };
  const zooms: { id: Preset; label: string; name: string }[] = [
    { id: 'fit', label: t('finalLook.fit'), name: t('finalLook.fit') },
    { id: 'true', label: t('finalLook.trueSize'), name: t('finalLook.trueSize') },
    { id: 'x2', label: '2×', name: t('finalLook.closeUp', { n: 2 }) },
    { id: 'x4', label: '4×', name: t('finalLook.closeUp', { n: 4 }) },
  ];

  return (
    <Modal open onClose={onClose} title={t('finalLook.title')} size="full" className="k-final-modal">
      <div className="k-preview">
        <div className="k-final-main">
          <div className={`k-preview-stage${mode === 'photo' && photoTool === 'calibrate' ? ' calibrate' : ''}`} ref={setStage}>
            <canvas
              ref={canvasRef}
              className="k-preview-canvas"
              style={{ width: size.w, height: size.h }}
              tabIndex={0}
              role="img"
              aria-label={mode === 'fabric' ? t('finalLook.canvasLabel') : t('preview.canvasLabel', { item: mode === 'photo' ? t('preview.myPhoto') : garment.name[lang] })}
              onPointerDown={onPointerDown}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
              onPointerCancel={onPointerUp}
              onKeyDown={onKeyDown}
            />
            {!design && <div className="k-preview-empty">{t('preview.empty')}</div>}
            {busy && (
              <div className="k-final-busy" aria-live="polite">
                <span>
                  <LoaderCircle size={16} className="k-spin" aria-hidden /> {t('finalLook.rendering')}
                </span>
              </div>
            )}
            {!realistic && (
              <p className="k-final-note">
                <Laptop size={13} aria-hidden /> {t('finalLook.webNote')}
              </p>
            )}
            {mode === 'photo' && !photo && (
              <button type="button" className="k-dropzone k-preview-photo-pick" onClick={() => void pickPhoto()}>
                <Camera size={28} aria-hidden />
                <span>{t('preview.pickPhoto')}</span>
                <span className="k-muted">{t('preview.photoHint')}</span>
              </button>
            )}
            {shown.m && (
              <div className="k-final-zoom" role="group" aria-label={t('finalLook.zoom')}>
                {zooms.map((z) => (
                  <button
                    key={z.id}
                    type="button"
                    className={`k-btn small${preset === z.id ? ' active' : ''}`}
                    aria-label={z.name}
                    aria-pressed={preset === z.id}
                    title={z.id === 'true' ? t('finalLook.trueSizeTip') : undefined}
                    onClick={() => zoomTo(z.id)}
                  >
                    {z.label}
                  </button>
                ))}
                {percent !== null && (
                  <span className="k-final-zoom-value" title={t('finalLook.percentTip')}>
                    {percent} %
                  </span>
                )}
              </div>
            )}
          </div>
          <div className="k-final-scenes" role="radiogroup" aria-label={t('preview.mode')} onKeyDown={onStripKey}>
            {scenes.map((s) => (
              <button
                key={s.id}
                type="button"
                role="radio"
                aria-checked={s.id === sceneId}
                tabIndex={s.id === sceneId ? 0 : -1}
                className="k-final-scene"
                onClick={() => pickScene(s.id)}
              >
                <span className="k-final-thumb" aria-hidden>
                  {s.id === 'fabric' ? (
                    <span className="k-final-thumb-fabric" style={{ backgroundColor: fabricColor }} />
                  ) : s.id === 'photo' ? (
                    photo ? <img src={photo.url} alt="" /> : <Camera size={22} />
                  ) : (
                    <img src={thumbs()[s.id]} alt="" />
                  )}
                </span>
                <span className="k-final-scene-label">{s.label}</span>
              </button>
            ))}
          </div>
        </div>
        <div className="k-preview-side">
          {mode === 'fabric' && <p className="k-field-hint">{t('finalLook.fabricHint')}</p>}
          {mode === 'product' && (
            <>
              {views.length > 1 && (
                <Segmented<string>
                  ariaLabel={t('preview.view')}
                  value={garment.id}
                  options={views.map((v) => ({ value: v.id, label: t(`preview.views.${v.view}`) }))}
                  onChange={(id) => chooseView(id, true)}
                />
              )}
              <div className="k-preview-label">{t('preview.colour')}</div>
              <div className="k-preview-swatches" role="radiogroup" aria-label={t('preview.colour')}>
                {colours.map((hex) => (
                  <button
                    key={hex}
                    type="button"
                    role="radio"
                    aria-checked={hex.toLowerCase() === colour.toLowerCase()}
                    className={`k-preview-swatch${hex.toLowerCase() === colour.toLowerCase() ? ' selected' : ''}`}
                    style={{ background: hex }}
                    title={colourName(hex)}
                    aria-label={colourName(hex)}
                    onClick={() => setColour(hex)}
                  />
                ))}
                <label className="k-preview-swatch custom" title={t('preview.customColour')}>
                  <input type="color" aria-label={t('preview.customColour')} value={normalizeColor(colour) ?? '#ffffff'} onChange={(e) => setColour(e.target.value)} />
                </label>
              </div>
              <div className="k-preview-label">{t('preview.placement')}</div>
              <div className="k-preview-placements" role="radiogroup" aria-label={t('preview.placement')}>
                {garment.placements.map((p) => {
                  const fits = design ? placementTransform(garment, p.id, design).fits : true;
                  return (
                    <button
                      key={p.id}
                      type="button"
                      role="radio"
                      aria-checked={p.id === placement.id}
                      className={`k-preview-placement${p.id === placement.id ? ' selected' : ''}`}
                      onClick={() => {
                        setPlacementId(p.id);
                        setOffset({ x: 0, y: 0 });
                      }}
                    >
                      <span>{p.name[lang]}</span>
                      <span className={fits ? 'k-muted' : 'k-preview-warn'}>
                        {t('preview.areaSize', { w: p.maxSize.width, h: p.maxSize.height })}
                      </span>
                    </button>
                  );
                })}
              </div>
              {pt && designSize && (
                <p className={`k-preview-fit${pt.fits ? ' ok' : ' warn'}`} role="status">
                  {pt.fits
                    ? t('preview.fits', { w: designSize.w, h: designSize.h, aw: placement.maxSize.width, ah: placement.maxSize.height })
                    : t('preview.tooLarge', {
                        w: designSize.w,
                        h: designSize.h,
                        aw: placement.maxSize.width,
                        ah: placement.maxSize.height,
                        percent: Math.floor(pt.fitScale * 100),
                      })}
                </p>
              )}
              <p className="k-field-hint">
                <Move size={12} aria-hidden /> {t('preview.dragHint')}
                {(offset.x !== 0 || offset.y !== 0) && (
                  <>
                    {' '}
                    <button type="button" className="k-link-btn" onClick={() => setOffset({ x: 0, y: 0 })}>
                      {t('preview.recenter')}
                    </button>
                  </>
                )}
              </p>
            </>
          )}
          {mode === 'photo' && (
            <>
              <button type="button" className="k-btn small" onClick={() => void pickPhoto()}>
                <Camera size={14} aria-hidden /> {photo ? t('preview.changePhoto') : t('preview.pickPhoto')}
              </button>
              {photo && (
                <>
                  <Segmented<'move' | 'calibrate'>
                    ariaLabel={t('preview.photoTool')}
                    value={photoTool}
                    options={[
                      { value: 'move', label: t('preview.moveDesign') },
                      { value: 'calibrate', label: t('preview.calibrate') },
                    ]}
                    onChange={setPhotoTool}
                  />
                  {photoTool === 'calibrate' && (
                    <div className="k-preview-calibrate">
                      <p className="k-field-hint">
                        <Ruler size={12} aria-hidden /> {t('preview.calibrateHint')}
                      </p>
                      <label className="k-inline-field">
                        {t('preview.knownLength')}
                        <NumberInput value={lineMm} min={1} max={5000} step={1} decimals={0} unit={t('units.mm')} ariaLabel={t('preview.knownLength')} onCommit={(v) => setLineMm(v)} />
                      </label>
                      <button
                        type="button"
                        className="k-btn primary small"
                        disabled={!line || calibrate(line.a, line.b, lineMm) === null}
                        onClick={() => {
                          const v = line ? calibrate(line.a, line.b, lineMm) : null;
                          if (v) {
                            setPxPerMm(v);
                            setPhotoTool('move');
                          }
                        }}
                      >
                        {t('preview.applyScale')}
                      </button>
                    </div>
                  )}
                  <p className="k-field-hint" role="status">
                    {pxPerMm ? t('preview.scaleSet', { value: Math.round(pxPerMm * 100) / 100 }) : t('preview.scaleUnset')}
                  </p>
                  <NumberField label={t('preview.rotation')} value={photoRot} min={-180} max={180} step={1} decimals={0} unit="°" slider onPreview={setPhotoRot} onCommit={setPhotoRot} />
                </>
              )}
            </>
          )}
          <SwitchRow label={t('finalLook.allStitches')} hint={t('finalLook.allStitchesHint')} checked={allStitches} onChange={setAllStitches} />
          <p className="k-field-hint">{t('finalLook.panHint')}</p>
          <div className="k-preview-actions">
            <Segmented<'1600' | '4000'>
              ariaLabel={t('preview.exportSize')}
              value={exportSize}
              options={[
                { value: '1600', label: t('preview.sizePx', { px: 1600 }) },
                { value: '4000', label: t('preview.sizePx', { px: 4000 }) },
              ]}
              onChange={setExportSize}
            />
            <button type="button" className="k-btn primary" disabled={exporting || !design || topPending || (mode === 'photo' && !photo)} aria-busy={exporting} onClick={() => void exportPng()}>
              {exporting ? <LoaderCircle size={15} className="k-spin" aria-hidden /> : <Download size={15} aria-hidden />}
              {exporting ? t('preview.exporting') : t('preview.export')}
            </button>
            {/* ui-production (K3, OU-05) */}
            <button type="button" className="k-btn" disabled={exporting || !design || topPending || (mode === 'photo' && !photo)} onClick={() => void onApprovalSheet()} title={t('prod.report.useMockupHint')}>
              <BadgeCheck size={15} aria-hidden /> {t('prod.report.useMockup')}
            </button>
          </div>
          {mode === 'product' && (
            <p className="k-field-hint k-preview-note">
              <Shirt size={12} aria-hidden /> {t('preview.note')}
            </p>
          )}
        </div>
      </div>
    </Modal>
  );
}
