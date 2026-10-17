// WebGL2 implementation of the stitch renderer.
//
// Kept deliberately thin: all decisions about *what* to draw live in the pure modules
// (buffer.ts, segments.ts, color.ts, style.ts); this file only uploads and draws.
//
// Per frame: no allocations, no buffer uploads, at most 4 draw calls
// (stitches, jumps, overlay glow, overlay core; realistic shadows share the stitch draw call).

import { decodeStitchBuffer, countStitches } from '../buffer';
import { buildPalette, parseHexColor } from '../color';
import { buildSegments, instanceCountAtProgress, INSTANCE_STRIDE, packInstances } from '../segments';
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
} from '../style';
import type { ExtendedRenderOptions, KasnakStitchRenderer, StitchBufferSource, ViewState } from '../types';
import { isValidView } from '../view';
import { LINE_FS, LINE_VS, THREAD_FS, THREAD_VS } from './shaders';

/** Context attributes: analytic AA in the shaders, no depth/stencil, premultiplied alpha. */
export const CONTEXT_ATTRIBUTES: WebGLContextAttributes = {
  alpha: true,
  premultipliedAlpha: true,
  antialias: false,
  depth: true, // realistic mode: keeps a run's drop shadow off its own stitches
  stencil: false,
  preserveDrawingBuffer: false,
  powerPreference: 'default',
};

interface LineProgram {
  program: WebGLProgram;
  center: WebGLUniformLocation | null;
  clipPerMm: WebGLUniformLocation | null;
  pxPerMm: WebGLUniformLocation | null;
  radiusPx: WebGLUniformLocation | null;
  halfWidthPx: WebGLUniformLocation | null;
  override: WebGLUniformLocation | null;
  alpha: WebGLUniformLocation | null;
  dash: WebGLUniformLocation | null;
  glowPx: WebGLUniformLocation | null;
}

interface ThreadProgram {
  program: WebGLProgram;
  center: WebGLUniformLocation | null;
  clipPerMm: WebGLUniformLocation | null;
  pxPerMm: WebGLUniformLocation | null;
  halfWidthPx: WebGLUniformLocation | null;
  shadowOffsetPx: WebGLUniformLocation | null;
  shadowBlurPx: WebGLUniformLocation | null;
  shadowAlpha: WebGLUniformLocation | null;
  runDepth: WebGLUniformLocation | null;
  override: WebGLUniformLocation | null;
  alpha: WebGLUniformLocation | null;
  detail: WebGLUniformLocation | null;
  texDetail: WebGLUniformLocation | null;
}

/** CPU-side copy of one instanced layer (kept for context restore and progress lookups). */
interface LayerData {
  instances: ArrayBuffer;
  cmd: Uint32Array;
  count: number;
}

/** Distinct depth levels used for runs (safe for 16-bit depth buffers); more runs share levels. */
const MAX_RUN_LEVELS = 16000;

interface GpuLayer {
  vao: WebGLVertexArrayObject;
  vbo: WebGLBuffer;
}

interface GpuState {
  line: LineProgram;
  thread: ThreadProgram | null; // null if the realistic shader failed to build (falls back to flat)
  corners: WebGLBuffer;
  indices: WebGLBuffer;
  stitches: GpuLayer;
  jumps: GpuLayer;
  overlay: GpuLayer;
  maxViewport: number;
}

const EMPTY_LAYER: LayerData = { instances: new ArrayBuffer(0), cmd: new Uint32Array(0), count: 0 };

/** 8 corners: shadow quad (z = 0) then thread quad (z = 1). */
const CORNERS = new Float32Array([
  0, -1, 0, 1, -1, 0, 0, 1, 0, 1, 1, 0,
  0, -1, 1, 1, -1, 1, 0, 1, 1, 1, 1, 1,
]);
/** Shadow quad triangles, then thread quad triangles. */
const INDICES = new Uint16Array([0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7]);
const THREAD_QUAD_OFFSET_BYTES = 6 * 2;

function compile(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error('createShader failed');
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) {
    const log = gl.getShaderInfoLog(shader) ?? '';
    gl.deleteShader(shader);
    throw new Error(`shader compile failed: ${log}`);
  }
  return shader;
}

