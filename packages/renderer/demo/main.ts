// Renderer demo: `pnpm --filter @kasnak/renderer exec vite demo --port 5181`
// Drag to pan, wheel to zoom. Exposes `window.kasnakDemo` for scripted checks.

import {
  blockRanges,
  CMD_COLOR_CHANGE,
  CMD_END,
  CMD_JUMP,
  CMD_STOP,
  CMD_TRIM,
  createStitchRenderer,
  decodeStitchBuffer,
  eventsBetween,
  fitView,
  needleState,
  panBy,
  patternBounds,
  zoomAt,
  type DecodedStitches,
  type KasnakStitchRenderer,
  type RenderMode,
  type SimulationEvent,
  type SimulationOptions,
  type ViewState,
} from '../src/index';
import { buildDemoPattern, buildStressPattern, type DemoPattern } from './patterns';

const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`missing #${id}`);
  return el as T;
};

const stage = $<HTMLDivElement>('stage');
let canvas = $<HTMLCanvasElement>('canvas');
const status = $<HTMLDivElement>('status');
const progressInput = $<HTMLInputElement>('progress');
const overlaySelect = $<HTMLSelectElement>('overlay');
const backgroundSelect = $<HTMLSelectElement>('background');
const backendSelect = $<HTMLSelectElement>('backend');

let pattern: DemoPattern = buildDemoPattern();
let decoded: DecodedStitches = decodeStitchBuffer(pattern.buffer);
let lastEvent = '';
let renderer: KasnakStitchRenderer = createStitchRenderer(canvas);
let view: ViewState = { centerX: 0, centerY: 0, zoom: 4 };
let cssWidth = 1;
let cssHeight = 1;
let progress: number | undefined;
let fps = 0;
let renderMs = 0;

function currentMode(): RenderMode {
  const el = document.querySelector<HTMLInputElement>('input[name=mode]:checked');
  return el?.value === 'flat' ? 'flat' : 'realistic';
}

function simulation(): SimulationOptions | null {
  return $<HTMLInputElement>('simulate').checked ? { untrimmedJumps: true, needle: true, recent: 24 } : null;
}

function describeEvent(e: SimulationEvent): string {
  switch (e.kind) {
    case CMD_TRIM:
      return `trim @${e.index}`;
    case CMD_COLOR_CHANGE:
      return `colour change -> ${pattern.colors[e.block + 1] ?? '?'}`;
    case CMD_STOP:
      return `stop @${e.index}`;
    case CMD_JUMP:
      return `jump @${e.index}`;
    case CMD_END:
      return 'end';
    default:
      return '';
  }
}

/** Thread-coloured scrubber from blockRanges(). */
function buildScrubber(): void {
  const bar = $<HTMLDivElement>('scrub');
  bar.replaceChildren(
    ...blockRanges(decoded).map((r) => {
      const d = document.createElement('div');
      d.style.flex = `${r.end - r.start} 0 0`;
      d.style.background = pattern.colors[r.block] ?? '#888';
      d.title = `block ${r.block}: commands ${r.start}-${r.end - 1}, ${r.stitches} stitches`;
      return d;
    }),
  );
}

function setProgress(next: number | undefined): void {
  const prev = progress;
  progress = next === undefined || next >= renderer.commandCount ? undefined : Math.max(0, next);
  const events = prev !== undefined && (progress ?? Infinity) > prev ? eventsBetween(decoded, prev, progress) : [];
  if (events.length) lastEvent = describeEvent(events[events.length - 1]);
  $<HTMLSpanElement>('event').textContent = lastEvent;
  renderer.setOptions({ progress });
  progressInput.value = String(Math.floor(progress ?? renderer.commandCount));
}

function applyAll(): void {
  renderer.resize(cssWidth, cssHeight, window.devicePixelRatio || 1);
  decoded = decodeStitchBuffer(pattern.buffer);
  buildScrubber();
  renderer.setPattern(pattern.buffer, pattern.colors);
  applyOverlay();
  renderer.setView(view);
  renderer.setOptions({
    mode: currentMode(),
    showJumps: $<HTMLInputElement>('jumps').checked,
    dimmed: $<HTMLInputElement>('dimmed').checked,
    background: backgroundSelect.value || undefined,
    progress,
    simulation: simulation(),
    ...filterOptions(),
  });
  progressInput.max = String(renderer.commandCount);
  progressInput.value = String(progress ?? renderer.commandCount);
  renderer.requestRender();
}

function applyOverlay(): void {
  const i = Number(overlaySelect.value);
  const obj = Number.isInteger(i) && i >= 0 ? pattern.objects[i] : undefined;
  renderer.setOverlay(obj ? obj.buffer : null, '#ff7a1a');
}

function fillOverlaySelect(): void {
  overlaySelect.replaceChildren(new Option('none', '-1'), ...pattern.objects.map((o, i) => new Option(o.name, String(i))));
}

