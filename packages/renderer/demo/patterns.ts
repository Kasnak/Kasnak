// Synthetic but realistic test patterns for the renderer demo (mm, Y down, origin = hoop centre).
// These are simple generators written for the demo only; the real ones live in kasnak-stitch.

import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_TRIM, encodeStitchBuffer } from '../src/index';

type Pt = [number, number];

interface Cmd {
  x: number;
  y: number;
  kind: number;
  block: number;
}

interface DemoObject {
  name: string;
  color: string;
  points: Pt[];
  /** Reach this object with a plain jump (no trim) — leaves a loose jump thread until the next trim. */
  noTrim?: boolean;
}

export interface DemoPattern {
  buffer: ArrayBuffer;
  colors: string[];
  /** Buffers of single objects (for the overlay / selection demo). */
  objects: { name: string; buffer: ArrayBuffer }[];
  stitches: number;
}

function lock(points: Pt[], at: 'start' | 'end'): Pt[] {
  // Tiny back-and-forth tie stitches (0.5 mm) along the first / last direction.
  const [a, b] = at === 'start' ? [points[0], points[1] ?? points[0]] : [points[points.length - 1], points[points.length - 2] ?? points[0]];
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const len = Math.hypot(dx, dy) || 1;
  const p: Pt = [a[0] + (dx / len) * 0.5, a[1] + (dy / len) * 0.5];
  return at === 'start' ? [a, p, a] : [p, a];
}

/** Running stitch along a closed or open polyline, stitch length `len`. */
export function runningStitch(path: Pt[], len: number): Pt[] {
  const out: Pt[] = [path[0]];
  let carry = 0;
  for (let i = 1; i < path.length; i++) {
    const [x0, y0] = path[i - 1];
    const [x1, y1] = path[i];
    const seg = Math.hypot(x1 - x0, y1 - y0);
    let t = len - carry;
    while (t <= seg) {
      out.push([x0 + ((x1 - x0) * t) / seg, y0 + ((y1 - y0) * t) / seg]);
      t += len;
    }
    carry = seg - (t - len);
  }
  const last = path[path.length - 1];
  const tail = out[out.length - 1];
  if (Math.hypot(last[0] - tail[0], last[1] - tail[1]) > 0.3) out.push(last);
  return out;
}

function circlePath(cx: number, cy: number, r: number, n = 240, start = 0): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i <= n; i++) {
    const a = start + (i / n) * Math.PI * 2;
    out.push([cx + Math.cos(a) * r, cy + Math.sin(a) * r]);
  }
  return out;
}

/**
 * Satin column along a centre line: zigzag between the two rails, `spacing` mm between
 * consecutive penetrations on the same rail. `width(t)` gives the column width at arc position t.
 */
export function satin(center: Pt[], width: (t: number) => number, spacing = 0.4): Pt[] {
  // resample the centre line evenly
  const samples: { p: Pt; n: Pt; t: number }[] = [];
  const total = center.reduce((acc, p, i) => (i ? acc + Math.hypot(p[0] - center[i - 1][0], p[1] - center[i - 1][1]) : 0), 0);
  const step = spacing / 2;
  const count = Math.max(2, Math.floor(total / step));
  let seg = 1;
  let segStart = 0;
  for (let k = 0; k <= count; k++) {
    const t = (k / count) * total;
    while (seg < center.length - 1) {
      const l = Math.hypot(center[seg][0] - center[seg - 1][0], center[seg][1] - center[seg - 1][1]);
      if (segStart + l >= t) break;
      segStart += l;
      seg++;
    }
    const a = center[seg - 1];
    const b = center[seg];
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const u = Math.min(1, Math.max(0, (t - segStart) / l));
    const dx = (b[0] - a[0]) / l;
    const dy = (b[1] - a[1]) / l;
    samples.push({ p: [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u], n: [-dy, dx], t });
  }
  const out: Pt[] = [];
  samples.forEach((s, i) => {
    const side = i % 2 === 0 ? 1 : -1;
    const w = width(s.t / total) / 2;
    out.push([s.p[0] + s.n[0] * w * side, s.p[1] + s.n[1] * w * side]);
  });
  return out;
}

/**
 * Tatami fill of a convex shape given by `chord(o)` -> [start, end] along direction `angle`
 * for perpendicular offset o (or null outside). Rows `spacing` apart, stitch length `len`,
 * staggered by 1/3 stitch per row (brick pattern), boustrophedon.
 */