function link(gl: WebGL2RenderingContext, vs: string, fs: string): WebGLProgram {
  const v = compile(gl, gl.VERTEX_SHADER, vs);
  const f = compile(gl, gl.FRAGMENT_SHADER, fs);
  const program = gl.createProgram();
  if (!program) throw new Error('createProgram failed');
  gl.attachShader(program, v);
  gl.attachShader(program, f);
  gl.linkProgram(program);
  gl.deleteShader(v);
  gl.deleteShader(f);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
    const log = gl.getProgramInfoLog(program) ?? '';
    gl.deleteProgram(program);
    throw new Error(`program link failed: ${log}`);
  }
  return program;
}

function createLineProgram(gl: WebGL2RenderingContext): LineProgram {
  const program = link(gl, LINE_VS, LINE_FS);
  const u = (name: string) => gl.getUniformLocation(program, name);
  return {
    program,
    center: u('u_center'),
    clipPerMm: u('u_clipPerMm'),
    pxPerMm: u('u_pxPerMm'),
    radiusPx: u('u_radiusPx'),
    halfWidthPx: u('u_halfWidthPx'),
    override: u('u_override'),
    alpha: u('u_alpha'),
    dash: u('u_dash'),
    glowPx: u('u_glowPx'),
  };
}

function createThreadProgram(gl: WebGL2RenderingContext): ThreadProgram {
  const program = link(gl, THREAD_VS, THREAD_FS);
  const u = (name: string) => gl.getUniformLocation(program, name);
  return {
    program,
    center: u('u_center'),
    clipPerMm: u('u_clipPerMm'),
    pxPerMm: u('u_pxPerMm'),
    halfWidthPx: u('u_halfWidthPx'),
    shadowOffsetPx: u('u_shadowOffsetPx'),
    shadowBlurPx: u('u_shadowBlurPx'),
    shadowAlpha: u('u_shadowAlpha'),
    runDepth: u('u_runDepth'),
    override: u('u_override'),
    alpha: u('u_alpha'),
    detail: u('u_detail'),
    texDetail: u('u_texDetail'),
  };
}

function createBuffer(gl: WebGL2RenderingContext): WebGLBuffer {
  const b = gl.createBuffer();
  if (!b) throw new Error('createBuffer failed');
  return b;
}

function createLayer(gl: WebGL2RenderingContext, corners: WebGLBuffer, indices: WebGLBuffer): GpuLayer {
  const vao = gl.createVertexArray();
  if (!vao) throw new Error('createVertexArray failed');
  const vbo = createBuffer(gl);
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, corners);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 12, 0);
  gl.vertexAttribDivisor(0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.enableVertexAttribArray(1);
  gl.vertexAttribPointer(1, 4, gl.FLOAT, false, INSTANCE_STRIDE, 0);
  gl.vertexAttribDivisor(1, 1);
  gl.enableVertexAttribArray(2);
  gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, INSTANCE_STRIDE, 16);
  gl.vertexAttribDivisor(2, 1);
  gl.enableVertexAttribArray(3);
  gl.vertexAttribPointer(3, 1, gl.FLOAT, false, INSTANCE_STRIDE, 20);
  gl.vertexAttribDivisor(3, 1);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
  gl.bindVertexArray(null);
  gl.bindBuffer(gl.ARRAY_BUFFER, null);
  return { vao, vbo };
}

function upload(gl: WebGL2RenderingContext, layer: GpuLayer, data: LayerData): void {
  gl.bindBuffer(gl.ARRAY_BUFFER, layer.vbo);
  gl.bufferData(gl.ARRAY_BUFFER, data.instances, gl.STATIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, null);
}

/**
 * Create the WebGL2 renderer on a context the caller already obtained.
 * Throws if the basic (flat) program cannot be built.
 */