function fit(): void {
  view = fitView(patternBounds(pattern.buffer), cssWidth, cssHeight, 24);
  renderer.setView(view);
  renderer.requestRender();
}

function setView(next: ViewState): void {
  view = next;
  renderer.setView(view);
  renderer.requestRender();
}

function updateStatus(): void {
  const needle = needleState(decoded, progress); // O(1) after the first call (cached tables)
  status.textContent =
    `${renderer.backend} | ${pattern.stitches.toLocaleString()} stitches | ${renderer.commandCount.toLocaleString()} cmds` +
    ` | zoom ${view.zoom.toFixed(2)} px/mm` +
    (needle ? ` | stitch ${needle.stitchIndex} | needle ${needle.x.toFixed(1)}, ${needle.y.toFixed(1)}` : '') +
    (fps ? ` | ${fps.toFixed(0)} fps, render() ${renderMs.toFixed(2)} ms CPU` : '');
}

// Resize handling: CSS size from layout, device pixels from devicePixelRatio.
new ResizeObserver(() => {
  const r = stage.getBoundingClientRect();
  const first = cssWidth <= 1;
  cssWidth = Math.max(1, r.width);
  cssHeight = Math.max(1, r.height);
  renderer.resize(cssWidth, cssHeight, window.devicePixelRatio || 1);
  if (first) fit();
  renderer.requestRender();
  updateStatus();
}).observe(stage);

// Pan / zoom.
let drag: { x: number; y: number } | null = null;
function bindCanvas(c: HTMLCanvasElement): void {
  c.addEventListener('pointerdown', (e) => {
    drag = { x: e.clientX, y: e.clientY };
    c.setPointerCapture(e.pointerId);
    c.style.cursor = 'grabbing';
  });
  c.addEventListener('pointermove', (e) => {
    if (!drag) return;
    setView(panBy(view, e.clientX - drag.x, e.clientY - drag.y));
    drag = { x: e.clientX, y: e.clientY };
    updateStatus();
  });
  const end = (): void => {
    drag = null;
    c.style.cursor = 'grab';
  };
  c.addEventListener('pointerup', end);
  c.addEventListener('pointercancel', end);
  c.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const rect = c.getBoundingClientRect();
      setView(zoomAt(view, cssWidth, cssHeight, e.clientX - rect.left, e.clientY - rect.top, Math.exp(-e.deltaY * 0.0015)));
      updateStatus();
    },
    { passive: false },
  );
}
bindCanvas(canvas);

// Controls.
for (const el of document.querySelectorAll<HTMLInputElement>('input[name=mode]')) {
  el.addEventListener('change', () => {
    renderer.setOptions({ mode: currentMode() });
    renderer.requestRender();
  });
}
$<HTMLInputElement>('jumps').addEventListener('change', (e) => {
  renderer.setOptions({ showJumps: (e.target as HTMLInputElement).checked });
  renderer.requestRender();
});
// Display filters (CV-10) and the flat thread look (CV-09).
function filterOptions() {
  return {
    showStitches: !$<HTMLInputElement>('hideStitches').checked,
    needlePoints: $<HTMLInputElement>('points').checked,
    functionMarkers: $<HTMLInputElement>('markers').checked,
    flatShading: $<HTMLInputElement>('shading').checked ? 0.55 : 0,
  };
}
for (const id of ['hideStitches', 'points', 'markers', 'shading']) {
  $<HTMLInputElement>(id).addEventListener('change', () => {
    renderer.setOptions(filterOptions());
    renderer.requestRender();
  });
}
$<HTMLInputElement>('dimmed').addEventListener('change', (e) => {
  renderer.setOptions({ dimmed: (e.target as HTMLInputElement).checked });
  renderer.requestRender();
});
overlaySelect.addEventListener('change', () => {
  applyOverlay();
  renderer.requestRender();
});
backgroundSelect.addEventListener('change', () => {
  renderer.setOptions({ background: backgroundSelect.value || undefined });
  renderer.requestRender();
});
progressInput.addEventListener('input', () => {
  lastEvent = '';
  progress = undefined;
  setProgress(Number(progressInput.value));
  renderer.requestRender();
  updateStatus();
});
$<HTMLDivElement>('scrub').addEventListener('click', (e) => {
  const bar = e.currentTarget as HTMLDivElement;
  const r = bar.getBoundingClientRect();
  lastEvent = '';
  progress = undefined;
  setProgress(((e.clientX - r.left) / r.width) * renderer.commandCount);
  renderer.requestRender();
  updateStatus();
});
$<HTMLInputElement>('simulate').addEventListener('change', () => {
  renderer.setOptions({ simulation: simulation() });
  renderer.requestRender();
});
$<HTMLButtonElement>('fit').addEventListener('click', fit);

let playing = false;

