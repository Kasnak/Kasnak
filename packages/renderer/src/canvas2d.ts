// Canvas2D fallback (no WebGL2): same interface, flat mode only.
// Realistic mode is accepted but drawn flat. Strokes are batched per color run. The simulation
// extras (partial last stitch, loose jump threads, recent stitches, needle) are supported.

import { countStitches, decodeStitchBuffer } from './buffer';
import { buildPalette, parseHexColor } from './color';
import {
  buildSegments,
  createLayerProgress,
  layerProgress,
  looseProgress,
  type LooseThreadList,
  type SegmentList,
} from './segments';
import { buildSimulationIndex, createNeedleState, writeNeedleState, type SimulationIndex } from './simulation';
import { buildFunctionMarkers, buildNeedlePoints, markerCountAtProgress, type PointList } from './markers';
import {
  computeFrameStyle,
  createFrameStyle,
  DEFAULT_OPTIONS,
  DEFAULT_OVERLAY_COLOR,
  DEFAULT_RECENT_COLOR,
  DEFAULT_VIEW,
  JUMP_TINT_WEIGHT,
  jumpTintFor,
  markerColorsFor,
  maxBlockOf,
  mergeOptions,
  type ResolvedSimulation,
} from './style';
import type { DecodedStitches, ExtendedRenderOptions, KasnakStitchRenderer, OutlineLine, StitchBufferSource, ViewState } from './types';
import { isValidView } from './view';
import { drawFabricPieces, visibleFabrics, type FabricPiece } from './fabric';

