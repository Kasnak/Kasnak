// WebGL2 implementation of the stitch renderer.
//
// Kept deliberately thin: all decisions about *what* to draw live in the pure modules
// (buffer.ts, segments.ts, simulation.ts, color.ts, style.ts); this file only uploads and draws.
//
// Per frame: no allocations and no buffer uploads. Draw calls: stitches (realistic shadows share
// the stitch call), jumps, and with the simulation on: loose threads (2), recent-stitch glow +
// core (2), needle (1); overlay glow + core (2). Fractional progress draws the last segment
// partially through a uniform (`u_partialIndex` / `u_partialEnd`); sub-ranges (loose threads,
// recent stitches) re-point the instance attributes of a VAO, which is state, not an upload.

import { decodeStitchBuffer, countStitches } from '../buffer';
import { buildPalette, parseHexColor } from '../color';
import {
  buildSegments,
  createLayerProgress,
  INSTANCE_STRIDE,
  layerProgress,
  looseProgress,
  packInstances,
  type LooseThreadList,
  type SegmentList,
} from '../segments';
import { spreadOf, writeSpread } from '../spread';
import {
  buildSimulationIndex,
  createNeedleState,
  writeNeedleState,
  type SimulationIndex,
} from '../simulation';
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
} from '../style';
import type { DecodedStitches, ExtendedRenderOptions, KasnakStitchRenderer, OutlineLine, StitchBufferSource, ViewState } from '../types';
import { isValidView } from '../view';
import {
  buildFunctionMarkers,
  buildNeedlePoints,
  MARKER_STRIDE,
  markerCountAtProgress,
  packMarkers,
  packOutlines,
  packPointsAsSegments,
  type PointList,
} from '../markers';
import { FABRIC_FS, FABRIC_VS, LINE_FS, LINE_VS, MARKER_FS, MARKER_VS, NEEDLE_FS, NEEDLE_VS, THREAD_FS, THREAD_VS } from './shaders';
import { createFabricCanvas, drawFabricPiecesWith, planFabricRaster, visibleFabrics, type FabricPiece } from '../fabric';

/** Context attributes: analytic AA in the shaders, no stencil, premultiplied alpha. */
export const CONTEXT_ATTRIBUTES: WebGLContextAttributes = {
  alpha: true,
  premultipliedAlpha: true,
  antialias: false,
  depth: true, // realistic mode: keeps a run's drop shadow off its own stitches
  stencil: false,
  preserveDrawingBuffer: false,
  powerPreference: 'default',
};

type Loc = WebGLUniformLocation | null;

interface LineProgram {
  program: WebGLProgram;
  center: Loc;
  clipPerMm: Loc;
  pxPerMm: Loc;
  radiusPx: Loc;
  offsetPx: Loc;
  sagPx: Loc;
  partialIndex: Loc;
  partialEnd: Loc;
  fadeCount: Loc;
  halfWidthPx: Loc;
  override: Loc;
  alpha: Loc;
  dash: Loc;
  glowPx: Loc;
  shade: Loc;
  base: Loc;
  spread: Loc;
  runDepth: Loc;
}

interface ThreadProgram {
  program: WebGLProgram;
  center: Loc;
  clipPerMm: Loc;
  pxPerMm: Loc;
  halfWidthPx: Loc;
  shadowOffsetPx: Loc;
  shadowBlurPx: Loc;
  shadowAlpha: Loc;
  runDepth: Loc;
  override: Loc;
  alpha: Loc;
  detail: Loc;
  texDetail: Loc;
  partialIndex: Loc;
  partialEnd: Loc;
  instanceBase: Loc;
  spread: Loc;
}

interface MarkerProgram {
  program: WebGLProgram;
  center: Loc;
  clipPerMm: Loc;
  pxPerMm: Loc;
  radiusPx: Loc;
  scale: Loc;
  alpha: Loc;
}

