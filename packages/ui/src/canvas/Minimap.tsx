// Mini-map (CV-02): a small overview of the hoop and the design in a canvas corner with the visible
// area as a frame. It appears while the view moves and the design is not entirely visible, and
// hides again 1.6 s later (stays while hovered / dragged). Drag the frame (or click anywhere) to
// pan. The thumbnail is drawn once per pattern change into a small canvas.

import { useEffect, useMemo, useRef, useState, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { Rect } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { unionRects } from '../lib/geometry';
import { visibleRect } from '../lib/view';
import { CMD_STITCH, decodeBuffer } from '../lib/stitchBuffer';
import { currentHoop } from '../store/store';

const W = 168;
const H = 120;
const PAD = 6;
const HIDE_MS = 1600;

export function Minimap() {
  const { t } = useTranslation();
  const c = useController();
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const pattern = useApp((s) => s.pattern);
  const bounds = useApp((s) => s.bounds);
  const hoop = useApp(currentHoop);
  const sim = useApp((s) => s.simulator.open);
  const fabric = useApp((s) => s.fabricColor);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [shown, setShown] = useState(false);
  const [hover, setHover] = useState(false);
  const dragging = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // The world area the map shows: hoop ∪ design.
  const world: Rect = useMemo(() => {
    const parts: Rect[] = [];
    const d = unionRects(Object.values(bounds));
    if (d) parts.push(d);
    if (hoop) parts.push({ min: { x: -hoop.width / 2, y: -hoop.height / 2 }, max: { x: hoop.width / 2, y: hoop.height / 2 } });
    return unionRects(parts) ?? { min: { x: -50, y: -50 }, max: { x: 50, y: 50 } };
  }, [bounds, hoop]);
  const scale = Math.min((W - 2 * PAD) / Math.max(1, world.max.x - world.min.x), (H - 2 * PAD) / Math.max(1, world.max.y - world.min.y));
  const ox = PAD + ((W - 2 * PAD) - (world.max.x - world.min.x) * scale) / 2;
  const oy = PAD + ((H - 2 * PAD) - (world.max.y - world.min.y) * scale) / 2;
  const mx = (x: number) => ox + (x - world.min.x) * scale;
  const my = (y: number) => oy + (y - world.min.y) * scale;

  const vis = visibleRect(view, viewport);
  const needed = vis.min.x > world.min.x + 0.5 || vis.min.y > world.min.y + 0.5 || vis.max.x < world.max.x - 0.5 || vis.max.y < world.max.y - 0.5;

  // show on view changes while zoomed in, hide after a pause
  useEffect(() => {
    if (!needed) {
      setShown(false);
      return;
    }
    setShown(true);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      if (!dragging.current) setShown(false);
    }, HIDE_MS);
    return () => {
      if (timer.current) clearTimeout(timer.current);
    };
  }, [view, needed]);

  // thumbnail
  useEffect(() => {
    const cv = canvasRef.current;
    const g = cv?.getContext('2d');
    if (!cv || !g) return;
    const dpr = window.devicePixelRatio || 1;
    cv.width = W * dpr;
    cv.height = H * dpr;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    if (hoop) {
      g.fillStyle = fabric;
      g.fillRect(mx(-hoop.width / 2), my(-hoop.height / 2), hoop.width * scale, hoop.height * scale);
      g.strokeStyle = 'rgba(128,128,128,0.8)';
      g.lineWidth = 1;
      g.strokeRect(mx(-hoop.width / 2), my(-hoop.height / 2), hoop.width * scale, hoop.height * scale);
    }
    if (!pattern) return;
    const d = decodeBuffer(pattern.buffer);
    const colors = pattern.threads.map((th) => th.color);
    g.lineWidth = 0.8;
    // At most ~40k segments: sample long designs.
    const step = Math.max(1, Math.ceil(d.count / 40000));
    let block = -1;
    g.beginPath();
    for (let i = step; i < d.count; i += step) {
      if (d.kind[i] !== CMD_STITCH || d.kind[i - step] !== CMD_STITCH) continue;
      if (d.block[i] !== block) {
        g.stroke();
        block = d.block[i];
        g.strokeStyle = colors[block] ?? '#888';
        g.beginPath();
      }
      g.moveTo(mx(d.x[i - step]), my(d.y[i - step]));
      g.lineTo(mx(d.x[i]), my(d.y[i]));
    }
    g.stroke();
    // (redrawn when the map appears: the canvas only exists while it is shown)
  }, [pattern, hoop, world, scale, fabric, shown, hover]); // eslint-disable-line react-hooks/exhaustive-deps

  if (sim || (!shown && !hover && !dragging.current)) return null;

  const panTo = (e: RPointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - r.left - ox) / scale + world.min.x;
    const y = (e.clientY - r.top - oy) / scale + world.min.y;
    c.setView({ ...c.store.getState().view, centerX: x, centerY: y });
  };

  return (
    <div
      className="k-minimap"
      role="img"
      aria-label={t('canvasK1.minimap')}
      onPointerEnter={() => setHover(true)}
      onPointerLeave={() => setHover(false)}
      onPointerDown={(e) => {
        e.stopPropagation();
        e.currentTarget.setPointerCapture?.(e.pointerId);
        dragging.current = true;
        panTo(e);
      }}
      onPointerMove={(e) => {
        e.stopPropagation();
        if (dragging.current) panTo(e);
      }}
      onPointerUp={(e) => {
        e.stopPropagation();
        dragging.current = false;
      }}
      onWheel={(e) => e.stopPropagation()}
    >
      <canvas ref={canvasRef} style={{ width: W, height: H }} />
      <div
        className="k-minimap-frame"
        style={{
          left: Math.max(0, mx(vis.min.x)),
          top: Math.max(0, my(vis.min.y)),
          width: Math.min(W, mx(vis.max.x)) - Math.max(0, mx(vis.min.x)),
          height: Math.min(H, my(vis.max.y)) - Math.max(0, my(vis.min.y)),
        }}
      />
    </div>
  );
}