export function tatami(
  extent: [number, number],
  chord: (o: number) => [number, number] | null,
  angle: number,
  origin: Pt,
  spacing = 0.4,
  len = 3.5,
): Pt[] {
  const ux = Math.cos(angle);
  const uy = Math.sin(angle);
  const vx = -uy;
  const vy = ux;
  const out: Pt[] = [];
  let row = 0;
  for (let o = extent[0] + spacing / 2; o <= extent[1]; o += spacing, row++) {
    const c = chord(o);
    if (!c) continue;
    const [s0, s1] = c;
    const pos: number[] = [s0];
    const phase = ((row % 3) / 3) * len;
    for (let s = Math.ceil((s0 - phase) / len) * len + phase; s < s1; s += len) {
      if (s - pos[pos.length - 1] > len * 0.3 && s1 - s > len * 0.3) pos.push(s);
    }
    pos.push(s1);
    if (row % 2 === 1) pos.reverse();
    for (const s of pos) out.push([origin[0] + ux * s + vx * o, origin[1] + uy * s + vy * o]);
  }
  return out;
}

function circleFill(cx: number, cy: number, r: number, angle: number, spacing: number, len: number): Pt[] {
  return tatami([-r, r], (o) => (Math.abs(o) < r ? [-Math.sqrt(r * r - o * o), Math.sqrt(r * r - o * o)] : null), angle, [cx, cy], spacing, len);
}

function rectFill(x0: number, y0: number, x1: number, y1: number, angle: number, spacing: number, len: number): Pt[] {
  // Rotated-rows fill of an axis-aligned rect: compute chords by clipping each row line.
  const cx = (x0 + x1) / 2;
  const cy = (y0 + y1) / 2;
  const ux = Math.cos(angle);
  const uy = Math.sin(angle);
  const hw = (x1 - x0) / 2;
  const hh = (y1 - y0) / 2;
  const ext = Math.abs(-uy * hw) + Math.abs(ux * hh);
  return tatami(
    [-ext, ext],
    (o) => {
      // Points p = c + u s + v o, clip |px - cx| <= hw, |py - cy| <= hh
      const vx = -uy;
      const vy = ux;
      let lo = -Infinity;
      let hi = Infinity;
      const clip = (d: number, base: number, h: number): boolean => {
        if (Math.abs(d) < 1e-9) return Math.abs(base) <= h;
        const a = (-h - base) / d;
        const b = (h - base) / d;
        lo = Math.max(lo, Math.min(a, b));
        hi = Math.min(hi, Math.max(a, b));
        return true;
      };
      if (!clip(ux, vx * o, hw) || !clip(uy, vy * o, hh) || hi - lo < 0.2) return null;
      return [lo, hi];
    },
    angle,
    [cx, cy],
    spacing,
    len,
  );
}

function sCurve(x0: number, x1: number, y: number, amp: number, n = 200): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    out.push([x0 + (x1 - x0) * t, y + Math.sin(t * Math.PI * 2) * amp]);
  }
  return out;
}

/** The demo design: fills, satins, outlines, jumps and five colors. */
function demoObjects(): DemoObject[] {
  const objects: DemoObject[] = [];
  // 1. Tatami circle (blue) with underlay.
  const under = circleFill(-25, -5, 17.2, (35 + 90) * (Math.PI / 180), 2.0, 3);
  objects.push({ name: 'Blue tatami circle', color: '#2459c4', points: [...under, ...circleFill(-25, -5, 17.6, (35 * Math.PI) / 180, 0.4, 3.5)] });
  // 2. Running outline (navy), triple run.
  const ring = circlePath(-25, -5, 18.1, 240);
  const run = runningStitch(ring, 2.2);
  objects.push({ name: 'Navy outline', color: '#14213d', points: run });
  // 3. Satin ring (gold), centre-walk underlay first.
  const ringCenter = circlePath(25, -5, 14.5, 360, -Math.PI / 2);
  const ringUnder = runningStitch(ringCenter, 2.5);
  objects.push({ name: 'Gold satin ring', color: '#d9a21b', points: [...ringUnder, ...satin(ringCenter, () => 5.0, 0.38)] });
  // 4. Tatami rectangle (green) at -20 degrees.
  objects.push({ name: 'Green tatami block', color: '#2f8f4e', points: rectFill(-45, 22, -5, 40, (-20 * Math.PI) / 180, 0.42, 4.0) });
  // 5. White satin S-curve over the green block (tapered ends).
  objects.push({
    name: 'White satin S-curve',
    color: '#f4f1ea',
    points: satin(sCurve(-42, 42, 31, 6), (t) => 1.2 + 4.8 * Math.sin(Math.PI * t), 0.4),
  });
  // 6. Red satin column in two parts joined by an untrimmed jump (loose thread in the simulator).
  const red = sCurve(8, 45, 46, 2.5, 80);
  objects.push({ name: 'Red satin column A', color: '#c8102e', points: satin(red.slice(0, 36), () => 4.0, 0.36) });
  objects.push({ name: 'Red satin column B', color: '#c8102e', points: satin(red.slice(48), () => 4.0, 0.36), noTrim: true });
  return objects;
}

