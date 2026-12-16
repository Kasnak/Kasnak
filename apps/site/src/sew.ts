// Sews a design on a canvas, stitch by stitch, in the order the machine would.
import { readExp, type Stitches } from './exp';
import manifest from './sew.json';

export interface Design extends Stitches { colors: string[] }
interface Entry { n: number; d: number; x: number; y: number; w: number; h: number; c: string[] }

const entries = manifest as Record<string, Entry>;
const files = import.meta.glob<string>('./sew/*.exp', { query: '?url', import: 'default', eager: true });
const loaded = new Map<string, Promise<Design>>();

export const THREAD = { satin: '#e4572e', nar: '#b8243a', deep: '#8a1a2e', gold: '#d3a23a', teal: '#0b6b74', sea: '#2a8f92', indigo: '#23407a', sky: '#4a6fb0', wood: '#b07a45' };
const { nar, deep, gold, teal, sea, indigo, sky, wood } = THREAD;
/** Thread swaps for the flowers that are sewn again and again. */
const WAYS: Record<string, string>[] = [{}, { [nar]: indigo, [deep]: indigo, [indigo]: nar, [sky]: deep }, { [nar]: gold, [gold]: nar, [indigo]: sea, [sky]: teal, [deep]: wood }];

export const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
/** Needle drops, the number the app and the machine show. */
export const stitchesOf = (name: string): number => entries[name].d;

function load(name: string): Promise<Design> {
  let p = loaded.get(name);
  if (!p) {
    p = fetch(files[`./sew/${name}.exp`])
      .then((r) => { if (!r.ok) throw new Error(`${name}: ${r.status}`); return r.arrayBuffer(); })
      .then((b) => ({ ...readExp(new Uint8Array(b)), colors: entries[name].c }));
    loaded.set(name, p);
  }
  return p;
}

// five brightness steps per thread: the light catches a stitch differently as it turns
const tones = new Map<string, [string, string][]>();
function tone(hex: string): [string, string][] {
  let t = tones.get(hex);
  if (!t) {
    const v = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    const mix = (a: number) => `rgb(${v.map((x) => Math.round(a < 0 ? x * (1 + a) : x + (255 - x) * a)).join()})`;
    t = [-0.1, -0.04, 0.03, 0.09, 0.16].map((k) => [mix(k), mix(k + 0.3)]);
    tones.set(hex, t);
  }
  return t;
}
const isPale = (hex: string) => parseInt(hex.slice(1, 3), 16) > 244;

const PAD = 2; // mm around the design

export class Sewer {
  static all: Sewer[] = [];
  design: Design | null = null;
  way: number;
  onstitch?: (i: number, color: string) => void;
  private i = 0;
  private k = 0;
  private acc = 0;
  private hold = 0;
  private doneAt = 0;
  private trimmed = -1;
  private near = false;
  private live = false;
  private tint: string | null = null;
  private box: { x: number; y: number; w: number; h: number };
  private g!: CanvasRenderingContext2D;
  private canvas = document.createElement('canvas');
  private needle = document.createElement('i');

  constructor(readonly el: HTMLElement) {
    this.way = +(el.dataset.way ?? 0);
    this.box = entries[el.dataset.sew!];
    this.needle.className = 'needle';
    el.append(this.canvas, this.needle);
    this.resize();
    Sewer.all.push(this);
    // load a little before it scrolls into view, sew only while it is in view
    new IntersectionObserver(([e]) => { if (e.isIntersecting && !this.near) { this.near = true; void this.show(this.el.dataset.sew!); } }, { rootMargin: '500px' }).observe(el);
    new IntersectionObserver(([e]) => { this.live = e.isIntersecting; }).observe(el);
  }

  get count(): number { return this.design ? this.design.st.length / 5 : 0; }

  /** Sew a stored design from its start point. */
  async show(name: string): Promise<void> {
    this.el.dataset.sew = name;
    const d = await load(name);
    if (this.el.dataset.sew === name) this.set(d, +(this.el.dataset.start ?? 0));
  }

  /** Sew any design, e.g. one the engine has just made. */
  set(design: Design, start = 0): void {
    this.near = true;
    this.design = design;
    this.box = { x: design.x0, y: design.y0, w: design.w, h: design.h };
    this.i = 0; this.acc = 0; this.doneAt = 0; this.trimmed = -1; this.k = 0;
    this.el.classList.remove('unpick');
    this.resize();
    this.draw(still ? this.count : Math.floor(this.count * start));
    this.report();
  }

  /** One thread for the whole design; keeps what is already sewn. */
  paint(color: string): void { this.tint = color; this.k = 0; this.resize(); this.report(); }

  color(block: number): string {
    const c = this.tint ?? this.design!.colors[block];
    return WAYS[this.way][c] ?? c;
  }

