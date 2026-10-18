// Product preview (D-37): the design's stitches at true scale on a garment or item from
// @kasnak/garments (or on the user's own photo), with fabric colour, placement presets, a
// fits / too-large hint and PNG export of the mock-up.
//
// Drawing: garment SVG → stitch layer (realistic render of the design, transformed by the
// placement matrix, with the garment's shading mask composited `source-atop` onto the stitches
// only) → placement outline (screen only). The same scene is drawn into a larger canvas for export.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Camera, Download, LoaderCircle, Move, Ruler, Shirt } from 'lucide-react';
import {
  CATEGORY_NAMES,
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
import { createRenderer, type StitchRenderer } from '../../canvas/renderer';
import { unionRects } from '../../lib/geometry';
import { safeFileStem } from '../../lib/format';
import { applyMatrix, calibrate, compose, fitBounds, fitMatrix, photoMatrix, productName, rectToBounds, withOffset, type BoundsLike, type Matrix } from '../../lib/preview';
import { documentName } from '../../store/store';
import { Modal } from '../common/Modal';
import { FieldRow, NumberField, Segmented, Select } from '../common/controls';
import { NumberInput } from '../common/NumberInput';
// ui-production (K3, OU-05): this mock-up on the customer approval sheet
import { BadgeCheck } from 'lucide-react';
import { sendMockupToApproval } from '../../production/mockup';

type Mode = 'product' | 'photo';
interface Photo {
  name: string;
  url: string;
  img: HTMLImageElement;
  width: number;
  height: number;
}

/** Placement that fits the design, else the first one. */
export function bestPlacement(g: Garment, design: BoundsLike | null): string {
  if (!design) return g.placements[0].id;
  const fit = g.placements.find((p) => placementTransform(g, p.id, design).fits);
  return (fit ?? g.placements[0]).id;
}

export function ProductPreview({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const lang = i18n.language.startsWith('tr') ? 'tr' : 'en';
  const pattern = useApp((s) => s.pattern);
  const boundsMap = useApp((s) => s.bounds);
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const design = useMemo(() => {
    const r = unionRects(Object.values(boundsMap));
    return r ? rectToBounds(r) : null;
  }, [boundsMap]);
  const realistic = c.engine.features.realisticRender;

  // ----- choices ---------------------------------------------------------------------------
  const [mode, setMode] = useState<Mode>('product');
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
    if (typeof URL.createObjectURL !== 'function' || typeof Image === 'undefined') return;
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
  }, [garment, colour]);

  // ----- drawing ---------------------------------------------------------------------------
  // Callback ref: the dialog content mounts after the first effect pass (portal).
  const [stage, setStage] = useState<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState({ w: 800, h: 600 });
  const raster = useRef(new StitchRaster());
  useEffect(() => () => raster.current.dispose(), []);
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

  /** The scene's geometry for a canvas of w×h px: base placement and design → canvas matrix. */
  const scene = (w: number, h: number, pad: number, forExport: boolean) => {
    if (mode === 'photo' && !photo) return { fit: { zoom: 1, ox: 0, oy: 0 }, base: null, mask: null, m: null };
    if (mode === 'photo' && photo) {
      const fit = forExport ? { zoom: 1, ox: 0, oy: 0 } : fitBounds({ minX: 0, minY: 0, maxX: photo.width, maxY: photo.height }, w, h, pad);
      const center = photoPos ?? { x: photo.width / 2, y: photo.height / 2 };
      const ppm = pxPerMm ?? photo.width / 400; // before calibration: the photo is ~40 cm wide
      const m = design ? compose(fitMatrix(fit), photoMatrix(design, center, ppm, photoRot)) : null;
      return { fit, base: { img: photo.img as CanvasImageSource, w: photo.width, h: photo.height }, mask: null, m };
    }
    const b = garment.itemBoundsMm;
    const margin = 0.04 * Math.max(b.maxX - b.minX, b.maxY - b.minY);
    const fit = fitBounds({ minX: b.minX - margin, minY: b.minY - margin, maxX: b.maxX + margin, maxY: b.maxY + margin }, w, h, pad);
    const m = pt ? compose(fitMatrix(fit), withOffset(pt.matrix, offset.x, offset.y)) : null;
    return {
      fit,
      base: baseImg ? { img: baseImg as CanvasImageSource, w: garment.sizeMm.width, h: garment.sizeMm.height } : null,
      mask: maskImg,
      m,
    };
  };

  const drawScene = (ctx: CanvasRenderingContext2D, w: number, h: number, pad: number, forExport: boolean) => {
    const sc = scene(w, h, pad, forExport);
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (forExport && mode === 'product') {
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, w, h);
    }
    if (sc.base) ctx.drawImage(sc.base.img, sc.fit.ox, sc.fit.oy, sc.base.w * sc.fit.zoom, sc.base.h * sc.fit.zoom);
    if (pattern && design && sc.m) {
      const scale = Math.hypot(sc.m[0], sc.m[1]);
      const pad2 = 2; // mm around the object bounds (pull compensation, thread width)
      const rb = { minX: design.minX - pad2, minY: design.minY - pad2, maxX: design.maxX + pad2, maxY: design.maxY + pad2 };
      const img = raster.current.render(pattern, rb, scale, realistic ? 'realistic' : 'flat');
      const layer = document.createElement('canvas');
      layer.width = w;
      layer.height = h;
      const l = layer.getContext('2d');
      if (img && l) {
        l.setTransform(...sc.m);
        l.drawImage(img, rb.minX, rb.minY, rb.maxX - rb.minX, rb.maxY - rb.minY);
        if (sc.mask) {
          // Folds and volume on the stitches only.
          l.setTransform(1, 0, 0, 1, 0, 0);
          l.globalCompositeOperation = 'source-atop';
          l.globalAlpha = 0.85;
          l.drawImage(sc.mask, sc.fit.ox, sc.fit.oy, garment.sizeMm.width * sc.fit.zoom, garment.sizeMm.height * sc.fit.zoom);
        }
        ctx.drawImage(layer, 0, 0);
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
    drawScene(ctx, W, H, 28 * dpr, false);
  });

  // ----- pointer: drag the design / photo tools ---------------------------------------------
  const drag = useRef<{ x: number; y: number; start: Point; startLine?: Point } | null>(null);
  const canvasPoint = (e: React.PointerEvent) => {
    const r = canvasRef.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left) * dpr, y: (e.clientY - r.top) * dpr };
  };
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || !canvasRef.current) return;
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    const p = canvasPoint(e);
    const sc = scene(W, H, 28 * dpr, false);
    const local = { x: (p.x - sc.fit.ox) / sc.fit.zoom, y: (p.y - sc.fit.oy) / sc.fit.zoom };
    if (mode === 'photo' && photo && photoTool === 'calibrate') {
      drag.current = { x: p.x, y: p.y, start: local, startLine: local };
      setLine({ a: local, b: local });
      return;
    }
    const start = mode === 'photo' ? (photoPos ?? { x: (photo?.width ?? 0) / 2, y: (photo?.height ?? 0) / 2 }) : offset;
    drag.current = { x: p.x, y: p.y, start };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d || !canvasRef.current) return;
    const p = canvasPoint(e);
    const sc = scene(W, H, 28 * dpr, false);
    if (d.startLine) {
      setLine({ a: d.startLine, b: { x: (p.x - sc.fit.ox) / sc.fit.zoom, y: (p.y - sc.fit.oy) / sc.fit.zoom } });
      return;
    }
    const dx = (p.x - d.x) / sc.fit.zoom;
    const dy = (p.y - d.y) / sc.fit.zoom;
    if (mode === 'photo') setPhotoPos({ x: d.start.x + dx, y: d.start.y + dy });
    else setOffset({ x: Math.round((d.start.x + dx) * 10) / 10, y: Math.round((d.start.y + dy) * 10) / 10 });
  };
  const onPointerUp = () => {
    drag.current = null;
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 10 : 1;
    const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = dirs[e.key];
    if (!dir || mode !== 'product') return;
    e.preventDefault();
    setOffset((o) => ({ x: o.x + dir[0] * step, y: o.y + dir[1] * step }));
  };

  // ----- actions ---------------------------------------------------------------------------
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
    const what = mode === 'photo' ? 'photo' : garment.id;
    const saved = await c.root.host
      .saveFile({ title: t('preview.export'), defaultName: `${safeFileStem(name, 'design')}-${what}.png`, filters: [{ name: 'PNG', extensions: ['png'] }], data })
      .catch(() => null);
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
      const label = mode === 'photo' ? t('preview.myPhoto') : `${garment.name[lang]} · ${placement.name[lang]}`;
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
      const b = garment.itemBoundsMm;
      const ppm = maxPx / (1.08 * Math.max(b.maxX - b.minX, b.maxY - b.minY));
      w = Math.round((b.maxX - b.minX) * ppm * 1.08);
      h = Math.round((b.maxY - b.minY) * ppm * 1.08);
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
      if (pattern && design && sc.m) {
        const exp = document.createElement('canvas');
        exp.width = w;
        exp.height = h;
        const e2 = exp.getContext('2d');
        if (e2) {
          drawPhotoStitches(e2, s, sc.m);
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

  /** Stitches on the photo for export: design → photo px matrix scaled to the export size. */
  const drawPhotoStitches = (l: CanvasRenderingContext2D, s: number, m: Matrix) => {
    if (!pattern || !design) return;
    const mm: Matrix = [m[0] * s, m[1] * s, m[2] * s, m[3] * s, m[4] * s, m[5] * s];
    const rb = { minX: design.minX - 2, minY: design.minY - 2, maxX: design.maxX + 2, maxY: design.maxY + 2 };
    const img = raster.current.render(pattern, rb, Math.hypot(mm[0], mm[1]), realistic ? 'realistic' : 'flat');
    if (!img) return;
    l.setTransform(...mm);
    l.drawImage(img, rb.minX, rb.minY, rb.maxX - rb.minX, rb.maxY - rb.minY);
  };

  // ----- sidebar ---------------------------------------------------------------------------
  const products = GARMENTS.filter((g, i) => GARMENTS.findIndex((x) => x.productId === g.productId) === i);
  const productOptions = products.map((g) => ({ value: g.id, label: productName(g.name[lang]), group: CATEGORY_NAMES[g.category][lang] }));
  const colours = [...new Set([...garment.defaultColors, ...FABRIC_COLORS.map((f) => f.hex)])];
  const colourName = (hex: string) => FABRIC_COLORS.find((f) => f.hex.toLowerCase() === hex.toLowerCase())?.name[lang] ?? hex;
  const designSize = design ? { w: Math.round((design.maxX - design.minX) * 10) / 10, h: Math.round((design.maxY - design.minY) * 10) / 10 } : null;

  return (
    <Modal open onClose={onClose} title={t('preview.title')} size="lg" className="k-preview-modal">
      <div className="k-preview">
        <div
          className={`k-preview-stage${mode === 'photo' && photoTool === 'calibrate' ? ' calibrate' : ''}`}
          ref={setStage}
        >
          <canvas
            ref={canvasRef}
            className="k-preview-canvas"
            style={{ width: size.w, height: size.h }}
            tabIndex={0}
            role="img"
            aria-label={t('preview.canvasLabel', { item: mode === 'photo' ? t('preview.myPhoto') : garment.name[lang] })}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={onPointerUp}
            onKeyDown={onKeyDown}
          />
          {!design && <div className="k-preview-empty">{t('preview.empty')}</div>}
          {mode === 'photo' && !photo && (
            <button type="button" className="k-dropzone k-preview-photo-pick" onClick={() => void pickPhoto()}>
              <Camera size={28} aria-hidden />
              <span>{t('preview.pickPhoto')}</span>
              <span className="k-muted">{t('preview.photoHint')}</span>
            </button>
          )}
        </div>
        <div className="k-preview-side">
          <Segmented<Mode>
            ariaLabel={t('preview.mode')}
            value={mode}
            options={[
              { value: 'product', label: t('preview.onProduct') },
              { value: 'photo', label: t('preview.onPhoto') },
            ]}
            onChange={(m) => setMode(m)}
          />
          {mode === 'product' ? (
            <>
              <FieldRow label={t('preview.item')} htmlFor="k-preview-item">
                <Select
                  id="k-preview-item"
                  ariaLabel={t('preview.item')}
                  value={views[0].id}
                  options={productOptions}
                  onChange={(id) => chooseView(id, false)}
                />
              </FieldRow>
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
          ) : (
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
            <button type="button" className="k-btn primary" disabled={exporting || !design || (mode === 'photo' && !photo)} aria-busy={exporting} onClick={() => void exportPng()}>
              {exporting ? <LoaderCircle size={15} className="k-spin" aria-hidden /> : <Download size={15} aria-hidden />}
              {exporting ? t('preview.exporting') : t('preview.export')}
            </button>
            {/* ui-production (K3, OU-05) */}
            <button type="button" className="k-btn" disabled={exporting || !design || (mode === 'photo' && !photo)} onClick={() => void onApprovalSheet()} title={t('prod.report.useMockupHint')}>
              <BadgeCheck size={15} aria-hidden /> {t('prod.report.useMockup')}
            </button>
          </div>
          <p className="k-field-hint k-preview-note">
            <Shirt size={12} aria-hidden /> {t('preview.note')}
          </p>
        </div>
      </div>
    </Modal>
  );
}

/**
 * Realistic stitch render of the design into an offscreen canvas (design mm → px at `pxPerMm`),
 * copied to a 2D canvas so it can be composited later. Cached for the same pattern / area / scale.
 */
class StitchRaster {
  private glCanvas: HTMLCanvasElement | null = null;
  private renderer: StitchRenderer | null = null;
  private out: HTMLCanvasElement | null = null;
  private key: { pattern: PatternData; area: string; ppm: number; mode: string } | null = null;

  render(pattern: PatternData, area: BoundsLike, pxPerMm: number, mode: 'flat' | 'realistic'): HTMLCanvasElement | null {
    if (typeof document === 'undefined') return null;
    const bw = area.maxX - area.minX;
    const bh = area.maxY - area.minY;
    // Cap the raster at 4096 px; the canvas scales it the rest of the way.
    const ppm = Math.max(0.5, Math.min(pxPerMm, 4096 / Math.max(bw, bh)));
    const areaKey = `${area.minX},${area.minY},${area.maxX},${area.maxY}`;
    const k = this.key;
    if (k && this.out && k.pattern === pattern && k.area === areaKey && Math.abs(k.ppm - ppm) / ppm < 0.2 && k.mode === mode) return this.out;
    const w = Math.max(1, Math.round(bw * ppm));
    const h = Math.max(1, Math.round(bh * ppm));
    if (!this.glCanvas) {
      this.glCanvas = document.createElement('canvas');
      this.renderer = createRenderer(this.glCanvas);
    }
    const r = this.renderer!;
    r.resize(w, h, 1);
    r.setPattern(pattern.buffer, pattern.threads.map((th) => th.color));
    r.setView({ centerX: area.minX + bw / 2, centerY: area.minY + bh / 2, zoom: ppm });
    r.setOptions({ mode, showJumps: false, progress: undefined, background: undefined });
    r.render();
    const out = this.out ?? document.createElement('canvas');
    out.width = w;
    out.height = h;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = out.getContext('2d');
    } catch {
      ctx = null;
    }
    if (!ctx) return null;
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(this.glCanvas, 0, 0, w, h);
    this.out = out;
    this.key = { pattern, area: areaKey, ppm, mode };
    return out;
  }

  dispose(): void {
    this.renderer?.dispose();
    this.renderer = null;
    this.glCanvas = null;
    this.out = null;
  }
}
