// Canvas2D fallback (no WebGL2): same interface, flat mode only.
// Realistic mode is accepted but drawn flat. Strokes are batched per color run.

import { countStitches, decodeStitchBuffer } from './buffer';
import { buildPalette, parseHexColor } from './color';
import { buildSegments, instanceCountAtProgress, type SegmentList } from './segments';
import {
  computeFrameStyle,
  createFrameStyle,
  DEFAULT_OPTIONS,
  DEFAULT_OVERLAY_COLOR,
  DEFAULT_VIEW,
  JUMP_TINT_WEIGHT,
  jumpTintFor,
  maxBlockOf,
  mergeOptions,
} from './style';
import type { ExtendedRenderOptions, KasnakStitchRenderer, StitchBufferSource, ViewState } from './types';
import { isValidView } from './view';

const EMPTY: SegmentList = {
  count: 0,
  coords: new Float32Array(0),
  block: new Uint32Array(0),
  cmd: new Uint32Array(0),
  run: new Uint32Array(0),
};

/** Max segments per stroked path (keeps path building cheap in every browser). */
const MAX_PATH_SEGMENTS = 4096;

function rgbCss(r: number, g: number, b: number): string {
  return `rgb(${Math.round(r)} ${Math.round(g)} ${Math.round(b)})`;
}