export function createWebGL2Renderer(canvas: HTMLCanvasElement, gl: WebGL2RenderingContext): KasnakStitchRenderer {
  let gpu: GpuState | null = null;
  let lost = gl.isContextLost();
  let disposed = false;

  let view: ViewState = { ...DEFAULT_VIEW };
  const options: ExtendedRenderOptions = { ...DEFAULT_OPTIONS };
  let cssWidth = 0;
  let cssHeight = 0;
  let requestedDpr = 1;

  let stitches: LayerData = EMPTY_LAYER;
  let jumps: LayerData = EMPTY_LAYER;
  let overlay: LayerData = EMPTY_LAYER;
  let commandCount = 0;
  let stitchCount = 0;
  let runScale = 1;
  let runStep = 0.5;
  // Overlay colour, 0..1 (the shader premultiplies).
  let overlayR = 0;
  let overlayG = 0;
  let overlayB = 0;
  let overlayA = 1;
  let background: [number, number, number, number] | null = null;
  let jumpGrey = jumpTintFor(undefined);

  const frame = createFrameStyle();
  let rafHandle = 0;
  let rafIsTimeout = false;
  let rafPending = false;
  const rafCallback = (): void => {
    rafPending = false;
    rafHandle = 0;
    render();
  };

  function cancelScheduled(): void {
    if (rafPending) {
      if (rafIsTimeout) clearTimeout(rafHandle);
      else if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(rafHandle);
    }
    rafHandle = 0;
    rafPending = false;
  }

  function initGpu(): void {
    const line = createLineProgram(gl);
    let thread: ThreadProgram | null = null;
    try {
      thread = createThreadProgram(gl);
    } catch (err) {
      console.error('[kasnak/renderer] realistic shader unavailable, using flat mode:', err);
    }
    const corners = createBuffer(gl);
    gl.bindBuffer(gl.ARRAY_BUFFER, corners);
    gl.bufferData(gl.ARRAY_BUFFER, CORNERS, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    const indices = createBuffer(gl);
    // ELEMENT_ARRAY_BUFFER binding is VAO state: upload with no VAO bound.
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, INDICES, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
    const dims = gl.getParameter(gl.MAX_VIEWPORT_DIMS) as Int32Array | null;
    const maxViewport = dims ? Math.min(dims[0], dims[1]) : 4096;
    gpu = {
      line,
      thread,
      corners,
      indices,
      stitches: createLayer(gl, corners, indices),
      jumps: createLayer(gl, corners, indices),
      overlay: createLayer(gl, corners, indices),
      maxViewport: maxViewport > 0 ? maxViewport : 4096,
    };
    upload(gl, gpu.stitches, stitches);
    upload(gl, gpu.jumps, jumps);
    upload(gl, gpu.overlay, overlay);
    applyCanvasSize();
  }

  function freeGpu(): void {
    if (!gpu || lost) {
      gpu = null;
      return;
    }
    const g = gpu;
    for (const layer of [g.stitches, g.jumps, g.overlay]) {
      gl.deleteVertexArray(layer.vao);
      gl.deleteBuffer(layer.vbo);
    }
    gl.deleteBuffer(g.corners);
    gl.deleteBuffer(g.indices);
    gl.deleteProgram(g.line.program);
    if (g.thread) gl.deleteProgram(g.thread.program);
    gpu = null;
  }

  function applyCanvasSize(): void {
    const max = gpu?.maxViewport ?? 4096;
    const w = Math.max(1, Math.min(max, Math.round(cssWidth * requestedDpr)));
    const h = Math.max(1, Math.min(max, Math.round(cssHeight * requestedDpr)));
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
  }

  const onLost = (e: Event): void => {
    e.preventDefault(); // allow restoration
    lost = true;
    gpu = null; // handles are dead; nothing to delete
    cancelScheduled();
  };
  const onRestored = (): void => {
    if (disposed) return;
    lost = false;
    try {
      initGpu();
      render();
    } catch (err) {
      console.error('[kasnak/renderer] could not restore WebGL resources:', err);
    }
  };
  canvas.addEventListener('webglcontextlost', onLost, false);
  canvas.addEventListener('webglcontextrestored', onRestored, false);

  if (!lost) {
    try {
      initGpu();
    } catch (err) {
      canvas.removeEventListener('webglcontextlost', onLost, false);
      canvas.removeEventListener('webglcontextrestored', onRestored, false);
      freeGpu();
      throw err;
    }
  }

  function render(): void {
    if (disposed || lost || !gpu) return;
    if (cssWidth <= 0 || cssHeight <= 0) return;
    const g = gpu;
    const W = canvas.width;
    const H = canvas.height;
    gl.viewport(0, 0, W, H);
    if (background) gl.clearColor(background[0], background[1], background[2], background[3]);
    else gl.clearColor(0, 0, 0, 0);
    gl.clearDepth(1);
    gl.depthMask(true);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const s = computeFrameStyle(frame, view.zoom, W / cssWidth, options);
    const clipX = (2 * view.zoom) / cssWidth;
    const clipY = (-2 * view.zoom) / cssHeight;

    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

    const nStitches = instanceCountAtProgress(stitches.cmd, stitches.count, options.progress);
    const nJumps = options.showJumps ? instanceCountAtProgress(jumps.cmd, jumps.count, options.progress) : 0;

    const realistic = options.mode === 'realistic' ? g.thread : null;

    // 1. Stitches. Realistic: shadow + thread quads per instance; the depth test keeps a run's
    //    shadow off its own stitches (see segments.ts "runs").
    if (nStitches > 0) {
      if (realistic) {
        useThread(realistic, clipX, clipY, s.threadHalfWidthPx, s.shadowAlpha, s.patternAlpha, 0, 0, 0, 0);
        gl.enable(gl.DEPTH_TEST);
        gl.depthFunc(gl.LEQUAL);
        gl.bindVertexArray(g.stitches.vao);
        gl.drawElementsInstanced(gl.TRIANGLES, 12, gl.UNSIGNED_SHORT, 0, nStitches);
        gl.disable(gl.DEPTH_TEST);
      } else {
        useLine(g.line, clipX, clipY, s.pxPerMm);
        drawLine(g.line, g.stitches, nStitches, s.threadHalfWidthPx, s.threadHalfWidthPx + 1, s.patternAlpha, 0, 0, 0, 0, 0, 0, 0);
      }
    }

    // 2. Jumps: thin dashed lines, thread colour tinted towards a grey that contrasts with the
    //    background.
    if (nJumps > 0) {
      useLine(g.line, clipX, clipY, s.pxPerMm);
      drawLine(g.line, g.jumps, nJumps, s.jumpHalfWidthPx, s.jumpHalfWidthPx + 1, s.jumpAlpha, jumpGrey, jumpGrey, jumpGrey, JUMP_TINT_WEIGHT, s.dashOnPx, s.dashPeriodPx, 0);
    }

    // 3. Overlay: soft glow, then the stitches in the highlight colour (shaded in realistic mode).
    if (overlay.count > 0) {
      useLine(g.line, clipX, clipY, s.pxPerMm);
      drawLine(g.line, g.overlay, overlay.count, s.overlayHalfWidthPx, s.overlayHalfWidthPx + s.glowPx + 1, 0.35 * overlayA, overlayR, overlayG, overlayB, 1, 0, 0, s.glowPx);
      if (realistic) {
        useThread(realistic, clipX, clipY, s.overlayHalfWidthPx, 0, overlayA, overlayR, overlayG, overlayB, 1);
        gl.bindVertexArray(g.overlay.vao);
        gl.drawElementsInstanced(gl.TRIANGLES, 6, gl.UNSIGNED_SHORT, THREAD_QUAD_OFFSET_BYTES, overlay.count);
      } else {
        drawLine(g.line, g.overlay, overlay.count, s.overlayHalfWidthPx, s.overlayHalfWidthPx + 1, overlayA, overlayR, overlayG, overlayB, 1, 0, 0, 0);
      }
    }
    gl.bindVertexArray(null);
  }

  function useThread(
    th: ThreadProgram,
    clipX: number,
    clipY: number,
    halfWidthPx: number,
    shadowAlpha: number,
    alpha: number,
    r: number,
    gr: number,
    b: number,
    overrideWeight: number,
  ): void {
    const s = frame;
    gl.useProgram(th.program);
    gl.uniform2f(th.center, view.centerX, view.centerY);
    gl.uniform2f(th.clipPerMm, clipX, clipY);
    gl.uniform1f(th.pxPerMm, s.pxPerMm);
    gl.uniform1f(th.halfWidthPx, halfWidthPx);
    gl.uniform2f(th.shadowOffsetPx, s.shadowOffsetXPx, s.shadowOffsetYPx);
    gl.uniform1f(th.shadowBlurPx, s.shadowBlurPx);
    gl.uniform1f(th.shadowAlpha, shadowAlpha);
    gl.uniform1f(th.alpha, alpha);
    gl.uniform1f(th.detail, s.detail);
    gl.uniform1f(th.texDetail, s.textureDetail);
    gl.uniform2f(th.runDepth, runScale, runStep);
    gl.uniform4f(th.override, r, gr, b, overrideWeight);
  }

  function useLine(p: LineProgram, clipX: number, clipY: number, pxPerMm: number): void {
    gl.useProgram(p.program);
    gl.uniform2f(p.center, view.centerX, view.centerY);
    gl.uniform2f(p.clipPerMm, clipX, clipY);
    gl.uniform1f(p.pxPerMm, pxPerMm);
  }

  function drawLine(
    p: LineProgram,
    layer: GpuLayer,
    count: number,
    halfWidthPx: number,
    radiusPx: number,
    alpha: number,
    r: number,
    gr: number,
    b: number,
    overrideWeight: number,
    dashOn: number,
    dashPeriod: number,
    glowPx: number,
  ): void {
    gl.uniform1f(p.halfWidthPx, halfWidthPx);
    gl.uniform1f(p.radiusPx, radiusPx);
    gl.uniform1f(p.alpha, alpha);
    gl.uniform4f(p.override, r, gr, b, overrideWeight);
    gl.uniform2f(p.dash, dashOn, dashPeriod);
    gl.uniform1f(p.glowPx, glowPx);
    gl.bindVertexArray(layer.vao);
    gl.drawElementsInstanced(gl.TRIANGLES, 6, gl.UNSIGNED_SHORT, THREAD_QUAD_OFFSET_BYTES, count);
  }

  const renderer: KasnakStitchRenderer = {
    get commandCount() {
      return commandCount;
    },
    get stitchCount() {
      return stitchCount;
    },
    get backend() {
      return 'webgl2' as const;
    },
    get contextLost() {
      return lost;
    },

    setPattern(buffer: StitchBufferSource, threadColors: string[]): void {
      if (disposed) return;
      const decoded = decodeStitchBuffer(buffer);
      const segs = buildSegments(decoded);
      const palette = buildPalette(threadColors ?? [], maxBlockOf(decoded) + 1);
      stitches = { instances: packInstances(segs.stitches, palette), cmd: segs.stitches.cmd, count: segs.stitches.count };
      jumps = { instances: packInstances(segs.jumps, palette), cmd: segs.jumps.cmd, count: segs.jumps.count };
      commandCount = segs.commandCount;
      stitchCount = countStitches(decoded);
      const levels = Math.min(segs.runCount, MAX_RUN_LEVELS);
      runScale = segs.runCount > MAX_RUN_LEVELS ? MAX_RUN_LEVELS / segs.runCount : 1;
      runStep = 1 / (levels + 2);
      if (gpu && !lost) {
        upload(gl, gpu.stitches, stitches);
        upload(gl, gpu.jumps, jumps);
      }
    },

    setOverlay(buffer: StitchBufferSource | null, color: string): void {
      if (disposed) return;
      const c = parseHexColor(color) ?? parseHexColor(DEFAULT_OVERLAY_COLOR) ?? [47, 128, 255, 255];
      overlayR = c[0] / 255;
      overlayG = c[1] / 255;
      overlayB = c[2] / 255;
      overlayA = c[3] / 255;
      if (buffer === null) {
        overlay = EMPTY_LAYER;
      } else {
        const segs = buildSegments(decodeStitchBuffer(buffer));
        overlay = {
          instances: packInstances(segs.stitches, new Uint8Array([255, 255, 255, 255])),
          cmd: segs.stitches.cmd,
          count: segs.stitches.count,
        };
      }
      if (gpu && !lost) upload(gl, gpu.overlay, overlay);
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
        background = c ? [(c[0] / 255) * (c[3] / 255), (c[1] / 255) * (c[3] / 255), (c[2] / 255) * (c[3] / 255), c[3] / 255] : null;
        jumpGrey = jumpTintFor(options.background);
      }
    },

    resize(width: number, height: number, devicePixelRatio: number): void {
      if (disposed) return;
      cssWidth = Number.isFinite(width) && width > 0 ? width : 0;
      cssHeight = Number.isFinite(height) && height > 0 ? height : 0;
      requestedDpr = Number.isFinite(devicePixelRatio) && devicePixelRatio > 0 ? Math.min(devicePixelRatio, 8) : 1;
      applyCanvasSize();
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
      canvas.removeEventListener('webglcontextlost', onLost, false);
      canvas.removeEventListener('webglcontextrestored', onRestored, false);
      freeGpu();
      stitches = EMPTY_LAYER;
      jumps = EMPTY_LAYER;
      overlay = EMPTY_LAYER;
    },
  };
  return renderer;
}