/** Advance fractional progress at `perSecond` commands per second, rendering every frame. */
function play(perSecond: number): void {
  playing = true;
  $<HTMLButtonElement>('play').textContent = 'Pause';
  if (progress === undefined) setProgress(0);
  let last = performance.now();
  const tick = (now: number): void => {
    if (!playing) return;
    setProgress(Math.min(renderer.commandCount, (progress ?? 0) + ((now - last) / 1000) * perSecond));
    last = now;
    renderer.render(); // render in the same frame (also what canvas.captureStream needs)
    updateStatus();
    if (progress === undefined) {
      stop();
      return;
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

function stop(): void {
  playing = false;
  $<HTMLButtonElement>('play').textContent = 'Play';
}

$<HTMLButtonElement>('play').addEventListener('click', () => {
  if (playing) stop();
  else play(Number($<HTMLSelectElement>('speed').value) || 300);
});

// WebM export of the sew-out (see docs/renderer.md "Video export"): captureStream(0) +
// MediaRecorder; each frame is rendered and pushed with requestFrame() in the same task, so no
// preserveDrawingBuffer is needed and the export does not depend on requestAnimationFrame.
let lastRecording: { size: number; url: string; type: string } | null = null;
$<HTMLButtonElement>('record').addEventListener('click', () => {
  void recordWebM(6, 30);
});

async function recordWebM(seconds: number, fpsOut: number): Promise<void> {
  if (playing) stop();
  const stream = canvas.captureStream(0);
  const track = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
  const type = ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm'].find((t) => MediaRecorder.isTypeSupported(t)) ?? '';
  const recorder = new MediaRecorder(stream, type ? { mimeType: type, videoBitsPerSecond: 8_000_000 } : undefined);
  const chunks: Blob[] = [];
  recorder.ondataavailable = (e) => {
    if (e.data.size > 0) chunks.push(e.data);
  };
  const stopped = new Promise<void>((resolve) => {
    recorder.onstop = () => resolve();
  });
  recorder.start();
  lastEvent = '';
  progress = undefined;
  const frames = Math.round(seconds * fpsOut);
  const total = renderer.commandCount;
  for (let f = 0; f <= frames; f++) {
    setProgress(f === frames ? undefined : (total * f) / frames);
    renderer.render();
    track.requestFrame();
    await new Promise((resolve) => setTimeout(resolve, 1000 / fpsOut));
  }
  recorder.stop();
  await stopped;
  stream.getTracks().forEach((t) => t.stop());
  const blob = new Blob(chunks, { type: recorder.mimeType || 'video/webm' });
  if (lastRecording) URL.revokeObjectURL(lastRecording.url);
  lastRecording = { size: blob.size, url: URL.createObjectURL(blob), type: blob.type };
  const link = document.createElement('a');
  link.href = lastRecording.url;
  link.download = 'kasnak-sewout.webm';
  link.textContent = `WebM ${(blob.size / 1024).toFixed(0)} KB`;
  $<HTMLSpanElement>('event').replaceChildren(link);
  updateStatus();
}

$<HTMLButtonElement>('stress').addEventListener('click', () => {
  const t0 = performance.now();
  if (playing) stop();
  pattern = buildStressPattern(300_000);
  const t1 = performance.now();
  progress = undefined;
  fillOverlaySelect();
  applyAll();
  const t2 = performance.now();
  console.log(`stress pattern: ${pattern.stitches} stitches, generate ${(t1 - t0).toFixed(0)} ms, setPattern+upload ${(t2 - t1).toFixed(0)} ms`);
  fit();
  updateStatus();
});

// Benchmark: render every frame and report the frame rate.
let benchOn = false;
$<HTMLInputElement>('bench').addEventListener('change', (e) => {
  benchOn = (e.target as HTMLInputElement).checked;
  if (!benchOn) {
    fps = 0;
    updateStatus();
    return;
  }
  let frames = 0;
  let cpu = 0;
  let windowStart = performance.now();
  const loop = (): void => {
    if (!benchOn) return;
    const t = performance.now();
    renderer.render();
    cpu += performance.now() - t;
    frames++;
    const now = performance.now();
    if (now - windowStart >= 1000) {
      fps = (frames * 1000) / (now - windowStart);
      renderMs = cpu / frames;
      frames = 0;
      cpu = 0;
      windowStart = now;
      updateStatus();
    }
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
});

backendSelect.addEventListener('change', () => {
  renderer.dispose();
  const fresh = canvas.cloneNode(false) as HTMLCanvasElement;
  canvas.replaceWith(fresh);
  canvas = fresh;
  bindCanvas(canvas);
  renderer = createStitchRenderer(canvas, { preferBackend: backendSelect.value === 'canvas2d' ? 'canvas2d' : 'webgl2' });
  applyAll();
  updateStatus();
});

fillOverlaySelect();
applyAll();
updateStatus();

declare global {
  interface Window {
    kasnakDemo: unknown;
  }
}
window.kasnakDemo = {
  get renderer() {
    return renderer;
  },
  get view() {
    return view;
  },
  get decoded() {
    return decoded;
  },
  get lastRecording() {
    return lastRecording;
  },
  setView,
  setProgress,
  fit,
  updateStatus,
};
