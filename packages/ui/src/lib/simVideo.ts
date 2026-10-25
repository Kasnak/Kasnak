// Sew-out video export (D-41): an offscreen stitch renderer plays the pattern at a chosen speed
// into a 2D canvas (fabric, hoop, stitches, needle, optional title card), recorded to WebM with
// MediaRecorder + canvas.captureStream. Real-time recording: the video takes total / speed.
// Frames are pushed with `requestFrame()` right after each composite (captureStream(0), see
// docs/renderer.md §8), so recording does not depend on requestAnimationFrame or page visibility.
// MediaRecorder leaves the WebM duration empty; fix-webm-duration writes it so players can seek.

import type { PatternData, Rect } from '@kasnak/engine-api';
import type { FabricPiece } from '@kasnak/renderer';
import fixWebmDuration from 'fix-webm-duration';
import { createRenderer } from '../canvas/renderer';
import { progressAt, type Timeline } from './sim';

export function videoSupported(): boolean {
  try {
    return (
      typeof MediaRecorder !== 'undefined' &&
      typeof document !== 'undefined' &&
      typeof (document.createElement('canvas') as HTMLCanvasElement & { captureStream?: unknown }).captureStream === 'function'
    );
  } catch {
    return false;
  }
}

export interface SewOutVideo {
  width: number;
  height: number;
  /** Multiple of machine time (0 = as fast as the frames allow: the whole sew-out in ~20 s). */
  speed: number;
  fps?: number;
  /** Title card text (design name), null = none. */
  title: string | null;
  subtitle?: string;
  fabric: string;
  hoop: { width: number; height: number } | null;
  realistic: boolean;
  /** ui-decor (K5, AP-07): appliqué fabric pieces, laid down at their placement stop (`fromCommand`). */
  fabrics?: readonly FabricPiece[] | null;
}

function pickMime(): string {
  for (const m of ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm']) {
    try {
      if (MediaRecorder.isTypeSupported(m)) return m;
    } catch {
      /* older browsers */
    }
  }
  return 'video/webm';
}

