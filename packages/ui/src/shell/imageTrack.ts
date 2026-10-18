// Image track of wave K1 (ui-shell): crop / adjustments / thread chart for image → embroidery
// (AD-03, AD-04, AD-05), the live colour-reduction preview scheduler, and the click-to-digitize
// mode of the region tool (IN-20) with its user-facing refusals.

import type { AutoDigitizeOptions, RegionMode } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';

// ----- preferences ------------------------------------------------------------------------------

/** The last image adjustments, chart and click mode of this user (host setting `ui.imagePrefs`). */
export interface ImagePrefs {
  /** -1 … 1 (0 = unchanged). */
  brightness: number;
  /** -1 … 1 (0 = unchanged). */
  contrast: number;
  /** 0 … 1 (0 = off). */
  sharpen: number;
  /** Thread chart id for colour matching; null = the image's own colours. */
  thread_chart: string | null;
  /** What a click with "Digitize region" makes. */
  region_mode: RegionMode;
}

export const IMAGE_PREFS_SETTING = 'ui.imagePrefs';
export const REGION_MODES: readonly RegionMode[] = ['fill', 'satin', 'centre_run', 'outline_run'];
export const DEFAULT_IMAGE_PREFS: ImagePrefs = { brightness: 0, contrast: 0, sharpen: 0, thread_chart: null, region_mode: 'fill' };

const clampNum = (v: unknown, lo: number, hi: number, d: number) => (typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : d);

export function sanitizeImagePrefs(v: unknown): ImagePrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof ImagePrefs, unknown>>;
  return {
    brightness: clampNum(o.brightness, -1, 1, 0),
    contrast: clampNum(o.contrast, -1, 1, 0),
    sharpen: clampNum(o.sharpen, 0, 1, 0),
    thread_chart: typeof o.thread_chart === 'string' && o.thread_chart.length > 0 && o.thread_chart.length <= 64 ? o.thread_chart : null,
    region_mode: REGION_MODES.includes(o.region_mode as RegionMode) ? (o.region_mode as RegionMode) : 'fill',
  };
}

export function setImagePrefs(c: Controller, patch: Partial<ImagePrefs>): void {
  const next = sanitizeImagePrefs({ ...c.store.getState().imagePrefs, ...patch });
  c.store.setState({ imagePrefs: next });
  void c.root.host.saveSetting(IMAGE_PREFS_SETTING, next).catch(() => undefined);
}

/** A chart id that this engine knows (a stale saved id falls back to the image colours). */
export function knownChart(s: Pick<AppState, 'charts'>, id: string | null): string | null {
  return id && s.charts.some((c) => c.id === id) ? id : null;
}

/** Region tool options: the click mode and the remembered thread chart. */
export function regionOptions(s: Pick<AppState, 'imagePrefs' | 'charts'>): Partial<AutoDigitizeOptions> {
  return { region_mode: s.imagePrefs.region_mode, thread_chart: knownChart(s, s.imagePrefs.thread_chart) };
}

// ----- region refusals (IN-20) -------------------------------------------------------------------

/**
 * The engine refuses some clicks with a message that names the remedy ("… too wide for satin …; use
 * fill", "… no centre line …; use fill or outline run"). Returns the kind and the suggested mode.
 */
export function regionRefusal(message: string): { kind: 'tooWide' | 'noCentre'; widthMm: number | null; suggest: RegionMode } | null {
  if (/too wide for satin/i.test(message)) {
    const m = /about\s+([\d.]+)\s*mm/i.exec(message);
    return { kind: 'tooWide', widthMm: m ? Number(m[1]) : null, suggest: 'fill' };
  }
  if (/no centre line/i.test(message)) return { kind: 'noCentre', widthMm: null, suggest: 'outline_run' };
  return null;
}

/**
 * Show a refusal as a warning toast in the user's language with the suggested mode as its action
 * (switches the click mode and digitizes the same spot again). false = not a refusal.
 */
