// Sew-out video export (D-41): an offscreen stitch renderer plays the pattern at a chosen speed into a 2D canvas
// (fabric, hoop, stitches, needle, optional title card), saved as MP4 (lib/mp4.ts) or GIF (lib/gif.ts).
// Picture by picture, not in real time: the next one is drawn when the file has the last one, so a slow phone
// takes longer but loses nothing.

import type { PatternData, Rect } from '@kasnak/engine-api';
import type { FabricPiece } from '@kasnak/renderer';
import { createRenderer } from '../canvas/renderer';
import { gifWriter } from './gif';
import { mp4Config, mp4Writer } from './mp4';
import { progressAt, type Timeline } from './sim';

export type VideoFormat = 'mp4' | 'gif';
/** Pictures a second; a GIF counts in hundredths of a second, and more would only make it larger. */
const FPS: Record<VideoFormat, number> = { mp4: 30, gif: 10 };

/** Can this device make an MP4 of this size? A GIF always works. */
export const mp4Supported = async (width: number, height: number): Promise<boolean> => !!(await mp4Config(width, height, FPS.mp4));

export interface SewOutVideo {
  format: VideoFormat;
  width: number;
  height: number;
  /** Multiple of machine time (0 = the whole sew-out in ~20 s). */
  speed: number;
  /** Title card text (design name), null = none. */
  title: string | null;
  subtitle?: string;
  fabric: string;
  hoop: { width: number; height: number } | null;
  realistic: boolean;
  /** ui-decor (K5, AP-07): appliqué fabric pieces, laid down at their placement stop (`fromCommand`). */
  fabrics?: readonly FabricPiece[] | null;
}

/** Record the sew-out; `onProgress` gets 0..1; rejects with AbortError when `signal` aborts. */
export async function recordSewOut(
  pattern: PatternData,
  timeline: Timeline,
  bounds: Rect | null,
  o: SewOutVideo,
  onProgress: (f: number) => void,
  signal: AbortSignal,
): Promise<Uint8Array> {
  const fps = FPS[o.format];
  const out = document.createElement('canvas');
  out.width = o.width;
  out.height = o.height;
  const ctx = out.getContext('2d', { willReadFrequently: o.format === 'gif' });
  if (!ctx) throw new Error('2D canvas unavailable');
  const glCanvas = document.createElement('canvas');
  const r = createRenderer(glCanvas);
  r.resize(o.width, o.height, 1);
  r.setPattern(pattern.buffer, pattern.threads.map((t) => t.color));
  r.setFabrics(o.fabrics?.length ? o.fabrics : null); // ui-decor (K5, AP-07)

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
    // the needle and its foot leave at the end, or they cover the last letter
    const simulation = { untrimmedJumps: true, needle: progress < timeline.count, recent: 0 };
    r.setOptions({ mode: o.realistic ? 'realistic' : 'flat', showJumps: false, progress, background: undefined, simulation });
    r.render();
    drawBase();
    ctx.drawImage(glCanvas, 0, 0, o.width, o.height);
  };

  const frames = Math.ceil(totalSeconds * fps);
  let shown: number | undefined;
  const draw = (i: number) => {
    const t = i / fps;
    const progress = t < titleSeconds ? -1 : progressAt(timeline, (t - titleSeconds) * speed);
    if (progress !== shown) progress < 0 ? drawTitle() : drawSew(progress); // the title and the end stand still
    shown = progress;
    onProgress((i + 1) / frames);
  };
  /** Lets the window show the progress and take a tap on Cancel. */
  const pause = async () => {
    await new Promise((res) => setTimeout(res));
    if (signal.aborted) throw new DOMException('Cancelled', 'AbortError');
  };
  let mp4: ReturnType<typeof mp4Writer> | undefined;
  try {
    await pause();
    if (o.format === 'gif') {
      const gif = gifWriter(o.width, o.height, 100 / fps);
      for (let i = 0; i < frames; i++) {
        draw(i);
        gif.add(ctx.getImageData(0, 0, o.width, o.height).data);
        await pause();
      }
      return gif.end();
    }
    const config = await mp4Config(o.width, o.height, fps);
    if (!config) throw new Error('no H.264 encoder');
    mp4 = mp4Writer(config, fps);
    for (let i = 0; i < frames; i++) {
      draw(i);
      await mp4.add(out);
      await pause();
    }
    return await mp4.end();
  } finally {
    mp4?.close();
    r.dispose();
  }
}