/** Record the sew-out; `onProgress` gets 0..1; rejects with AbortError when `signal` aborts. */
export async function recordSewOut(
  pattern: PatternData,
  timeline: Timeline,
  bounds: Rect | null,
  o: SewOutVideo,
  onProgress: (f: number) => void,
  signal: AbortSignal,
): Promise<Blob> {
  const fps = o.fps ?? 30;
  const out = document.createElement('canvas');
  out.width = o.width;
  out.height = o.height;
  const ctx = out.getContext('2d');
  if (!ctx) throw new Error('2D canvas unavailable');
  const glCanvas = document.createElement('canvas');
  const r = createRenderer(glCanvas);
  r.resize(o.width, o.height, 1);
  r.setPattern(pattern.buffer, pattern.threads.map((t) => t.color));
  r.setFabrics(o.fabrics?.length ? o.fabrics : null); // ui-decor (K5, AP-07)
  r.setOptions({ simulation: { untrimmedJumps: true, needle: true, recent: 0 } });

  // view: the hoop and the design with a margin
  const hw = (o.hoop?.width ?? 100) / 2;
  const hh = (o.hoop?.height ?? 100) / 2;
  const minX = Math.min(-hw, bounds?.min.x ?? -hw);
  const maxX = Math.max(hw, bounds?.max.x ?? hw);
  const minY = Math.min(-hh, bounds?.min.y ?? -hh);
  const maxY = Math.max(hh, bounds?.max.y ?? hh);
  const zoom = Math.min(o.width / ((maxX - minX) * 1.12), o.height / ((maxY - minY) * 1.12));
  const cx = (minX + maxX) / 2;
  const cy = (minY + maxY) / 2;
  r.setView({ centerX: cx, centerY: cy, zoom });
  const sx = (x: number) => o.width / 2 + (x - cx) * zoom;
  const sy = (y: number) => o.height / 2 + (y - cy) * zoom;

  // speed 0 ("Max"): the whole sew-out in about 20 seconds
  const speed = o.speed > 0 ? o.speed : Math.max(1, timeline.total / 20);
  const sewSeconds = timeline.total / speed;
  const titleSeconds = o.title ? 2 : 0;
  const holdSeconds = 1.5;
  const totalSeconds = titleSeconds + sewSeconds + holdSeconds;

  type FrameTrack = MediaStreamTrack & { requestFrame?: () => void };
  const manual = typeof window !== 'undefined' && 'CanvasCaptureMediaStreamTrack' in window;
  const stream = (out as HTMLCanvasElement & { captureStream(fps?: number): MediaStream }).captureStream(manual ? 0 : fps);
  const track = stream.getVideoTracks()[0] as FrameTrack | undefined;
  const pushFrame = () => {
    if (manual) track?.requestFrame?.();
  };
  const recorder = new MediaRecorder(stream, { mimeType: pickMime(), videoBitsPerSecond: 6_000_000 });
  const chunks: Blob[] = [];
  recorder.ondataavailable = (e) => e.data.size && chunks.push(e.data);
  const stopped = new Promise<void>((res) => (recorder.onstop = () => res()));

  const drawBase = () => {
    ctx.fillStyle = '#e9ebef';
    ctx.fillRect(0, 0, o.width, o.height);
    const fx = sx(-hw);
    const fy = sy(-hh);
    const fw = hw * 2 * zoom;
    const fh = hh * 2 * zoom;
    const rad = Math.min(fw, fh) * 0.06;
    ctx.beginPath();
    ctx.roundRect?.(fx - 8, fy - 8, fw + 16, fh + 16, rad);
    ctx.fillStyle = o.fabric;
    ctx.fill();
    ctx.lineWidth = 3;
    ctx.strokeStyle = '#8f99a8';
    ctx.stroke();
  };
  const drawTitle = () => {
    drawBase();
    ctx.fillStyle = 'rgba(0,0,0,0.55)';
    ctx.fillRect(0, o.height * 0.36, o.width, o.height * 0.28);
    ctx.fillStyle = '#ffffff';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.font = `600 ${Math.round(o.height * 0.07)}px system-ui, sans-serif`;
    ctx.fillText(o.title ?? '', o.width / 2, o.height * 0.47);
    if (o.subtitle) {
      ctx.font = `${Math.round(o.height * 0.035)}px system-ui, sans-serif`;
      ctx.fillText(o.subtitle, o.width / 2, o.height * 0.56);
    }
  };
  const drawSew = (progress: number) => {
    r.setOptions({ mode: o.realistic ? 'realistic' : 'flat', showJumps: false, progress, background: undefined });
    r.render();
    drawBase();
    ctx.drawImage(glCanvas, 0, 0, o.width, o.height);
  };

  recorder.start(250);
  const t0 = performance.now();
  try {
    await new Promise<void>((resolve, reject) => {
      const frame = () => {
        if (signal.aborted) {
          reject(new DOMException('Cancelled', 'AbortError'));
          return;
        }
        const t = (performance.now() - t0) / 1000;
        if (t < titleSeconds) drawTitle();
        else {
          const simT = Math.min(timeline.total, (t - titleSeconds) * speed);
          drawSew(progressAt(timeline, simT));
        }
        pushFrame(); // same task as the render + composite
        onProgress(Math.min(1, t / totalSeconds));
        if (t >= totalSeconds) resolve();
        else setTimeout(frame, 1000 / fps);
      };
      frame();
    });
  } finally {
    if (recorder.state !== 'inactive') recorder.stop();
    await stopped;
    stream.getTracks().forEach((tr) => tr.stop());
    r.dispose();
  }
  const blob = new Blob(chunks, { type: 'video/webm' });
  try {
    return await fixWebmDuration(blob, performance.now() - t0, { logger: false });
  } catch {
    return blob;
  }
}