export function regionRefusalToast(c: Controller, message: string, point: { x: number; y: number }): boolean {
  const r = regionRefusal(message);
  if (!r) return false;
  const t = c.t;
  const text =
    r.kind === 'tooWide'
      ? r.widthMm !== null
        ? t('shell.image.tooWide', { width: r.widthMm.toFixed(1) })
        : t('shell.image.tooWideNoSize')
      : t('shell.image.noCentre');
  c.toast('warning', text, {
    label: t(`shell.image.use.${r.suggest}`),
    run: () => {
      setImagePrefs(c, { region_mode: r.suggest });
      void c.digitizeRegion(point);
    },
  });
  return true;
}

// ----- live preview scheduler (AD-04) ------------------------------------------------------------

/**
 * Latest-wins scheduling for the colour preview: never more than one engine call in flight, at most
 * one call started per `gapMs` (start to start), the newest options always win and none is lost at
 * the end of a drag. The first call (warm-up) starts at once. Sliders never wait for it.
 */
export class PreviewScheduler<O, R> {
  private pending: O | null = null;
  private inflight = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private lastStart = -Infinity;
  private disposed = false;
  /** Request timestamps, to report latency (newest pending request time). */
  private pendingAt = 0;

  constructor(
    private readonly call: (o: O) => Promise<R>,
    private readonly done: (r: R, latencyMs: number, o: O) => void,
    private readonly failed: (e: unknown, o: O) => void,
    private readonly gapMs = 60,
    private readonly now: () => number = () => performance.now(),
  ) {}

  request(o: O): void {
    if (this.disposed) return;
    this.pending = o;
    this.pendingAt = this.now();
    this.pump();
  }

  private pump(): void {
    if (this.inflight || this.timer || this.pending === null || this.disposed) return;
    const wait = Math.max(0, this.lastStart + this.gapMs - this.now());
    if (wait > 0) {
      this.timer = setTimeout(() => {
        this.timer = null;
        this.pump();
      }, wait);
      return;
    }
    const o = this.pending;
    const at = this.pendingAt;
    this.pending = null;
    this.inflight = true;
    this.lastStart = this.now();
    this.call(o).then(
      (r) => {
        this.inflight = false;
        if (!this.disposed) this.done(r, this.now() - at, o);
        this.pump();
      },
      (e) => {
        this.inflight = false;
        if (!this.disposed) this.failed(e, o);
        this.pump();
      },
    );
  }

  dispose(): void {
    this.disposed = true;
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
  }
}

// ----- crop (AD-03) ------------------------------------------------------------------------------

export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type CropHandle = 'move' | 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';

/** Smallest crop side (image px). */
export const MIN_CROP_PX = 8;

/**
 * Move one handle of `r` by (dx, dy) image pixels, clamped to the image and to a minimum size.
 * Fractional pixels are kept (the engine accepts them).
 */
export function dragCrop(r: CropRect, handle: CropHandle, dx: number, dy: number, imgW: number, imgH: number): CropRect {
  let x0 = r.x;
  let y0 = r.y;
  let x1 = r.x + r.width;
  let y1 = r.y + r.height;
  if (handle === 'move') {
    const nx = Math.min(Math.max(0, x0 + dx), imgW - r.width);
    const ny = Math.min(Math.max(0, y0 + dy), imgH - r.height);
    return { x: nx, y: ny, width: r.width, height: r.height };
  }
  if (handle.includes('w')) x0 = Math.min(Math.max(0, x0 + dx), x1 - MIN_CROP_PX);
  if (handle.includes('e')) x1 = Math.max(Math.min(imgW, x1 + dx), x0 + MIN_CROP_PX);
  if (handle.includes('n')) y0 = Math.min(Math.max(0, y0 + dy), y1 - MIN_CROP_PX);
  if (handle.includes('s')) y1 = Math.max(Math.min(imgH, y1 + dy), y0 + MIN_CROP_PX);
  return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

/** null when the crop covers (practically) the whole image. */
export function effectiveCrop(r: CropRect | null, imgW: number, imgH: number): CropRect | null {
  if (!r) return null;
  const whole = r.x <= 0.5 && r.y <= 0.5 && r.width >= imgW - 1 && r.height >= imgH - 1;
  return whole ? null : { x: round2(r.x), y: round2(r.y), width: round2(r.width), height: round2(r.height) };
}

const round2 = (v: number) => Math.round(v * 100) / 100;