export function createCanvas2DRenderer(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D): KasnakStitchRenderer {
  let disposed = false;
  let view: ViewState = { ...DEFAULT_VIEW };
  const options: ExtendedRenderOptions = { ...DEFAULT_OPTIONS };
  const frame = createFrameStyle();
  let cssWidth = 0;
  let cssHeight = 0;
  let requestedDpr = 1;

  let stitches: SegmentList = EMPTY;
  let jumps: SegmentList = EMPTY;
  let overlay: SegmentList = EMPTY;
  let stitchCss: string[] = ['rgb(0 0 0)'];
  let jumpCss: string[] = ['rgb(80 80 80)'];
  let palette: Uint8Array = new Uint8Array([0, 0, 0, 255]);
  let jumpGrey = jumpTintFor(undefined);
  let overlayCss = DEFAULT_OVERLAY_COLOR;
  let overlayAlpha = 1;
  let backgroundCss: string | null = null;
  let commandCount = 0;
  let stitchCount = 0;

  const dash: number[] = [0, 0];
  const noDash: number[] = [];
  let rafHandle = 0;
  let rafIsTimeout = false;
  let rafPending = false;
  const rafCallback = (): void => {
    rafPending = false;
    rafHandle = 0;
    render();
  };

  function strokeList(list: SegmentList, count: number, css: readonly string[] | null, single: string): void {
    let curBlock = -1;
    let inPath = 0;
    let lastX = NaN;
    let lastY = NaN;
    const c = list.coords;
    for (let i = 0; i < count; i++) {
      const b = css ? list.block[i] % css.length : 0;
      if (b !== curBlock || inPath >= MAX_PATH_SEGMENTS) {
        if (inPath > 0) ctx.stroke();
        ctx.beginPath();
        if (b !== curBlock) ctx.strokeStyle = css ? css[b] : single;
        curBlock = b;
        inPath = 0;
        lastX = NaN;
      }
      const o = i * 4;
      if (c[o] !== lastX || c[o + 1] !== lastY) ctx.moveTo(c[o], c[o + 1]);
      ctx.lineTo(c[o + 2], c[o + 3]);
      lastX = c[o + 2];
      lastY = c[o + 3];
      inPath++;
    }
    if (inPath > 0) ctx.stroke();
  }

  function render(): void {
    if (disposed) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (backgroundCss) {
      ctx.fillStyle = backgroundCss;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }
    if (cssWidth <= 0 || cssHeight <= 0) return;
    const dpr = canvas.width / cssWidth;
    const s = computeFrameStyle(frame, view.zoom, dpr, options);
    const k = s.pxPerMm;
    ctx.setTransform(k, 0, 0, k, (cssWidth / 2 - view.centerX * view.zoom) * dpr, (cssHeight / 2 - view.centerY * view.zoom) * dpr);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    const nStitches = instanceCountAtProgress(stitches.cmd, stitches.count, options.progress);
    if (nStitches > 0) {
      ctx.globalAlpha = s.patternAlpha;
      ctx.lineWidth = (2 * s.threadHalfWidthPx) / k;
      strokeList(stitches, nStitches, stitchCss, '');
    }
    if (options.showJumps) {
      const nJumps = instanceCountAtProgress(jumps.cmd, jumps.count, options.progress);
      if (nJumps > 0) {
        ctx.globalAlpha = s.jumpAlpha;
        ctx.lineWidth = (2 * s.jumpHalfWidthPx) / k;
        ctx.lineCap = 'butt';
        dash[0] = s.dashOnPx / k;
        dash[1] = (s.dashPeriodPx - s.dashOnPx) / k;
        ctx.setLineDash(dash);
        strokeList(jumps, nJumps, jumpCss, '');
        ctx.setLineDash(noDash);
        ctx.lineCap = 'round';
      }
    }
    if (overlay.count > 0) {
      ctx.globalAlpha = 0.3 * overlayAlpha;
      ctx.lineWidth = (2 * (s.overlayHalfWidthPx + s.glowPx * 0.6)) / k;
      strokeList(overlay, overlay.count, null, overlayCss);
      ctx.globalAlpha = overlayAlpha;
      ctx.lineWidth = (2 * s.overlayHalfWidthPx) / k;
      strokeList(overlay, overlay.count, null, overlayCss);
    }
    ctx.globalAlpha = 1;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
  }

  /** Jump colours: thread colour tinted towards a grey that contrasts with the background. */
  function updateJumpCss(): void {
    const w = JUMP_TINT_WEIGHT;
    const grey = jumpGrey * 255 * w;
    jumpCss = [];
    for (let i = 0; i + 3 < palette.length; i += 4) {
      jumpCss.push(rgbCss(palette[i] * (1 - w) + grey, palette[i + 1] * (1 - w) + grey, palette[i + 2] * (1 - w) + grey));
    }
  }

  function cancelScheduled(): void {
    if (rafPending) {
      if (rafIsTimeout) clearTimeout(rafHandle);
      else if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(rafHandle);
    }
    rafHandle = 0;
    rafPending = false;
  }

  return {
    get commandCount() {
      return commandCount;
    },
    get stitchCount() {
      return stitchCount;
    },
    get backend() {
      return 'canvas2d' as const;
    },
    get contextLost() {
      return false;
    },
    setPattern(buffer: StitchBufferSource, threadColors: string[]): void {
      if (disposed) return;
      const decoded = decodeStitchBuffer(buffer);
      const segs = buildSegments(decoded);
      palette = buildPalette(threadColors ?? [], maxBlockOf(decoded) + 1);
      stitchCss = [];
      for (let i = 0; i + 3 < palette.length; i += 4) stitchCss.push(rgbCss(palette[i], palette[i + 1], palette[i + 2]));
      updateJumpCss();
      stitches = segs.stitches;
      jumps = segs.jumps;
      commandCount = segs.commandCount;
      stitchCount = countStitches(decoded);
    },
    setOverlay(buffer: StitchBufferSource | null, color: string): void {
      if (disposed) return;
      const c = parseHexColor(color) ?? parseHexColor(DEFAULT_OVERLAY_COLOR) ?? [47, 128, 255, 255];
      overlayCss = rgbCss(c[0], c[1], c[2]);
      overlayAlpha = c[3] / 255;
      overlay = buffer === null ? EMPTY : buildSegments(decodeStitchBuffer(buffer)).stitches;
    },
    setView(next: ViewState): void {
      if (disposed || !isValidView(next)) return;
      view = { centerX: next.centerX, centerY: next.centerY, zoom: next.zoom };
    },
    setOptions(next: Partial<ExtendedRenderOptions>): void {
      if (disposed) return;
      mergeOptions(options, next);
      if ('background' in next) {
        const c = options.background === undefined ? null : parseHexColor(options.background);
        backgroundCss = c ? `rgb(${c[0]} ${c[1]} ${c[2]} / ${c[3] / 255})` : null;
        const grey = jumpTintFor(options.background);
        if (grey !== jumpGrey) {
          jumpGrey = grey;
          updateJumpCss();
        }
      }
    },
    resize(width: number, height: number, devicePixelRatio: number): void {
      if (disposed) return;
      cssWidth = Number.isFinite(width) && width > 0 ? width : 0;
      cssHeight = Number.isFinite(height) && height > 0 ? height : 0;
      requestedDpr = Number.isFinite(devicePixelRatio) && devicePixelRatio > 0 ? Math.min(devicePixelRatio, 8) : 1;
      const w = Math.max(1, Math.min(8192, Math.round(cssWidth * requestedDpr)));
      const h = Math.max(1, Math.min(8192, Math.round(cssHeight * requestedDpr)));
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
    },
    render,
    requestRender(): void {
      if (disposed || rafPending) return;
      rafPending = true;
      rafIsTimeout = typeof requestAnimationFrame !== 'function';
      rafHandle = rafIsTimeout ? setTimeout(rafCallback, 16) : requestAnimationFrame(rafCallback);
    },
    dispose(): void {
      if (disposed) return;
      disposed = true;
      cancelScheduled();
      stitches = EMPTY;
      jumps = EMPTY;
      overlay = EMPTY;
    },
  };
}

/** Renderer used when neither WebGL2 nor Canvas2D is available (e.g. jsdom): draws nothing. */
export function createNullRenderer(): KasnakStitchRenderer {
  let commandCount = 0;
  let stitchCount = 0;
  return {
    get commandCount() {
      return commandCount;
    },
    get stitchCount() {
      return stitchCount;
    },
    get backend() {
      return 'none' as const;
    },
    get contextLost() {
      return false;
    },
    setPattern(buffer: StitchBufferSource): void {
      const decoded = decodeStitchBuffer(buffer);
      commandCount = decoded.kind.length;
      stitchCount = countStitches(decoded);
    },
    setOverlay(): void {},
    setView(): void {},
    setOptions(): void {},
    resize(): void {},
    render(): void {},
    requestRender(): void {},
    dispose(): void {},
  };
}