  resize(): void {
    const { box: b, el } = this, s = el.dataset, parent = el.parentElement!;
    let k = +(s.scale ?? 4);
    if (s.fit === 'hoop') k = (parent.clientWidth * 0.873) / 112;
    if (s.fit === 'icon') k = parent.clientWidth / 96;
    if (s.fit === 'width') k = Math.min(+(s.max ?? 9), Math.max(+(s.min ?? 3), parent.clientWidth / (b.w + PAD)));
    if (s.fit === 'box') k = Math.min((parent.clientWidth - 24) / (b.w + 2 * PAD), (parent.clientHeight - 24) / (b.h + 2 * PAD), 7);
    if (k === this.k || k <= 0) return;
    this.k = k;
    const dpr = Math.min(devicePixelRatio || 1, 2), w = (b.w + 2 * PAD) * k, h = (b.h + 2 * PAD) * k;
    el.style.width = `${w}px`; el.style.height = `${h}px`;
    // the icon keeps its own centre: the hoop, not the bounding box
    if (s.fit === 'icon') el.style.transform = `translate(-50%,-50%) translate(${(b.x + b.w / 2) * k}px,${(b.y + b.h / 2) * k}px)`;
    this.canvas.width = Math.ceil(w * dpr); this.canvas.height = Math.ceil(h * dpr);
    this.g = this.canvas.getContext('2d')!;
    this.g.scale(dpr, dpr); this.g.lineCap = 'round';
    const upto = this.i; this.i = 0;
    if (this.design) this.draw(upto);
  }

  tick(dt: number, now: number): void {
    if (!this.live || !this.design) return;
    if (this.hold > 0) { this.hold -= dt; return; }
    const { el, design: d } = this, loop = el.dataset.loop;
    if (this.i >= this.count) {
      el.classList.remove('sewing');
      if (loop === undefined) return;
      if (!this.doneAt) this.doneAt = now;
      else if (now - this.doneAt > 20000) {
        if (!el.classList.contains('unpick')) { el.classList.add('unpick'); this.hold = 1.4; return; }
        this.g.clearRect(0, 0, 1e5, 1e5); el.classList.remove('unpick');
        this.i = 0; this.trimmed = -1; this.doneAt = 0; this.hold = 0.6;
        if (loop !== 'same') this.way = (this.way + 1) % WAYS.length;
      }
      return;
    }
    const rate = +(el.dataset.rate ?? Math.max(60, this.count / 50));
    this.acc += dt * rate;
    const n = Math.floor(this.acc);
    if (!n) return;
    this.acc -= n;
    if (this.draw(Math.min(this.count, this.i + n), true)) this.hold = Math.min(0.3, 60 / rate); // a short stop at each thread cut
    const j = Math.max(0, this.i - 1) * 5;
    el.classList.add('sewing');
    this.needle.style.transform = `translate(${(d.st[j + 2] / 10 - d.x0 + PAD) * this.k}px,${(d.st[j + 3] / 10 - d.y0 + PAD) * this.k}px)`;
    this.needle.style.color = this.color(d.st[j + 4]);
    this.report();
  }

  private report(): void {
    if (this.onstitch && this.design && this.i) this.onstitch(this.i, this.color(this.design.st[(this.i - 1) * 5 + 4]));
  }

  /** Draws up to stitch `n`; with `stopAtTrim` it stops at a thread cut and returns true. */
  private draw(n: number, stopAtTrim = false): boolean {
    const { g } = this, { st, colors, x0, y0 } = this.design!;
    const k = this.k / 10, ox = (PAD - x0) * this.k, oy = (PAD - y0) * this.k, w = Math.max(1.15, 0.42 * this.k);
    const line = (a: number, b: number, c: number, d: number, style: string, width: number) => {
      g.strokeStyle = style; g.lineWidth = width; g.beginPath(); g.moveTo(a, b); g.lineTo(c, d); g.stroke();
    };
    for (; this.i < n; this.i++) {
      const j = this.i * 5;
      if (stopAtTrim && this.i && this.trimmed !== this.i && (st[j] !== st[j - 3] || st[j + 1] !== st[j - 2])) { this.trimmed = this.i; return true; }
      const a = ox + st[j] * k, b = oy + st[j + 1] * k, c = ox + st[j + 2] * k, d = oy + st[j + 3] * k, dx = c - a, dy = d - b;
      const t = tone(this.color(st[j + 4]))[Math.round(2 + 2 * Math.sin(2 * Math.atan2(dy, dx) + 0.6))];
      line(a + w * 0.3, b + w * 0.5, c + w * 0.3, d + w * 0.5, isPale(colors[st[j + 4]] ?? '#000000') ? 'rgba(0,0,0,.05)' : 'rgba(0,0,0,.15)', w);
      line(a, b, c, d, t[0], w);
      line(a + dx * 0.2 - w * 0.12, b + dy * 0.2 - w * 0.16, a + dx * 0.78 - w * 0.12, b + dy * 0.78 - w * 0.16, t[1], w * 0.36);
    }
    return false;
  }
}

let running = !still;
export const isRunning = (): boolean => running;
export const setRunning = (v: boolean): void => { running = v; };

export function startSewing(): void {
  document.querySelectorAll<HTMLElement>('.sew').forEach((el) => new Sewer(el));
  let timer = 0;
  addEventListener('resize', () => { clearTimeout(timer); timer = window.setTimeout(() => Sewer.all.forEach((s) => s.resize()), 150); });
  if (still) return;
  let last = performance.now();
  const frame = (now: number) => {
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (running) for (const s of Sewer.all) s.tick(dt, now);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}
