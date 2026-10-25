// Stored ui-elements data (host settings): my elements, key assignments, monogram styles. Every
// value read from settings or a library backup goes through a sanitiser (hostile / damaged data is
// dropped, sizes are bounded).

import type { FontRef, Group, KObject, Thread } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { MONOGRAM_LAYOUTS } from '@kasnak/elements';
import {
  ELEMENTS_SETTINGS,
  KEY_SLOTS,
  MAX_ELEMENT_CHARS,
  MAX_MY_ELEMENTS,
  MAX_STYLES,
  elementsStore,
  type KeySlot,
  type MonogramStyle,
  type UserElement,
} from './state';

type Json = Record<string, unknown>;
const isObject = (v: unknown): v is Json => !!v && typeof v === 'object' && !Array.isArray(v);
const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

export function sanitizeThread(v: unknown): Thread | null {
  if (!isObject(v) || typeof v.color !== 'string' || !/^#[0-9a-fA-F]{6}$/.test(v.color)) return null;
  const t: Thread = { color: v.color.toLowerCase(), name: typeof v.name === 'string' ? v.name.slice(0, 80) : v.color };
  if (typeof v.brand === 'string' && v.brand) t.brand = v.brand.slice(0, 60);
  if (typeof v.code === 'string' && v.code) t.code = v.code.slice(0, 40);
  return t;
}

function sanitizeObject(v: unknown, threads: number): KObject | null {
  if (!isObject(v) || typeof v.id !== 'string' || !finite(v.thread) || v.thread < 0 || v.thread >= threads) return null;
  if (!isObject(v.shape) || typeof v.shape.type !== 'string' || !isObject(v.stitch) || typeof v.stitch.type !== 'string') return null;
  if (!['path', 'column', 'points', 'text', 'stitches'].includes(v.shape.type)) return null;
  return v as unknown as KObject;
}

function sanitizeGroups(v: unknown, ids: Set<string>): Group[] {
  if (!Array.isArray(v)) return [];
  const seen = new Set<string>();
  const used = new Set<string>();
  const out: Group[] = [];
  for (const g of v.slice(0, 2000)) {
    if (!isObject(g) || typeof g.id !== 'string' || seen.has(g.id) || !Array.isArray(g.members)) continue;
    seen.add(g.id);
    const members = g.members.filter((m): m is string => typeof m === 'string' && ids.has(m) && !used.has(m) && (used.add(m), true));
    out.push({ id: g.id, name: typeof g.name === 'string' ? g.name.slice(0, 80) : '', parent: typeof g.parent === 'string' ? g.parent : null, members });
  }
  for (const g of out) if (g.parent && (!seen.has(g.parent) || g.parent === g.id)) g.parent = null;
  return out;
}

export function sanitizeUserElement(v: unknown): UserElement | null {
  if (!isObject(v) || typeof v.id !== 'string' || !/^my\.[\w-]{1,64}$/.test(v.id)) return null;
  if (!Array.isArray(v.threads) || !Array.isArray(v.objects) || !v.objects.length) return null;
  let size = 0;
  try {
    size = JSON.stringify(v).length;
  } catch {
    return null;
  }
  if (size > MAX_ELEMENT_CHARS) return null;
  const threads = v.threads.map(sanitizeThread);
  if (threads.some((t) => !t) || threads.length > 256) return null;
  const objects = v.objects.map((o) => sanitizeObject(o, threads.length));
  if (objects.some((o) => !o)) return null;
  const objs = objects as KObject[];
  const ids = new Set(objs.map((o) => o.id));
  if (ids.size !== objs.length) return null;
  const sz = isObject(v.size) && finite(v.size.width) && finite(v.size.height) ? { width: Math.max(0, v.size.width), height: Math.max(0, v.size.height) } : { width: 0, height: 0 };
  const name = typeof v.name === 'string' ? v.name.trim().slice(0, 80) : '';
  return {
    id: v.id,
    name: name || 'Element',
    tags: Array.isArray(v.tags) ? v.tags.filter((t): t is string => typeof t === 'string').map((t) => t.toLocaleLowerCase().slice(0, 40)).slice(0, 30) : [],
    created: typeof v.created === 'string' && v.created.length <= 40 ? v.created : new Date(0).toISOString(),
    threads: threads as Thread[],
    objects: objs,
    groups: sanitizeGroups(v.groups, ids),
    size: sz,
  };
}

export function sanitizeUserElements(v: unknown): UserElement[] {
  if (!Array.isArray(v)) return [];
  const seen = new Set<string>();
  const out: UserElement[] = [];
  for (const x of v) {
    const e = sanitizeUserElement(x);
    if (e && !seen.has(e.id)) {
      seen.add(e.id);
      out.push(e);
    }
  }
  return out.slice(0, MAX_MY_ELEMENTS);
}

export function sanitizeKeys(v: unknown): Partial<Record<KeySlot, string>> {
  const out: Partial<Record<KeySlot, string>> = {};
  if (!isObject(v)) return out;
  for (const slot of KEY_SLOTS) {
    const id = v[slot];
    if (typeof id === 'string' && /^(kasnak|my)\.[\w.-]{1,80}$/.test(id)) out[slot] = id;
  }
  return out;
}

function sanitizeFont(v: unknown): FontRef | null {
  if (!isObject(v)) return null;
  if (v.source === 'builtin' && typeof v.name === 'string') return { source: 'builtin', name: v.name.slice(0, 80) };
  if (v.source === 'system' && typeof v.family === 'string') return { source: 'system', family: v.family.slice(0, 80), bold: v.bold === true, italic: v.italic === true };
  if (v.source === 'embedded' && typeof v.asset === 'string') return { source: 'embedded', asset: v.asset.slice(0, 120) };
  return null;
}

export function sanitizeStyle(v: unknown): MonogramStyle | null {
  if (!isObject(v) || typeof v.id !== 'string' || !/^[\w-]{1,64}$/.test(v.id)) return null;
  const layout = MONOGRAM_LAYOUTS.find((l) => l.id === v.layout);
  const font = sanitizeFont(v.font);
  if (!layout || !font || !isObject(v.colours)) return null;
  const c = v.colours;
  const letters = sanitizeThread(c.letters);
  const accent = sanitizeThread(c.accent);
  const frame = sanitizeThread(c.frame);
  if (!letters || !accent || !frame) return null;
  const name = typeof v.name === 'string' ? v.name.trim().slice(0, 60) : '';
  return {
    id: v.id,
    name: name || layout.name.en,
    layout: layout.id,
    font,
    sideFont: sanitizeFont(v.sideFont),
    height: finite(v.height) ? Math.min(200, Math.max(4, v.height)) : 30,
    ornament: typeof v.ornament === 'string' && /^kasnak\.[\w.-]+$/.test(v.ornament) ? v.ornament : null,
    frame: typeof v.frame === 'string' && /^[a-z-]{1,40}$/.test(v.frame) ? v.frame : null,
    frameMargin: finite(v.frameMargin) ? Math.min(30, Math.max(0, v.frameMargin)) : null,
    frameStitch: v.frameStitch === 'bean' || v.frameStitch === 'run' ? v.frameStitch : 'satin',
    colours: { letters, accent, ornament: sanitizeThread(c.ornament), frame },
  };
}

export function sanitizeStyles(v: unknown): MonogramStyle[] {
  if (!Array.isArray(v)) return [];
  const seen = new Set<string>();
  const out: MonogramStyle[] = [];
  for (const x of v) {
    const s = sanitizeStyle(x);
    if (s && !seen.has(s.id)) {
      seen.add(s.id);
      out.push(s);
    }
  }
  return out.slice(0, MAX_STYLES);
}

export function sanitizePanelPrefs(v: unknown): { mono: boolean; category: string } {
  const o = isObject(v) ? v : {};
  return { mono: o.mono === true, category: typeof o.category === 'string' ? o.category : 'all' };
}

// ----- load / save ------------------------------------------------------------------------------------

async function load(c: Controller, key: string): Promise<unknown> {
  try {
    return (await c.root.host.loadSetting<unknown>(key)) ?? null;
  } catch {
    return null;
  }
}

function save(c: Controller, key: string, value: unknown): void {
  void c.root.host.saveSetting(key, value).catch(() => undefined);
}

export async function loadElementsPrefs(c: Controller): Promise<void> {
  const [mine, keys, styles, prefs] = await Promise.all([
    load(c, ELEMENTS_SETTINGS.mine),
    load(c, ELEMENTS_SETTINGS.keys),
    load(c, ELEMENTS_SETTINGS.styles),
    load(c, ELEMENTS_SETTINGS.prefs),
  ]);
  const p = sanitizePanelPrefs(prefs);
  const cats = ['all', 'ornaments', 'nature', 'symbols', 'frames', 'monograms', 'mine'];
  elementsStore(c).setState({
    loaded: true,
    mine: sanitizeUserElements(mine),
    keys: sanitizeKeys(keys),
    styles: sanitizeStyles(styles),
    mono: p.mono,
    category: (cats.includes(p.category) ? p.category : 'all') as never,
  });
}

export function setMine(c: Controller, list: UserElement[]): void {
  const next = sanitizeUserElements(list);
  elementsStore(c).setState({ mine: next });
  save(c, ELEMENTS_SETTINGS.mine, next);
}

export function setKeys(c: Controller, keys: Partial<Record<KeySlot, string>>): void {
  const next = sanitizeKeys(keys);
  elementsStore(c).setState({ keys: next });
  save(c, ELEMENTS_SETTINGS.keys, next);
}

export function setStyles(c: Controller, list: MonogramStyle[]): void {
  const next = sanitizeStyles(list);
  elementsStore(c).setState({ styles: next });
  save(c, ELEMENTS_SETTINGS.styles, next);
}

export function setPanelPrefs(c: Controller, patch: { mono?: boolean; category?: string }): void {
  const st = elementsStore(c);
  const s = st.getState();
  const next = { mono: patch.mono ?? s.mono, category: (patch.category ?? s.category) as never };
  st.setState(next);
  save(c, ELEMENTS_SETTINGS.prefs, next);
}