interface NeedleProgram {
  program: WebGLProgram;
  center: Loc;
  clipPerMm: Loc;
  pxPerMm: Loc;
  needle: Loc;
  extentPx: Loc;
  ringPx: Loc;
  strokePx: Loc;
  dotPx: Loc;
  scale: Loc;
  ink: Loc;
  halo: Loc;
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

interface FabricProgram {
  program: WebGLProgram;
  center: WebGLUniformLocation | null;
  clipPerMm: WebGLUniformLocation | null;
  rect: WebGLUniformLocation | null;
  tex: WebGLUniformLocation | null;
}

function createFabricProgram(gl: WebGL2RenderingContext): FabricProgram {
  const program = link(gl, FABRIC_VS, FABRIC_FS);
  const u = (name: string) => gl.getUniformLocation(program, name);
  return { program, center: u('u_center'), clipPerMm: u('u_clipPerMm'), rect: u('u_rect'), tex: u('u_tex') };
}

interface GpuState {
  /** Appliqué fabric layer (AP-07); null if its shader failed to build. */
  fabric: FabricProgram | null;
  line: LineProgram;
  thread: ThreadProgram | null; // null if the realistic shader failed to build (falls back to flat)
  needle: NeedleProgram | null; // null if the needle shader failed to build (no marker)
  marker: MarkerProgram | null; // null if the marker shader failed to build (no function markers)
  corners: WebGLBuffer;
  indices: WebGLBuffer;
  quad: WebGLBuffer;
  needleVao: WebGLVertexArrayObject;
  stitches: GpuLayer;
  jumps: GpuLayer;
  loose: GpuLayer;
  overlay: GpuLayer;
  /** Needle points (display filter): zero-length segments drawn as discs by the line program. */
  points: GpuLayer;
  /** Function markers (display filter): marker instances + quad. */
  markers: GpuLayer;
  /** Vector outlines (display filter): line colours and their halos. */
  outlines: GpuLayer;
  outlineHalos: GpuLayer;
  /** Window into the stitch buffer (recent stitches); re-pointed per frame. */
  recentVao: WebGLVertexArrayObject;
  maxViewport: number;
}

const EMPTY_LAYER: LayerData = { instances: new ArrayBuffer(0), cmd: new Uint32Array(0), count: 0 };
const EMPTY_POINTS: PointList = {
  count: 0,
  coords: new Float32Array(0),
  kind: new Uint8Array(0),
  block: new Uint32Array(0),
  cmd: new Uint32Array(0),
  slot: new Uint8Array(0),
};
const EMPTY_LOOSE: LooseThreadList = {
  count: 0,
  coords: new Float32Array(0),
  block: new Uint32Array(0),
  cmd: new Uint32Array(0),
  run: new Uint32Array(0),
  start: new Uint32Array(0),
  cut: new Uint32Array(0),
};

/** 8 corners: shadow quad (z = 0) then thread quad (z = 1). */
const CORNERS = new Float32Array([
  0, -1, 0, 1, -1, 0, 0, 1, 0, 1, 1, 0,
  0, -1, 1, 1, -1, 1, 0, 1, 1, 1, 1, 1,
]);
/** Shadow quad triangles, then thread quad triangles. */
const INDICES = new Uint16Array([0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7]);
const THREAD_QUAD_OFFSET_BYTES = 6 * 2;
/** Needle marker quad (triangle strip). */
const QUAD = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);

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
    offsetPx: u('u_offsetPx'),
    sagPx: u('u_sagPx'),
    partialIndex: u('u_partialIndex'),
    partialEnd: u('u_partialEnd'),
    fadeCount: u('u_fadeCount'),
    halfWidthPx: u('u_halfWidthPx'),
    override: u('u_override'),
    alpha: u('u_alpha'),
    dash: u('u_dash'),
    glowPx: u('u_glowPx'),
    shade: u('u_shade'),
    base: u('u_base'),
    spread: u('u_spread'),
    runDepth: u('u_runDepth'),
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
    partialIndex: u('u_partialIndex'),
    partialEnd: u('u_partialEnd'),
    instanceBase: u('u_instanceBase'),
    spread: u('u_spread'),
  };
}

function createMarkerProgram(gl: WebGL2RenderingContext): MarkerProgram {
  const program = link(gl, MARKER_VS, MARKER_FS);
  const u = (name: string) => gl.getUniformLocation(program, name);
  return {
    program,
    center: u('u_center'),
    clipPerMm: u('u_clipPerMm'),
    pxPerMm: u('u_pxPerMm'),
    radiusPx: u('u_radiusPx'),
    scale: u('u_scale'),
    alpha: u('u_alpha'),
  };
}

/** VAO for marker instances: quad corners (attribute 0) + per-instance marker and colour. */
function createMarkerLayer(gl: WebGL2RenderingContext, quad: WebGLBuffer): GpuLayer {
  const vbo = createBuffer(gl);
  const vao = createVao(gl);
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, quad);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
  gl.vertexAttribDivisor(0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.enableVertexAttribArray(1);
  gl.vertexAttribPointer(1, 4, gl.FLOAT, false, MARKER_STRIDE, 0);
  gl.vertexAttribDivisor(1, 1);
  gl.enableVertexAttribArray(2);
  gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, MARKER_STRIDE, 16);
  gl.vertexAttribDivisor(2, 1);
  gl.bindVertexArray(null);
  gl.bindBuffer(gl.ARRAY_BUFFER, null);
  return { vao, vbo };
}

