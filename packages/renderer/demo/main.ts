// Renderer demo: `pnpm --filter @kasnak/renderer exec vite demo --port 5181`
// Drag to pan, wheel to zoom. Exposes `window.kasnakDemo` for scripted checks.

import {
  createStitchRenderer,
  fitView,
  needlePosition,
  panBy,
  patternBounds,
  zoomAt,
  type KasnakStitchRenderer,
  type RenderMode,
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

function applyAll(): void {
  renderer.resize(cssWidth, cssHeight, window.devicePixelRatio || 1);
  renderer.setPattern(pattern.buffer, pattern.colors);
  applyOverlay();
  renderer.setView(view);
  renderer.setOptions({
    mode: currentMode(),
    showJumps: $<HTMLInputElement>('jumps').checked,
    dimmed: $<HTMLInputElement>('dimmed').checked,
    background: backgroundSelect.value || undefined,
    progress,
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
  const needle = needlePosition(pattern.buffer, progress);
  status.textContent =
    `${renderer.backend} | ${pattern.stitches.toLocaleString()} stitches | ${renderer.commandCount.toLocaleString()} cmds` +
    ` | zoom ${view.zoom.toFixed(2)} px/mm` +
    (needle ? ` | needle ${needle.x.toFixed(1)}, ${needle.y.toFixed(1)}` : '') +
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
  const v = Number(progressInput.value);
  progress = v >= renderer.commandCount ? undefined : v;
  renderer.setOptions({ progress });
  renderer.requestRender();
  updateStatus();
});
$<HTMLButtonElement>('fit').addEventListener('click', fit);

let playing = false;
$<HTMLButtonElement>('play').addEventListener('click', (e) => {
  playing = !playing;
  (e.target as HTMLButtonElement).textContent = playing ? 'Pause' : 'Play';
  if (playing) {
    if (progress === undefined) progress = 0;
    const perSecond = Math.max(200, renderer.commandCount / 12);
    let last = performance.now();
    const tick = (now: number): void => {
      if (!playing) return;
      progress = Math.min(renderer.commandCount, (progress ?? 0) + ((now - last) / 1000) * perSecond);
      last = now;
      renderer.setOptions({ progress });
      renderer.render();
      progressInput.value = String(Math.floor(progress));
      updateStatus();
      if (progress >= renderer.commandCount) {
        playing = false;
        progress = undefined;
        $<HTMLButtonElement>('play').textContent = 'Play';
        return;
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }
});

$<HTMLButtonElement>('stress').addEventListener('click', () => {
  const t0 = performance.now();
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
  setView,
  fit,
  updateStatus,
};