const EMPTY: SegmentList = {
  count: 0,
  coords: new Float32Array(0),
  block: new Uint32Array(0),
  cmd: new Uint32Array(0),
  run: new Uint32Array(0),
};
const EMPTY_LOOSE: LooseThreadList = { ...EMPTY, start: new Uint32Array(0), cut: new Uint32Array(0) };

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
  let loose: LooseThreadList = EMPTY_LOOSE;
  let decoded: DecodedStitches | null = null;
  // Display-filter layers (built on demand while their option is on).
  let points: PointList | null = null;
  let markers: PointList | null = null;
  let outlines: readonly OutlineLine[] = [];
  let simIndex: SimulationIndex | null = null;
  let sim: ResolvedSimulation | null = null;
  let markerInk = 'rgb(33 38 46)';
  let markerHalo = 'rgb(255 255 255)';
  let recentCss = DEFAULT_RECENT_COLOR;
  const needle = createNeedleState();
  const stitchProg = createLayerProgress();
  const jumpProg = createLayerProgress();
  const looseProg = createLayerProgress();
  let stitchCss: string[] = ['rgb(0 0 0)'];
  let jumpCss: string[] = ['rgb(80 80 80)'];
  let palette: Uint8Array = new Uint8Array([0, 0, 0, 255]);
  let jumpGrey = jumpTintFor(undefined);
  let overlayCss = DEFAULT_OVERLAY_COLOR;
  let overlayAlpha = 1;
  let backgroundCss: string | null = null;
  let fabrics: FabricPiece[] = [];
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

  /**
   * Stroke segments [from, to) of a list, batched per colour run. Segment `partial` (absolute
   * index, -1 none) ends at the needle. `sagMm` > 0 bends each segment (loose threads).
   */
  function strokeRange(
    list: SegmentList,
    from: number,
    to: number,
    css: readonly string[] | null,
    single: string,
    partial: number,
    sagMm: number,
  ): void {
    let curBlock = -1;
    let inPath = 0;
    let lastX = NaN;
    let lastY = NaN;
    const c = list.coords;
    for (let i = from; i < to; i++) {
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
      const x0 = c[o];
      const y0 = c[o + 1];
      const x1 = i === partial ? needle.x : c[o + 2];
      const y1 = i === partial ? needle.y : c[o + 3];
      if (x0 !== lastX || y0 !== lastY) ctx.moveTo(x0, y0);
      if (sagMm > 0) {
        const dx = x1 - x0;
        const dy = y1 - y0;
        const len = Math.hypot(dx, dy) || 1;
        let nx = -dy / len;
        let ny = dx / len;
        if (ny < 0 || (ny === 0 && nx < 0)) {
          nx = -nx;
          ny = -ny;
        }
        const sag = Math.min(sagMm, 0.06 * len) * 2; // quadratic control point: twice the bulge
        ctx.quadraticCurveTo((x0 + x1) / 2 + nx * sag, (y0 + y1) / 2 + ny * sag, x1, y1);
      } else {
        ctx.lineTo(x1, y1);
      }
      lastX = x1;
      lastY = y1;
      inPath++;
    }
    if (inPath > 0) ctx.stroke();
  }

  /** Outlines: halo then line, screen-constant widths. */
  function drawOutlines(dpr: number): void {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    const ox = (cssWidth / 2 - view.centerX * view.zoom) * dpr;
    const oy = (cssHeight / 2 - view.centerY * view.zoom) * dpr;
    const k = view.zoom * dpr;
    ctx.lineJoin = 'round';
    for (const pass of [0, 1]) {
      for (const l of outlines) {
        const p = l.points;
        const n = Math.floor(p.length / 2);
        if (n < 2) continue;
        const c = parseHexColor(l.color) ?? [90, 90, 90, 255];
        const light = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255 > 0.62;
        ctx.globalAlpha = pass === 0 ? 0.8 : 1;
        ctx.strokeStyle = pass === 0 ? (light ? 'rgb(20 22 26)' : 'rgb(255 255 255)') : rgbCss(c[0], c[1], c[2]);
        ctx.lineWidth = (pass === 0 ? 3.4 : 1.4) * dpr;
        ctx.beginPath();
        ctx.moveTo(p[0] * k + ox, p[1] * k + oy);
        for (let i = 1; i < n; i++) ctx.lineTo(p[i * 2] * k + ox, p[i * 2 + 1] * k + oy);
        if (l.closed) ctx.closePath();
        ctx.stroke();
      }
    }
  }

  function ensureFilterLayers(): void {
    if (options.needlePoints === true && points === null && decoded) points = buildNeedlePoints(decoded);
    if (options.functionMarkers === true && markers === null && decoded) markers = buildFunctionMarkers(decoded);
  }

  /** Needle points: a dark dot with a light halo at each penetration (screen-sized). */
  function drawPoints(list: PointList, n: number, dpr: number): void {
    const s = frame;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    const ox = (cssWidth / 2 - view.centerX * view.zoom) * dpr;
    const oy = (cssHeight / 2 - view.centerY * view.zoom) * dpr;
    const k = view.zoom * dpr;
    for (const [style, r, a] of [
      [markerHalo, s.pointRadiusPx + 0.9 * dpr, 0.75 * s.pointAlpha],
      [markerInk, s.pointRadiusPx, s.pointAlpha],
    ] as const) {
      ctx.globalAlpha = a;
      ctx.fillStyle = style;
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const x = list.coords[i * 2] * k + ox;
        const y = list.coords[i * 2 + 1] * k + oy;
        ctx.moveTo(x + r, y);
        ctx.arc(x, y, r, 0, Math.PI * 2);
      }
      ctx.fill();
    }
  }

  /** Function markers: trim (red, ×), stop (amber, pause bars), colour change (next thread colour). */
  function drawMarkers(list: PointList, n: number, dpr: number): void {
    const R = frame.markerRadiusPx;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = options.dimmed === true ? 0.6 : 1;
    ctx.lineCap = 'round';
    const ox = (cssWidth / 2 - view.centerX * view.zoom) * dpr;
    const oy = (cssHeight / 2 - view.centerY * view.zoom) * dpr;
    const k = view.zoom * dpr;
    for (let i = 0; i < n; i++) {
      const x = list.coords[i * 2] * k + ox + list.slot[i] * (2 * R + 2 * dpr);
      const y = list.coords[i * 2 + 1] * k + oy;
      const kind = list.kind[i];
      ctx.fillStyle = 'rgb(20 23 28)';
      ctx.beginPath();
      ctx.arc(x, y, R + 1.4 * dpr, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = 'rgb(255 255 255)';
      ctx.beginPath();
      ctx.arc(x, y, R + 0.4 * dpr, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = kind === 2 ? 'rgb(204 33 33)' : kind === 4 ? 'rgb(204 107 5)' : stitchCss[list.block[i] % stitchCss.length];
      ctx.beginPath();
      ctx.arc(x, y, R - 1.2 * dpr, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = 'rgb(255 255 255)';
      ctx.lineWidth = Math.max(0.22 * R, 1.6 * dpr);
      ctx.beginPath();
      if (kind === 2) {
        const q = 0.42 * R;
        ctx.moveTo(x - q, y - q);
        ctx.lineTo(x + q, y + q);
        ctx.moveTo(x - q, y + q);
        ctx.lineTo(x + q, y - q);
      } else if (kind === 4) {
        const q = 0.4 * R;
        ctx.moveTo(x - 0.3 * R, y - q);
        ctx.lineTo(x - 0.3 * R, y + q);
        ctx.moveTo(x + 0.3 * R, y - q);
        ctx.lineTo(x + 0.3 * R, y + q);
      }
      ctx.stroke();
    }
  }

  function drawNeedle(dpr: number): void {
    const s = frame;
    const sx = ((needle.x - view.centerX) * view.zoom + cssWidth / 2) * dpr;
    const sy = ((needle.y - view.centerY) * view.zoom + cssHeight / 2) * dpr;
    const ring = s.needleRingPx;
    const dot = s.needleDotPx;
    const gapStart = Math.PI / 2 + 0.58; // open toe facing +y
    const gapEnd = Math.PI / 2 - 0.58 + Math.PI * 2;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.lineCap = 'round';
    // shadow
    ctx.globalAlpha = 0.22;
    ctx.strokeStyle = 'rgb(0 0 0)';
    ctx.lineWidth = s.needleStrokePx + 2 * dpr;
    ctx.beginPath();
    ctx.arc(sx + 1.2 * dpr, sy + 1.8 * dpr, ring, gapStart, gapEnd);
    ctx.stroke();
    ctx.fillStyle = 'rgb(0 0 0)';
    ctx.beginPath();
    ctx.arc(sx + 1.2 * dpr, sy + 1.8 * dpr, dot + dpr, 0, Math.PI * 2);
    ctx.fill();
    // translucent foot
    ctx.globalAlpha = 0.1;
    ctx.fillStyle = markerHalo;
    ctx.beginPath();
    ctx.arc(sx, sy, ring, 0, Math.PI * 2);
    ctx.fill();
    // ring: halo then ink
    ctx.globalAlpha = 0.55;
    ctx.strokeStyle = markerHalo;
    ctx.lineWidth = s.needleStrokePx + 2.4 * dpr;
    ctx.beginPath();
    ctx.arc(sx, sy, ring, gapStart, gapEnd);
    ctx.stroke();
    ctx.globalAlpha = 0.9;
    ctx.strokeStyle = markerInk;
    ctx.lineWidth = s.needleStrokePx;
    ctx.beginPath();
    ctx.arc(sx, sy, ring, gapStart, gapEnd);
    ctx.stroke();
    // needle dot
    ctx.globalAlpha = 0.6;
    ctx.fillStyle = markerHalo;
    ctx.beginPath();
    ctx.arc(sx, sy, dot + 1.2 * dpr, 0, Math.PI * 2);
    ctx.fill();
    ctx.globalAlpha = 1;
    ctx.fillStyle = 'rgb(150 156 166)';
    ctx.strokeStyle = 'rgb(32 34 38)';
    ctx.lineWidth = Math.max(1, dpr);
    ctx.beginPath();
    ctx.arc(sx, sy, dot, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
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
    // Appliqué fabric under the stitches (AP-07).
    if (fabrics.length) {
      const vis = visibleFabrics(fabrics, options.progress);
      if (vis.length) drawFabricPieces(ctx, vis, view, cssWidth, cssHeight, dpr);
    }
    const s = computeFrameStyle(frame, view.zoom, dpr, options);
    const k = s.pxPerMm;
    ctx.setTransform(k, 0, 0, k, (cssWidth / 2 - view.centerX * view.zoom) * dpr, (cssHeight / 2 - view.centerY * view.zoom) * dpr);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    const progress = options.progress;
    const total = commandCount;
    const fractional = progress !== undefined && progress > 0 && progress < total && progress % 1 !== 0;
    let haveNeedle = false;
    if (fractional || (sim !== null && sim.needle && total > 0)) {
      if (!simIndex && decoded) simIndex = buildSimulationIndex(decoded);
      haveNeedle = simIndex !== null && writeNeedleState(simIndex, progress, needle);
    }

    layerProgress(stitches.cmd, stitches.count, progress, total, stitchProg);
    if (!haveNeedle) stitchProg.partial = false;
    const nStitches = stitchProg.full + (stitchProg.partial ? 1 : 0);
    const stitchPartial = stitchProg.partial ? stitchProg.full : -1;
    if (nStitches > 0 && options.showStitches !== false) {
      ctx.globalAlpha = s.patternAlpha;
      ctx.lineWidth = (2 * s.threadHalfWidthPx) / k;
      strokeRange(stitches, 0, nStitches, stitchCss, '', stitchPartial, 0);
    }
    if (options.showJumps) {
      layerProgress(jumps.cmd, jumps.count, progress, total, jumpProg);
      if (!haveNeedle) jumpProg.partial = false;
      const nJumps = jumpProg.full + (jumpProg.partial ? 1 : 0);
      if (nJumps > 0) {
        ctx.globalAlpha = s.jumpAlpha;
        ctx.lineWidth = (2 * s.jumpHalfWidthPx) / k;
        ctx.lineCap = 'butt';
        dash[0] = s.dashOnPx / k;
        dash[1] = (s.dashPeriodPx - s.dashOnPx) / k;
        ctx.setLineDash(dash);
        strokeRange(jumps, 0, nJumps, jumpCss, '', jumpProg.partial ? jumpProg.full : -1, 0);
        ctx.setLineDash(noDash);
        ctx.lineCap = 'round';
      }
    }
    if (sim !== null) {
      if (sim.untrimmedJumps && loose.count > 0) {
        looseProgress(loose, progress, total, looseProg);
        if (!haveNeedle) looseProg.partial = false;
        const end = looseProg.full + (looseProg.partial ? 1 : 0);
        if (end > looseProg.first) {
          ctx.globalAlpha = options.dimmed === true ? 0.5 : 0.95;
          ctx.lineWidth = (2 * s.looseHalfWidthPx) / k;
          strokeRange(loose, looseProg.first, end, stitchCss, '', looseProg.partial ? looseProg.full : -1, s.looseSagPx / k);
        }
      }
      if (sim.recent > 0 && nStitches > 0) {
        const first = Math.max(0, nStitches - sim.recent);
        const n = nStitches - first;
        ctx.lineWidth = (2 * (s.threadHalfWidthPx + s.recentGlowPx * 0.7)) / k;
        for (let i = first; i < nStitches; i++) {
          ctx.globalAlpha = (0.4 * (i - first + 1)) / n;
          strokeRange(stitches, i, i + 1, null, recentCss, stitchPartial, 0);
        }
      }
    }
    if (outlines.length) {
      drawOutlines(dpr);
      ctx.setTransform(k, 0, 0, k, (cssWidth / 2 - view.centerX * view.zoom) * dpr, (cssHeight / 2 - view.centerY * view.zoom) * dpr);
    }
    if (options.needlePoints === true && points && points.count > 0 && s.pointAlpha > 0.01) {
      const n = markerCountAtProgress(points, progress, total);
      if (n > 0) drawPoints(points, n, dpr);
      ctx.setTransform(k, 0, 0, k, (cssWidth / 2 - view.centerX * view.zoom) * dpr, (cssHeight / 2 - view.centerY * view.zoom) * dpr);
    }
    if (options.functionMarkers === true && markers && markers.count > 0) {
      const n = markerCountAtProgress(markers, progress, total);
      if (n > 0) drawMarkers(markers, n, dpr);
      ctx.setTransform(k, 0, 0, k, (cssWidth / 2 - view.centerX * view.zoom) * dpr, (cssHeight / 2 - view.centerY * view.zoom) * dpr);
      ctx.lineCap = 'round';
    }
    if (overlay.count > 0) {
      ctx.globalAlpha = 0.3 * overlayAlpha;
      ctx.lineWidth = (2 * (s.overlayHalfWidthPx + s.glowPx * 0.6)) / k;
      strokeRange(overlay, 0, overlay.count, null, overlayCss, -1, 0);
      ctx.globalAlpha = overlayAlpha;
      ctx.lineWidth = (2 * s.overlayHalfWidthPx) / k;
      strokeRange(overlay, 0, overlay.count, null, overlayCss, -1, 0);
    }
    if (sim !== null && sim.needle && haveNeedle) drawNeedle(dpr);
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
      decoded = decodeStitchBuffer(buffer);
      simIndex = null;
      const segs = buildSegments(decoded);
      palette = buildPalette(threadColors ?? [], maxBlockOf(decoded) + 1);
      stitchCss = [];
      for (let i = 0; i + 3 < palette.length; i += 4) stitchCss.push(rgbCss(palette[i], palette[i + 1], palette[i + 2]));
      updateJumpCss();
      stitches = segs.stitches;
      jumps = segs.jumps;
      loose = segs.loose;
      commandCount = segs.commandCount;
      stitchCount = countStitches(decoded);
      points = null;
      markers = null;
      ensureFilterLayers();
    },
    setOverlay(buffer: StitchBufferSource | null, color: string): void {
      if (disposed) return;
      const c = parseHexColor(color) ?? parseHexColor(DEFAULT_OVERLAY_COLOR) ?? [47, 128, 255, 255];
      overlayCss = rgbCss(c[0], c[1], c[2]);
      overlayAlpha = c[3] / 255;
      overlay = buffer === null ? EMPTY : buildSegments(decodeStitchBuffer(buffer)).stitches;
    },
    setOutlines(lines: readonly OutlineLine[] | null): void {
      if (disposed) return;
      outlines = lines ?? [];
    },
    setFabrics(pieces: readonly FabricPiece[] | null): void {
      if (disposed) return;
      fabrics = pieces ? [...pieces] : [];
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
        const m = markerColorsFor(options.background);
        markerInk = rgbCss(m.ink[0] * 255, m.ink[1] * 255, m.ink[2] * 255);
        markerHalo = rgbCss(m.halo[0] * 255, m.halo[1] * 255, m.halo[2] * 255);
      }
      if ('simulation' in next) {
        sim = (options.simulation as ResolvedSimulation | undefined) ?? null;
        recentCss = sim?.recentColor ?? DEFAULT_RECENT_COLOR;
      }
      if (next.needlePoints === true || next.functionMarkers === true) ensureFilterLayers();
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
      loose = EMPTY_LOOSE;
      overlay = EMPTY;
      points = null;
      markers = null;
      decoded = null;
      simIndex = null;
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
    setOutlines(): void {},
    setFabrics(): void {},
    setView(): void {},
    setOptions(): void {},
    resize(): void {},
    render(): void {},
    requestRender(): void {},
    dispose(): void {},
  };
}