function createNeedleProgram(gl: WebGL2RenderingContext): NeedleProgram {
  const program = link(gl, NEEDLE_VS, NEEDLE_FS);
  const u = (name: string) => gl.getUniformLocation(program, name);
  return {
    program,
    center: u('u_center'),
    clipPerMm: u('u_clipPerMm'),
    pxPerMm: u('u_pxPerMm'),
    needle: u('u_needle'),
    extentPx: u('u_extentPx'),
    ringPx: u('u_ringPx'),
    strokePx: u('u_strokePx'),
    dotPx: u('u_dotPx'),
    scale: u('u_scale'),
    ink: u('u_ink'),
    halo: u('u_halo'),
  };
}

function createBuffer(gl: WebGL2RenderingContext): WebGLBuffer {
  const b = gl.createBuffer();
  if (!b) throw new Error('createBuffer failed');
  return b;
}

function createVao(gl: WebGL2RenderingContext): WebGLVertexArrayObject {
  const vao = gl.createVertexArray();
  if (!vao) throw new Error('createVertexArray failed');
  return vao;
}

/** Point the per-instance attributes of the bound VAO at `vbo`, starting at instance `first`. */
function pointInstances(gl: WebGL2RenderingContext, vbo: WebGLBuffer, first: number): void {
  const base = first * INSTANCE_STRIDE;
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.vertexAttribPointer(1, 4, gl.FLOAT, false, INSTANCE_STRIDE, base);
  gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, INSTANCE_STRIDE, base + 16);
  gl.vertexAttribPointer(3, 1, gl.FLOAT, false, INSTANCE_STRIDE, base + 20);
  gl.bindBuffer(gl.ARRAY_BUFFER, null);
}

/** VAO for an instanced segment layer reading `vbo`. */
function createSegmentVao(gl: WebGL2RenderingContext, corners: WebGLBuffer, indices: WebGLBuffer, vbo: WebGLBuffer): WebGLVertexArrayObject {
  const vao = createVao(gl);
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, corners);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 12, 0);
  gl.vertexAttribDivisor(0, 0);
  for (const loc of [1, 2, 3]) {
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribDivisor(loc, 1);
  }
  pointInstances(gl, vbo, 0);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
  gl.bindVertexArray(null);
  return vao;
}

function createLayer(gl: WebGL2RenderingContext, corners: WebGLBuffer, indices: WebGLBuffer): GpuLayer {
  const vbo = createBuffer(gl);
  return { vao: createSegmentVao(gl, corners, indices, vbo), vbo };
}

function upload(gl: WebGL2RenderingContext, layer: GpuLayer, data: ArrayBuffer): void {
  gl.bindBuffer(gl.ARRAY_BUFFER, layer.vbo);
  gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, null);
}

/** Mutable per-draw settings of the line program (one reused object; no per-frame garbage). */
interface LineDraw {
  halfWidthPx: number;
  radiusPx: number;
  alpha: number;
  r: number;
  g: number;
  b: number;
  overrideWeight: number;
  dashOn: number;
  dashPeriod: number;
  glowPx: number;
  offsetX: number;
  offsetY: number;
  sagPx: number;
  shade: number;
  fadeCount: number;
  partialIndex: number;
  /** Spread (D-96): `base` 1 = draw the bands instead of the lines; `spread` 1 = thread widths per instance. */
  base: number;
  spread: number;
  /** Lines at their run's depth (spread drawing). */
  depth: boolean;
}

