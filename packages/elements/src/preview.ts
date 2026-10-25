// Vector previews of elements (and of any objects, e.g. the user's own elements): an SVG drawn
// from the objects' geometry — fills and satin areas filled, satin lines stroked at their width,
// runs as thin lines, letters as SVG text — so the library shows every element instantly, on the
// desktop and the web, without asking the engine.

import type { KObject, Thread } from '@kasnak/engine-api';
import { objectBox } from './kit/objects';
import { flattenPath, pathD, polylineD } from './kit/path';
import { boxOf, type Box } from './kit/vec';

export interface PreviewOptions {
  /** Extra space around the artwork (mm); default 1.5. */
  padding?: number;
  /** Background colour; default none (transparent). */
  background?: string | null;
  /** Accessible title. */
  title?: string;
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function shade(hex: string, k: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  const c = (v: number) => Math.max(0, Math.min(255, Math.round(v * k)));
  return `#${[(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => c(v).toString(16).padStart(2, '0')).join('')}`;
}

function fontFamily(name: string): string {
  if (/script|brush|hand/i.test(name)) return "'Segoe Script','Brush Script MT','Snell Roundhand',cursive";
  if (/serif|slab/i.test(name) && !/sans/i.test(name)) return "Georgia,'Times New Roman',serif";
  return "system-ui,'Segoe UI',Arial,sans-serif";
}

/** Approximate box of a text object (for previews only). */
function textBox(o: KObject): Box | null {
  if (o.shape.type !== 'text') return null;
  const t = o.transform ?? [1, 0, 0, 1, 0, 0];
  const lines = o.shape.text.split('\n');
  const h = o.shape.height_mm;
  const w = Math.max(...lines.map((l) => Array.from(l).length)) * h * 0.72;
  const total = h * (1 + (lines.length - 1) * o.shape.line_spacing);
  return boxOf([
    { x: t[4] - w / 2, y: t[5] - h },
    { x: t[4] + w / 2, y: t[5] - h + total },
  ]);
}

function matrix(o: KObject): string {
  return o.transform ? ` transform="matrix(${o.transform.map((v) => Math.round(v * 1e4) / 1e4).join(' ')})"` : '';
}

function objectSvg(o: KObject, threads: Thread[]): string {
  const color = threads[o.thread]?.color ?? '#333333';
  const edge = shade(color, 0.72);
  const tf = matrix(o);
  const sh = o.shape;
  const st = o.stitch;
  if (sh.type === 'text') {
    const t = o.transform ?? [1, 0, 0, 1, 0, 0];
    const font = sh.font.source === 'builtin' ? sh.font.name : sh.font.source === 'system' ? sh.font.family : '';
    const size = sh.height_mm / 0.7;
    const weight = /block|slab|bold|brush/i.test(font) ? 700 : 500;
    const lines = sh.text.split('\n');
    return lines
      .map(
        (l, i) =>
          `<text x="${t[4].toFixed(2)}" y="${(t[5] + i * sh.height_mm * sh.line_spacing).toFixed(2)}" font-size="${size.toFixed(2)}" font-family="${esc(fontFamily(font))}" font-weight="${weight}" text-anchor="middle" fill="${color}">${esc(l)}</text>`,
      )
      .join('');
  }
  if (sh.type === 'column') {
    const a = flattenPath(sh.rail_a)[0]?.points ?? [];
    const b = flattenPath(sh.rail_b)[0]?.points ?? [];
    return `<path d="${polylineD([...a, ...b.slice().reverse()], true)}" fill="${color}" stroke="${edge}" stroke-width="0.12" stroke-linejoin="round"${tf}/>`;
  }
  if (sh.type === 'points' || sh.type === 'stitches') {
    const pts = sh.type === 'points' ? sh.points : sh.stitches.filter((s) => s.kind === 'stitch');
    return `<path d="${polylineD(pts, false)}" fill="none" stroke="${color}" stroke-width="0.3"${tf}/>`;
  }
  const d = pathD(sh.path);
  const closed = sh.path.subpaths.length > 0 && sh.path.subpaths.every((s) => s.closed);
  switch (st.type) {
    case 'satin':
      if (closed && !st.centre_line) return `<path d="${d}" fill="${color}" fill-rule="evenodd" stroke="${edge}" stroke-width="0.12"${tf}/>`;
      return `<path d="${d}" fill="none" stroke="${color}" stroke-width="${st.width}" stroke-linejoin="round" stroke-linecap="round"${tf}/>`;
    case 'run':
    case 'motif_run':
    case 'manual':
    case 'imported': {
      const w = st.type === 'run' && st.repeats >= 3 ? 0.6 : 0.35;
      return `<path d="${d}" fill="none" stroke="${color}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"${tf}/>`;
    }
    case 'applique':
      return `<path d="${d}" fill="${color}" fill-opacity="0.35" fill-rule="evenodd" stroke="${color}" stroke-width="${st.cover_width}"${tf}/>`;
    case 'open_fill':
    case 'stipple':
    case 'cross':
      return `<path d="${d}" fill="${color}" fill-opacity="0.55" fill-rule="evenodd" stroke="${edge}" stroke-width="0.12"${tf}/>`;
    default:
      return `<path d="${d}" fill="${color}" fill-rule="evenodd" stroke="${edge}" stroke-width="0.12"${tf}/>`;
  }
}

/** Bounds of objects for previews (text approximated). */
export function previewBox(objects: KObject[]): Box | null {
  const boxes = objects.map((o) => (o.shape.type === 'text' ? textBox(o) : objectBox(o))).filter((b): b is Box => !!b);
  return boxOf(boxes.flatMap((b) => [{ x: b.minX, y: b.minY }, { x: b.maxX, y: b.maxY }]));
}

/** An SVG document showing `objects` (`object.thread` indexes `threads`), sized by its viewBox. */
export function previewSvg(objects: KObject[], threads: Thread[], opts: PreviewOptions = {}): string {
  const pad = opts.padding ?? 1.5;
  const box = previewBox(objects.filter((o) => o.visible !== false)) ?? { minX: -10, minY: -10, maxX: 10, maxY: 10 };
  const x = box.minX - pad;
  const y = box.minY - pad;
  const w = Math.max(1, box.maxX - box.minX + 2 * pad);
  const h = Math.max(1, box.maxY - box.minY + 2 * pad);
  const body = objects
    .filter((o) => o.visible !== false && !o.guide)
    .map((o) => objectSvg(o, threads))
    .join('');
  const bg = opts.background ? `<rect x="${x.toFixed(2)}" y="${y.toFixed(2)}" width="${w.toFixed(2)}" height="${h.toFixed(2)}" fill="${opts.background}"/>` : '';
  const title = opts.title ? `<title>${esc(opts.title)}</title>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x.toFixed(2)} ${y.toFixed(2)} ${w.toFixed(2)} ${h.toFixed(2)}" role="img">${title}${bg}${body}</svg>`;
}