/** Encode objects in sequence; jumps + trims between objects, color change between colors. */
function encodeObjects(objects: DemoObject[], offset: Pt = [0, 0], cmds: Cmd[] = [], colors: string[] = []): { cmds: Cmd[]; colors: string[] } {
  let block = colors.length ? colors.length - 1 : 0;
  let first = cmds.length === 0;
  for (const obj of objects) {
    const pts = [...lock(obj.points, 'start'), ...obj.points, ...lock(obj.points, 'end')].map(([x, y]) => [x + offset[0], y + offset[1]] as Pt);
    if (!first) {
      const keepThread = obj.noTrim === true && colors[block] === obj.color;
      if (!keepThread) cmds.push({ x: cmds[cmds.length - 1].x, y: cmds[cmds.length - 1].y, kind: CMD_TRIM, block });
      if (colors[block] !== obj.color) {
        cmds.push({ x: cmds[cmds.length - 1].x, y: cmds[cmds.length - 1].y, kind: CMD_COLOR_CHANGE, block });
        block++;
      }
      // Jump in steps of at most 12 mm (like a real machine).
      const last = cmds[cmds.length - 1];
      const [tx, ty] = pts[0];
      const n = Math.max(1, Math.ceil(Math.hypot(tx - last.x, ty - last.y) / 12));
      for (let i = 1; i <= n; i++) cmds.push({ x: last.x + ((tx - last.x) * i) / n, y: last.y + ((ty - last.y) * i) / n, kind: CMD_JUMP, block });
    }
    if (colors.length <= block) colors.push(obj.color);
    for (const [x, y] of pts) cmds.push({ x, y, kind: CMD_STITCH, block });
    first = false;
  }
  return { cmds, colors };
}

export function buildDemoPattern(): DemoPattern {
  const objects = demoObjects();
  const { cmds, colors } = encodeObjects(objects);
  const last = cmds[cmds.length - 1];
  cmds.push({ x: last.x, y: last.y, kind: CMD_TRIM, block: last.block }, { x: last.x, y: last.y, kind: CMD_END, block: last.block });
  return {
    buffer: encodeStitchBuffer(cmds),
    colors,
    objects: objects.map((o) => ({ name: o.name, buffer: encodeStitchBuffer(encodeObjects([o]).cmds) })),
    stitches: cmds.filter((c) => c.kind === CMD_STITCH).length,
  };
}

/** Tile the demo design until it has at least `minStitches` stitches (performance test). */
export function buildStressPattern(minStitches = 300_000): DemoPattern {
  const objects = demoObjects();
  const per = encodeObjects(objects).cmds.filter((c) => c.kind === CMD_STITCH).length;
  const copies = Math.ceil(minStitches / per);
  const cols = Math.ceil(Math.sqrt(copies));
  let cmds: Cmd[] = [];
  let colors: string[] = [];
  for (let i = 0; i < copies; i++) {
    const offset: Pt = [(i % cols) * 100, Math.floor(i / cols) * 70];
    ({ cmds, colors } = encodeObjects(objects, offset, cmds, colors));
  }
  const last = cmds[cmds.length - 1];
  cmds.push({ x: last.x, y: last.y, kind: CMD_END, block: last.block });
  return { buffer: encodeStitchBuffer(cmds), colors, objects: [], stitches: cmds.filter((c) => c.kind === CMD_STITCH).length };
}