function resetLineDraw(d: LineDraw, halfWidthPx: number, alpha: number): LineDraw {
  d.halfWidthPx = halfWidthPx;
  d.radiusPx = halfWidthPx + 1;
  d.alpha = alpha;
  d.r = 0;
  d.g = 0;
  d.b = 0;
  d.overrideWeight = 0;
  d.dashOn = 0;
  d.dashPeriod = 0;
  d.glowPx = 0;
  d.offsetX = 0;
  d.offsetY = 0;
  d.sagPx = 0;
  d.shade = 0;
  d.fadeCount = 0;
  d.partialIndex = -1;
  d.base = 0;
  d.spread = 0;
  d.depth = false;
  return d;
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
  let sim: ResolvedSimulation | null = null;
  let cssWidth = 0;
  let cssHeight = 0;
  let requestedDpr = 1;

  let stitches: LayerData = EMPTY_LAYER;
  // Spread bands (D-96): worked out from the stitch segments once, when first asked for.
  let stitchList: SegmentList | null = null;
  let spreadDone = false;
  let jumps: LayerData = EMPTY_LAYER;
  let loose: LooseThreadList = EMPTY_LOOSE;
  let looseInstances = new ArrayBuffer(0);
  let overlay: LayerData = EMPTY_LAYER;
  // Display-filter layers, built on demand (only while their option is on) from `decoded`.
  let points: PointList | null = null;
  let pointData = new ArrayBuffer(0);
  let markers: PointList | null = null;
  let markerData = new ArrayBuffer(0);
  let palette: Uint8Array = new Uint8Array([128, 128, 128, 255]);
  let outlineData = { lines: new ArrayBuffer(0), halos: new ArrayBuffer(0), count: 0 };
  let decoded: DecodedStitches | null = null;
  let simIndex: SimulationIndex | null = null; // built lazily (fractional progress / simulation)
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
  let marker = markerColorsFor(undefined);
  let recentRgb: [number, number, number] = [1, 0.69, 0];
  // Appliqué fabric layer (AP-07): pieces, their world-space raster and its texture.
  let fabrics: FabricPiece[] = [];
  let fabricVersion = 0;
  let fabricTex: WebGLTexture | null = null;
  let fabricKey = '';
  let fabricRect: [number, number, number, number] = [0, 0, 0, 0];

  // Per-frame scratch (reused, never reallocated while rendering).
  const frame = createFrameStyle();
  const needle = createNeedleState();
  const stitchProg = createLayerProgress();
  const jumpProg = createLayerProgress();
  const looseProg = createLayerProgress();
  const ld: LineDraw = resetLineDraw({} as LineDraw, 0.5, 1);
  let clipX = 0;
  let clipY = 0;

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
    let needleProgram: NeedleProgram | null = null;
    try {
      needleProgram = createNeedleProgram(gl);
    } catch (err) {
      console.error('[kasnak/renderer] needle shader unavailable:', err);
    }
    let markerProgram: MarkerProgram | null = null;
    try {
      markerProgram = createMarkerProgram(gl);
    } catch (err) {
      console.error('[kasnak/renderer] marker shader unavailable:', err);
    }
    const corners = createBuffer(gl);
    gl.bindBuffer(gl.ARRAY_BUFFER, corners);
    gl.bufferData(gl.ARRAY_BUFFER, CORNERS, gl.STATIC_DRAW);
    const quad = createBuffer(gl);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, QUAD, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    const indices = createBuffer(gl);
    // ELEMENT_ARRAY_BUFFER binding is VAO state: upload with no VAO bound.
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, INDICES, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
    let fabricProgram: FabricProgram | null = null;
    try {
      fabricProgram = createFabricProgram(gl);
    } catch (err) {
      console.error('[kasnak/renderer] fabric shader unavailable:', err);
    }
    const needleVao = createVao(gl);
    gl.bindVertexArray(needleVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    const dims = gl.getParameter(gl.MAX_VIEWPORT_DIMS) as Int32Array | null;
    const maxViewport = dims ? Math.min(dims[0], dims[1]) : 4096;
    const stitchLayer = createLayer(gl, corners, indices);
    gpu = {
      fabric: fabricProgram,
      line,
      thread,
      needle: needleProgram,
      marker: markerProgram,
      corners,
      indices,
      quad,
      needleVao,
      stitches: stitchLayer,
      jumps: createLayer(gl, corners, indices),
      loose: createLayer(gl, corners, indices),
      overlay: createLayer(gl, corners, indices),
      points: createLayer(gl, corners, indices),
      markers: createMarkerLayer(gl, quad),
      outlines: createLayer(gl, corners, indices),
      outlineHalos: createLayer(gl, corners, indices),
      recentVao: createSegmentVao(gl, corners, indices, stitchLayer.vbo),
      maxViewport: maxViewport > 0 ? maxViewport : 4096,
    };
    upload(gl, gpu.stitches, stitches.instances);
    upload(gl, gpu.jumps, jumps.instances);
    upload(gl, gpu.loose, looseInstances);
    upload(gl, gpu.overlay, overlay.instances);
    upload(gl, gpu.points, pointData);
    upload(gl, gpu.markers, markerData);
    upload(gl, gpu.outlines, outlineData.lines);
    upload(gl, gpu.outlineHalos, outlineData.halos);
    applyCanvasSize();
  }

  /** Spread bands into the stitch instances (and the GPU) when `spread` is on and they are missing. */
  function ensureSpread(): void {
    if (options.spread !== true || spreadDone || !stitchList) return;
    writeSpread(stitches.instances, spreadOf(stitchList));
    spreadDone = true;
    if (gpu && !lost) upload(gl, gpu.stitches, stitches.instances);
  }

  /** Build (and upload) the display-filter layers that are switched on and not built yet. */
  function ensureFilterLayers(): void {
    if (options.needlePoints === true && points === null) {
      points = decoded ? buildNeedlePoints(decoded) : EMPTY_POINTS;
      pointData = packPointsAsSegments(points);
      if (gpu && !lost) upload(gl, gpu.points, pointData);
    }
    if (options.functionMarkers === true && markers === null) {
      markers = decoded ? buildFunctionMarkers(decoded) : EMPTY_POINTS;
      markerData = packMarkers(markers, palette);
      if (gpu && !lost) upload(gl, gpu.markers, markerData);
    }
  }

  function freeGpu(): void {
    if (!gpu || lost) {
      gpu = null;
      return;
    }
    const g = gpu;
    for (const layer of [g.stitches, g.jumps, g.loose, g.overlay, g.points, g.markers, g.outlines, g.outlineHalos]) {
      gl.deleteVertexArray(layer.vao);
      gl.deleteBuffer(layer.vbo);
    }
    gl.deleteVertexArray(g.recentVao);
    gl.deleteVertexArray(g.needleVao);
    gl.deleteBuffer(g.corners);
    gl.deleteBuffer(g.indices);
    gl.deleteBuffer(g.quad);
    gl.deleteProgram(g.line.program);
    if (g.thread) gl.deleteProgram(g.thread.program);
    if (g.needle) gl.deleteProgram(g.needle.program);
    if (g.marker) gl.deleteProgram(g.marker.program);
    if (g.fabric) gl.deleteProgram(g.fabric.program);
    if (fabricTex) gl.deleteTexture(fabricTex);
    fabricTex = null;
    fabricKey = '';
    gpu = null;
  }

  /**
   * Appliqué fabric pieces (AP-07) under the stitches: rasterised in world mm (re-done only when
   * the pieces, their visibility or the zoom level change) and drawn as one textured quad.
   */
  function drawFabrics(g: GpuState, W: number): void {
    if (!g.fabric) return;
    const vis = visibleFabrics(fabrics, options.progress);
    if (!vis.length) return;
    const plan = planFabricRaster(fabricVersion, vis, fabrics, view.zoom * (W / cssWidth), 4096);
    if (!plan) return;
    if (plan.key !== fabricKey || !fabricTex) {
      const raster = createFabricCanvas(plan.pxWidth, plan.pxHeight);
      if (!raster) return;
      drawFabricPiecesWith(raster.ctx, vis, plan.pxPerMm, -plan.minX * plan.pxPerMm, -plan.minY * plan.pxPerMm);
      if (!fabricTex) fabricTex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, fabricTex);
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, raster.canvas as TexImageSource);
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      fabricKey = plan.key;
      fabricRect = [plan.minX, plan.minY, plan.pxWidth / plan.pxPerMm, plan.pxHeight / plan.pxPerMm];
    } else {
      gl.bindTexture(gl.TEXTURE_2D, fabricTex);
    }
    const p = g.fabric;
    gl.useProgram(p.program);
    gl.uniform2f(p.center, view.centerX, view.centerY);
    gl.uniform2f(p.clipPerMm, clipX, clipY);
    gl.uniform4f(p.rect, fabricRect[0], fabricRect[1], fabricRect[2], fabricRect[3]);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(p.tex, 0);
    gl.bindVertexArray(g.needleVao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
    gl.bindTexture(gl.TEXTURE_2D, null);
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
    fabricTex = null;
    fabricKey = '';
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
    clipX = (2 * view.zoom) / cssWidth;
    clipY = (-2 * view.zoom) / cssHeight;

    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

    // 0. Appliqué fabric under everything (AP-07); nothing at all without pieces.
    if (fabrics.length) drawFabrics(g, W);

    const progress = options.progress;
    const total = commandCount;
    // Needle: needed for a partial segment (fractional progress) and for the marker.
    const fractional = progress !== undefined && progress > 0 && progress < total && progress % 1 !== 0;
    let haveNeedle = false;
    if (fractional || (sim !== null && sim.needle && total > 0)) {
      if (!simIndex && decoded) simIndex = buildSimulationIndex(decoded);
      haveNeedle = simIndex !== null && writeNeedleState(simIndex, progress, needle);
    }

    layerProgress(stitches.cmd, stitches.count, progress, total, stitchProg);
    if (!haveNeedle) stitchProg.partial = false;
    const nStitches = stitchProg.full + (stitchProg.partial ? 1 : 0);
    const realistic = options.mode === 'realistic' ? g.thread : null;

    // 1. Stitches. Realistic: shadow + thread quads per instance; the depth test keeps a run's
    //    shadow off its own stitches (see segments.ts "runs"). Hidden by the "stitches" filter.
    //    Spread (D-96): every band first, then the threads, both at their run's depth, so a run's
    //    band lies under its own threads and hides the threads of earlier runs.
    if (nStitches > 0 && options.showStitches !== false) {
      const partial = stitchProg.partial ? stitchProg.full : -1;
      const spread = options.spread === true && spreadDone;
      if (spread) {
        gl.enable(gl.DEPTH_TEST);
        gl.depthFunc(gl.LEQUAL);
        useLine(g.line);
        resetLineDraw(ld, s.threadHalfWidthPx, s.patternAlpha);
        ld.base = 1;
        ld.spread = 1;
        ld.depth = true;
        drawLine(g.line, g.stitches.vao, nStitches);
      }
      if (realistic) {
        useThread(realistic, s.threadHalfWidthPx, s.shadowAlpha, s.patternAlpha, 0, 0, 0, 0, partial, 0, spread ? 1 : 0);
        gl.enable(gl.DEPTH_TEST);
        gl.depthFunc(gl.LEQUAL);
        gl.bindVertexArray(g.stitches.vao);
        gl.drawElementsInstanced(gl.TRIANGLES, 12, gl.UNSIGNED_SHORT, 0, nStitches);
        gl.disable(gl.DEPTH_TEST);
      } else {
        useLine(g.line);
        resetLineDraw(ld, s.threadHalfWidthPx, s.patternAlpha).partialIndex = partial;
        ld.shade = s.flatShade; // flat thread look (CV-09)
        ld.depth = spread;
        ld.spread = spread ? 1 : 0;
        drawLine(g.line, g.stitches.vao, nStitches);
        gl.disable(gl.DEPTH_TEST);
      }
    }

    // 2. Jumps: thin dashed lines, thread colour tinted towards a grey that contrasts with the
    //    background.
    if (options.showJumps) {
      layerProgress(jumps.cmd, jumps.count, progress, total, jumpProg);
      if (!haveNeedle) jumpProg.partial = false;
      const n = jumpProg.full + (jumpProg.partial ? 1 : 0);
      if (n > 0) {
        useLine(g.line);
        resetLineDraw(ld, s.jumpHalfWidthPx, s.jumpAlpha);
        ld.r = ld.g = ld.b = jumpGrey;
        ld.overrideWeight = JUMP_TINT_WEIGHT;
        ld.dashOn = s.dashOnPx;
        ld.dashPeriod = s.dashPeriodPx;
        ld.partialIndex = jumpProg.partial ? jumpProg.full : -1;
        drawLine(g.line, g.jumps.vao, n);
      }
    }

    // 3. Simulation: loose (untrimmed) jump threads, recent-stitch highlight.
    if (sim !== null) {
      if (sim.untrimmedJumps && loose.count > 0) {
        looseProgress(loose, progress, total, looseProg);
        if (!haveNeedle) looseProg.partial = false;
        const first = looseProg.first;
        const n = looseProg.full - first + (looseProg.partial ? 1 : 0);
        if (n > 0) {
          gl.bindVertexArray(g.loose.vao);
          pointInstances(gl, g.loose.vbo, first);
          const partial = looseProg.partial ? looseProg.full - first : -1;
          const alpha = options.dimmed === true ? 0.5 : 0.95;
          useLine(g.line);
          if (realistic) {
            // Soft shadow under the loose thread, then the thread itself, slightly sagging.
            resetLineDraw(ld, s.looseHalfWidthPx * 0.6, 0.3 * alpha * (0.4 + 0.6 * s.detail));
            ld.glowPx = Math.max(s.looseHalfWidthPx * 1.5, 1.5);
            ld.radiusPx = ld.halfWidthPx + ld.glowPx + 1;
            ld.overrideWeight = 1;
            ld.offsetX = s.looseShadowOffsetXPx;
            ld.offsetY = s.looseShadowOffsetYPx;
            ld.sagPx = s.looseSagPx;
            ld.partialIndex = partial;
            drawLine(g.line, g.loose.vao, n);
          }
          resetLineDraw(ld, s.looseHalfWidthPx, alpha);
          ld.partialIndex = partial;
          if (realistic) {
            ld.sagPx = s.looseSagPx;
            ld.shade = s.detail;
          }
          drawLine(g.line, g.loose.vao, n);
        }
      }

      if (sim.recent > 0 && nStitches > 0) {
        const first = Math.max(0, nStitches - sim.recent);
        const n = nStitches - first;
        const partial = stitchProg.partial ? stitchProg.full - first : -1;
        gl.bindVertexArray(g.recentVao);
        pointInstances(gl, g.stitches.vbo, first);
        // A glow on top that tints the newest stitches and fades with age (a comet tail).
        useLine(g.line);
        resetLineDraw(ld, s.threadHalfWidthPx, 0.42);
        ld.glowPx = s.recentGlowPx;
        ld.radiusPx = s.threadHalfWidthPx + s.recentGlowPx + 1;
        ld.r = recentRgb[0];
        ld.g = recentRgb[1];
        ld.b = recentRgb[2];
        ld.overrideWeight = 1;
        ld.fadeCount = n;
        ld.partialIndex = partial;
        drawLine(g.line, g.recentVao, n);
      }
    }

    // 3a. Outlines (display filter): a contrasting halo, then the line in its colour.
    if (outlineData.count > 0) {
      const dpr = W / cssWidth;
      useLine(g.line);
      resetLineDraw(ld, 1.7 * dpr, 0.8);
      drawLine(g.line, g.outlineHalos.vao, outlineData.count);
      resetLineDraw(ld, 0.7 * dpr, 1);
      drawLine(g.line, g.outlines.vao, outlineData.count);
    }

    // 3b. Display filters: needle points (dark dot with a light halo), then function markers.
    if (options.needlePoints === true && points && points.count > 0 && s.pointAlpha > 0.01) {
      const n = markerCountAtProgress(points, progress, total);
      if (n > 0) {
        useLine(g.line);
        resetLineDraw(ld, s.pointRadiusPx + 0.9 * (W / cssWidth), 0.75 * s.pointAlpha);
        ld.r = marker.halo[0];
        ld.g = marker.halo[1];
        ld.b = marker.halo[2];
        ld.overrideWeight = 1;
        drawLine(g.line, g.points.vao, n);
        resetLineDraw(ld, s.pointRadiusPx, s.pointAlpha);
        ld.r = marker.ink[0];
        ld.g = marker.ink[1];
        ld.b = marker.ink[2];
        ld.overrideWeight = 1;
        drawLine(g.line, g.points.vao, n);
      }
    }
    if (options.functionMarkers === true && markers && markers.count > 0 && g.marker) {
      const n = markerCountAtProgress(markers, progress, total);
      if (n > 0) {
        const mp = g.marker;
        gl.useProgram(mp.program);
        gl.uniform2f(mp.center, view.centerX, view.centerY);
        gl.uniform2f(mp.clipPerMm, clipX, clipY);
        gl.uniform1f(mp.pxPerMm, s.pxPerMm);
        gl.uniform1f(mp.radiusPx, s.markerRadiusPx);
        gl.uniform1f(mp.scale, W / cssWidth);
        gl.uniform1f(mp.alpha, options.dimmed === true ? 0.6 : 1);
        gl.bindVertexArray(g.markers.vao);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, n);
      }
    }

    // 4. Overlay: soft glow, then the stitches in the highlight colour (shaded in realistic mode).
    if (overlay.count > 0) {
      useLine(g.line);
      resetLineDraw(ld, s.overlayHalfWidthPx, 0.35 * overlayA);
      ld.glowPx = s.glowPx;
      ld.radiusPx = s.overlayHalfWidthPx + s.glowPx + 1;
      ld.r = overlayR;
      ld.g = overlayG;
      ld.b = overlayB;
      ld.overrideWeight = 1;
      drawLine(g.line, g.overlay.vao, overlay.count);
      if (realistic) {
        useThread(realistic, s.overlayHalfWidthPx, 0, overlayA, overlayR, overlayG, overlayB, 1, -1, 0, 0);
        gl.bindVertexArray(g.overlay.vao);
        gl.drawElementsInstanced(gl.TRIANGLES, 6, gl.UNSIGNED_SHORT, THREAD_QUAD_OFFSET_BYTES, overlay.count);
      } else {
        resetLineDraw(ld, s.overlayHalfWidthPx, overlayA);
        ld.r = overlayR;
        ld.g = overlayG;
        ld.b = overlayB;
        ld.overrideWeight = 1;
        drawLine(g.line, g.overlay.vao, overlay.count);
      }
    }

    // 5. Needle / presser-foot marker.
    if (sim !== null && sim.needle && haveNeedle && g.needle) {
      const np = g.needle;
      const dpr = W / cssWidth;
      gl.useProgram(np.program);
      gl.uniform2f(np.center, view.centerX, view.centerY);
      gl.uniform2f(np.clipPerMm, clipX, clipY);
      gl.uniform1f(np.pxPerMm, s.pxPerMm);
      gl.uniform2f(np.needle, needle.x, needle.y);
      gl.uniform1f(np.extentPx, s.needleRingPx + s.needleStrokePx + 6 * dpr);
      gl.uniform1f(np.ringPx, s.needleRingPx);
      gl.uniform1f(np.strokePx, s.needleStrokePx);
      gl.uniform1f(np.dotPx, s.needleDotPx);
      gl.uniform1f(np.scale, dpr);
      gl.uniform3f(np.ink, marker.ink[0], marker.ink[1], marker.ink[2]);
      gl.uniform3f(np.halo, marker.halo[0], marker.halo[1], marker.halo[2]);
      gl.bindVertexArray(g.needleVao);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    gl.bindVertexArray(null);
  }

  function useThread(
    th: ThreadProgram,
    halfWidthPx: number,
    shadowAlpha: number,
    alpha: number,
    r: number,
    gr: number,
    b: number,
    overrideWeight: number,
    partialIndex: number,
    instanceBase: number,
    spread: number,
  ): void {
    const s = frame;
    gl.useProgram(th.program);
    gl.uniform1f(th.spread, spread);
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
    gl.uniform1i(th.partialIndex, partialIndex);
    gl.uniform2f(th.partialEnd, needle.x, needle.y);
    gl.uniform1i(th.instanceBase, instanceBase);
  }

  function useLine(p: LineProgram): void {
    gl.useProgram(p.program);
    gl.uniform2f(p.center, view.centerX, view.centerY);
    gl.uniform2f(p.clipPerMm, clipX, clipY);
    gl.uniform1f(p.pxPerMm, frame.pxPerMm);
    gl.uniform2f(p.partialEnd, needle.x, needle.y);
  }

  function drawLine(p: LineProgram, vao: WebGLVertexArrayObject, count: number): void {
    gl.uniform1f(p.halfWidthPx, ld.halfWidthPx);
    gl.uniform1f(p.radiusPx, ld.radiusPx);
    gl.uniform1f(p.alpha, ld.alpha);
    gl.uniform4f(p.override, ld.r, ld.g, ld.b, ld.overrideWeight);
    gl.uniform2f(p.dash, ld.dashOn, ld.dashPeriod);
    gl.uniform1f(p.glowPx, ld.glowPx);
    gl.uniform2f(p.offsetPx, ld.offsetX, ld.offsetY);
    gl.uniform1f(p.sagPx, ld.sagPx);
    gl.uniform1f(p.shade, ld.shade);
    gl.uniform1f(p.fadeCount, ld.fadeCount);
    gl.uniform1i(p.partialIndex, ld.partialIndex);
    gl.uniform1f(p.base, ld.base);
    gl.uniform1f(p.spread, ld.spread);
    gl.uniform2f(p.runDepth, ld.depth ? runScale : 0, ld.depth ? runStep : 0);
    gl.bindVertexArray(vao);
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
      decoded = decodeStitchBuffer(buffer);
      simIndex = null;
      const segs = buildSegments(decoded);
      palette = buildPalette(threadColors ?? [], maxBlockOf(decoded) + 1);
      points = null;
      markers = null;
      pointData = new ArrayBuffer(0);
      markerData = new ArrayBuffer(0);
      stitches = { instances: packInstances(segs.stitches, palette), cmd: segs.stitches.cmd, count: segs.stitches.count };
      stitchList = segs.stitches;
      spreadDone = false;
      jumps = { instances: packInstances(segs.jumps, palette), cmd: segs.jumps.cmd, count: segs.jumps.count };
      loose = segs.loose;
      looseInstances = packInstances(segs.loose, palette);
      commandCount = segs.commandCount;
      stitchCount = countStitches(decoded);
      const levels = Math.min(segs.runCount, MAX_RUN_LEVELS);
      runScale = segs.runCount > MAX_RUN_LEVELS ? MAX_RUN_LEVELS / segs.runCount : 1;
      runStep = 1 / (levels + 2);
      if (gpu && !lost) {
        upload(gl, gpu.stitches, stitches.instances);
        upload(gl, gpu.jumps, jumps.instances);
        upload(gl, gpu.loose, looseInstances);
        upload(gl, gpu.points, pointData);
        upload(gl, gpu.markers, markerData);
      }
      ensureFilterLayers();
      ensureSpread();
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
      if (gpu && !lost) upload(gl, gpu.overlay, overlay.instances);
    },

    setFabrics(pieces: readonly FabricPiece[] | null): void {
      if (disposed) return;
      fabrics = pieces ? [...pieces] : [];
      fabricVersion++;
    },

    setOutlines(lines: readonly OutlineLine[] | null): void {
      if (disposed) return;
      outlineData = lines && lines.length ? packOutlines(lines) : { lines: new ArrayBuffer(0), halos: new ArrayBuffer(0), count: 0 };
      if (gpu && !lost) {
        upload(gl, gpu.outlines, outlineData.lines);
        upload(gl, gpu.outlineHalos, outlineData.halos);
      }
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
        marker = markerColorsFor(options.background);
      }
      if ('simulation' in next) {
        // mergeOptions stores the resolved form (every field set).
        sim = (options.simulation as ResolvedSimulation | undefined) ?? null;
        const c = parseHexColor(sim?.recentColor ?? DEFAULT_RECENT_COLOR) ?? [255, 176, 0, 255];
        recentRgb = [c[0] / 255, c[1] / 255, c[2] / 255];
      }
      if (next.needlePoints === true || next.functionMarkers === true) ensureFilterLayers();
      if (next.spread === true) ensureSpread();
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
      stitchList = null;
      jumps = EMPTY_LAYER;
      loose = EMPTY_LOOSE;
      looseInstances = new ArrayBuffer(0);
      overlay = EMPTY_LAYER;
      points = null;
      markers = null;
      pointData = new ArrayBuffer(0);
      markerData = new ArrayBuffer(0);
      decoded = null;
      simIndex = null;
    },
  };
  return renderer;
}
