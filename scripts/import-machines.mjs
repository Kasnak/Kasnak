#!/usr/bin/env node
// Builds Kasnak's built-in machine list (MA-01), crates/kasnak-core/data/machines.json, which the
// engine embeds with include_str!, and the custom-hoop presets of the UI,
// packages/ui/src/machines/hoopPresets.json, from the researched lists of makers' public specs:
//
//   node scripts/import-machines.mjs <machines.json> [--hoops <hoops.json>] [--out <file>]
//                                    [--presets <file>] [--strict]
//
// Machines (a JSON array, or { machines: [...] }): { brand, model, id, class, years, formats,
// needles, heads, trimmer, max_stitch_mm, min_stitch_mm, speed_spm, field_mm,
// hoops: [{ name, width, height, shape, included, note }], cap, notes, sources, confidence }.
// Hoops: [{ brand, system, name, width, height, shape, fits, notes, sources }].
//
// - The original built-in profiles (PINNED_IDS) stay first, in order, exactly as they are in the
//   output file, so existing designs open with the same machine and hoop and sew the same (D-45).
//   A research entry for one of them (same id once dots are hyphens, or same brand and model)
//   only adds the optional facts it lacks, marks its hoops included / optional, and adds hoops it
//   does not have yet after its own hoops (legacy hoops stay last). Their sizes are not touched.
// - Every other entry is validated: a known class, numbers in range, unique ids, a sewing field
//   or hoops. Formats Kasnak cannot write are left out; with no format named, the brand's usual
//   one is assumed (commercial / industrial: DST; Brother, Baby Lock, Singer: PES; Pfaff,
//   Husqvarna Viking: VP3; Janome, Elna: JEF; Bernina, bernette: EXP) and the notes say so.
// - Hoops are landscape (width ≥ height; the UI turns a hoop), clipped to the machine's sewing
//   field (multi-position hoops, nominal frame sizes: the size is what the machine can sew), and
//   ordered: comes with the machine, unknown, sold separately.
// - Stitch limits are Kasnak's own quality values, as for the original profiles: longest stitch
//   7 mm (less if the maker says so), shortest 0.3 mm (more if the maker says so), trims 2 mm,
//   frame moves by format. A machine without a thread trimmer gets no trims in its files.
// - Bad hoops are dropped and bad entries skipped with a message; --strict exits with status 1
//   instead of writing anything. Research notes are not copied (they are for the researchers);
//   the profile notes say what was assumed, clipped or not confirmed.

import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const PINNED_IDS = ['generic-vp3', 'pfaff-creative-1.5', 'pfaff-creative-icon-2', 'generic-dst', 'generic-pes', 'generic-jef', 'generic-exp'];
export const CLASSES = ['home', 'home-multi', 'commercial', 'industrial'];
/** Formats Kasnak writes (kasnak-formats `Format::can_write`). */
export const WRITABLE = ['vp3', 'dst', 'pes', 'jef', 'exp', 'tap'];
export const HOOP_MM = [20, 1500];
const NEEDLES = [1, 24];
const HEADS = [1, 100];
const SPEED = [100, 3000];
/** Longest frame move by preferred format (mm), as the original generic profiles. */
const MAX_JUMP = { vp3: 60, dst: 12.1, tap: 12.1 };
/** The usual format of a brand, assumed when no source names one (home and home multi-needle). */
const BRAND_FORMAT = { brother: 'pes', 'baby lock': 'pes', singer: 'pes', pfaff: 'vp3', 'husqvarna viking': 'vp3', janome: 'jef', elna: 'jef', bernina: 'exp', bernette: 'exp' };
const OPTIONAL_KEYS = ['class', 'heads', 'speed', 'cap', 'sources', 'unverified'];
const DEFAULT_OUT = fileURLToPath(new URL('../crates/kasnak-core/data/machines.json', import.meta.url));
const DEFAULT_PRESETS = fileURLToPath(new URL('../packages/ui/src/machines/hoopPresets.json', import.meta.url));

const str = (v) => (typeof v === 'string' ? v.trim() : '');
const num = (v) => (typeof v === 'number' && Number.isFinite(v) ? v : typeof v === 'string' && v.trim() && Number.isFinite(Number(v)) ? Number(v) : null);
const inRange = (v, [lo, hi]) => v !== null && v >= lo && v <= hi;
const list = (v) => (Array.isArray(v) ? v : v === undefined || v === null || v === '' ? [] : [v]);
const r2 = (v) => Math.round(v * 100) / 100;
const landscape = (w, h) => [Math.max(w, h), Math.min(w, h)];
export const slug = (s) =>
  String(s)
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9.]+/g, '-')
    .replace(/^-+|-+$/g, '');
const sameName = (a, b) => slug(`${a.brand} ${a.model}`) === slug(`${b.brand} ${b.model}`);
const sameId = (pinnedId, researchId) => !!researchId && pinnedId.replace(/\./g, '-') === slug(researchId).replace(/\./g, '-');

/** `field_mm` as landscape [width, height]: [w, h], { width, height }, { w, h } or "w x h"; null = none, undefined = unusable. */
function field(v) {
  if (v === undefined || v === null || v === '') return null;
  let wh = null;
  if (Array.isArray(v)) wh = [num(v[0]), num(v[1])];
  else if (typeof v === 'object') wh = [num(v.width ?? v.w), num(v.height ?? v.h)];
  else {
    const m = /^\s*([\d.]+)\s*[x×*]\s*([\d.]+)/i.exec(String(v));
    if (m) wh = [Number(m[1]), Number(m[2])];
  }
  return wh && wh.every((x) => inRange(x, HOOP_MM)) ? landscape(...wh) : undefined;
}

const isOval = (v) => /oval|round|circ|ellip/i.test(str(v));
/** Order of a hoop: comes with the machine, unknown, sold separately. */
const rank = (h) => (h.included === true ? 0 : h.included === false ? 2 : 1);
const sameSize = (a, b) => {
  const [aw, ah] = landscape(a.width, a.height);
  const [bw, bh] = landscape(b.width, b.height);
  return Math.abs(aw - bw) < 0.5 && Math.abs(ah - bh) < 0.5 && (a.shape ?? 'rect') === (b.shape ?? 'rect');
};

/** Hoops of a research entry: landscape, clipped to the field, unique ids, ordered by `rank`. */
function hoops(entry, fieldWh, taken = []) {
  const out = [];
  const problems = [];
  let clipped = 0;
  const ids = new Set(taken);
  for (const h of list(entry.hoops)) {
    const w = num(h?.width);
    const hh = num(h?.height);
    const name = str(h?.name);
    if (!inRange(w, HOOP_MM) || !inRange(hh, HOOP_MM)) {
      problems.push(`hoop "${name || '?'}": size ${h?.width} × ${h?.height} mm is outside ${HOOP_MM.join('–')} mm`);
      continue;
    }
    let [W, H] = landscape(w, hh);
    if (fieldWh && (W > fieldWh[0] || H > fieldWh[1])) {
      [W, H] = [Math.min(W, fieldWh[0]), Math.min(H, fieldWh[1])];
      clipped++;
    }
    const base = slug(name) || `${r2(W)}x${r2(H)}`;
    let id = base;
    for (let i = 2; ids.has(id); i++) id = `${base}-${i}`;
    ids.add(id);
    const hoop = { id, name: name || `${r2(W)} × ${r2(H)} mm`, width: r2(W), height: r2(H) };
    if (isOval(h?.shape)) hoop.shape = 'oval';
    if (typeof h?.included === 'boolean') hoop.included = h.included;
    out.push(hoop);
  }
  return { hoops: out.sort((a, b) => rank(a) - rank(b)), problems, clipped };
}

/** The optional facts a research entry adds to any machine (pinned ones included). */
function extras(e) {
  const x = {};
  const cls = str(e.class).toLowerCase();
  if (CLASSES.includes(cls)) x.class = cls;
  const heads = num(e.heads);
  if (inRange(heads, HEADS) && heads > 1) x.heads = Math.round(heads);
  const speed = num(e.speed_spm);
  if (inRange(speed, SPEED)) x.speed = Math.round(speed);
  if (e.cap === true) x.cap = true;
  const sources = list(e.sources).map(str).filter(Boolean);
  if (sources.length) x.sources = [...new Set(sources)];
  if (str(e.confidence).toLowerCase() === 'low') x.unverified = true;
  return x;
}

/**
 * A machine profile (the serde JSON of kasnak-core `MachineProfile`) from a research entry.
 * `errors` non-empty = the entry is skipped; `warnings` = parts that were left out.
 */
export function fromResearch(e) {
  const errors = [];
  const warnings = [];
  const brand = str(e?.brand);
  const model = str(e?.model);
  if (!brand || !model) return { errors: ['brand and model are required'], warnings };
  const id = slug(str(e.id) || `${brand}-${model}`);
  if (!id) errors.push('no usable id');
  const cls = str(e.class).toLowerCase();
  if (!CLASSES.includes(cls)) errors.push(`class "${e.class ?? ''}" is not one of ${CLASSES.join(', ')}`);
  const needles = num(e.needles);
  if (!inRange(needles, NEEDLES) || !Number.isInteger(needles)) errors.push(`needles ${e.needles} is not a whole number in ${NEEDLES.join('–')}`);
  const named = list(e.formats).map((f) => str(f).toLowerCase().replace(/^\./, ''));
  let formats = [...new Set(named.filter((f) => WRITABLE.includes(f)))];
  let assumed = null;
  if (!named.length) {
    assumed = cls === 'commercial' || cls === 'industrial' ? 'dst' : (BRAND_FORMAT[brand.toLowerCase()] ?? (needles > 1 ? 'dst' : null));
    formats = assumed ? [assumed] : [];
  }
  if (!formats.length) errors.push(named.length ? `no format Kasnak writes (${named.join(', ')})` : 'no format named and none to assume for the brand');
  for (const [k, range] of [['heads', HEADS], ['speed_spm', SPEED], ['max_stitch_mm', [1, 50]], ['min_stitch_mm', [0, 2]]]) {
    if (e[k] !== undefined && e[k] !== null && !inRange(num(e[k]), range)) errors.push(`${k} ${e[k]} is outside ${range.join('–')}`);
  }
  const fieldWh = field(e.field_mm);
  if (fieldWh === undefined) errors.push(`field_mm ${JSON.stringify(e.field_mm)} is not a size in ${HOOP_MM.join('–')} mm`);
  const h = hoops(e, fieldWh ?? null);
  warnings.push(...h.problems);
  if (!h.hoops.length && fieldWh) h.hoops.push({ id: `${r2(fieldWh[0])}x${r2(fieldWh[1])}`, name: `Sewing field ${r2(fieldWh[0])} × ${r2(fieldWh[1])} mm`, width: r2(fieldWh[0]), height: r2(fieldWh[1]) });
  if (!h.hoops.length) errors.push('no usable hoop and no sewing field');
  if (errors.length) return { errors, warnings };

  const maxStitch = Math.min(7, num(e.max_stitch_mm) ?? 7);
  const minStitch = Math.min(maxStitch / 4, Math.max(0.3, num(e.min_stitch_mm) ?? 0));
  const trimmer = e.trimmer !== false; // unknown = has one, like the generic profiles
  const x = extras(e);
  const notes = [
    assumed ? `File format assumed (${assumed.toUpperCase()}): the maker's pages name none.` : '',
    h.clipped ? 'Hoops larger than the sewing field are listed with the area the machine can sew.' : '',
    x.unverified ? 'Specifications not confirmed; check your machine manual.' : '',
  ].filter(Boolean).join(' ');
  return {
    errors,
    warnings,
    machine: {
      id,
      brand,
      model,
      formats,
      needles,
      trimmer,
      color_change: needles > 1 ? 'needle_change' : 'stop',
      trim_mode: !trimmer ? { type: 'none' } : formats[0] === 'dst' ? { type: 'jumps', count: 3 } : { type: 'command' },
      max_stitch: r2(maxStitch),
      min_stitch: r2(minStitch),
      max_jump: MAX_JUMP[formats[0]] ?? 12.7,
      trim_threshold: 2,
      hoops: h.hoops,
      notes,
      ...x,
    },
  };
}

/** Problems of a finished profile (the checks the engine tests repeat on the embedded file). */
export function validate(m) {
  const p = [];
  if (!m.id || !m.brand || !m.model) p.push('id, brand and model are required');
  if (!m.formats?.length || m.formats.some((f) => !WRITABLE.includes(f))) p.push(`formats ${m.formats} must be ones Kasnak writes`);
  if (!inRange(m.needles, NEEDLES)) p.push(`needles ${m.needles}`);
  if (!inRange(m.max_stitch, [1, 50]) || !inRange(m.min_stitch, [0, m.max_stitch / 4])) p.push('stitch limits');
  if (!m.hoops?.length) p.push('no hoop');
  const ids = new Set();
  for (const h of m.hoops ?? []) {
    if (!inRange(h.width, HOOP_MM) || !inRange(h.height, HOOP_MM)) p.push(`hoop ${h.id} size`);
    if (ids.has(h.id)) p.push(`hoop id ${h.id} twice`);
    ids.add(h.id);
  }
  if (m.class !== undefined && !CLASSES.includes(m.class)) p.push(`class ${m.class}`);
  return p;
}

const byClassBrandModel = (a, b) =>
  CLASSES.indexOf(a.class) - CLASSES.indexOf(b.class) ||
  a.brand.localeCompare(b.brand, 'en', { sensitivity: 'base' }) ||
  a.model.localeCompare(b.model, 'en', { numeric: true, sensitivity: 'base' });

/** D-45: a research entry for an original profile adds facts and hoops, never changes what it has. */
function mergePinned(pin, entry, warnings, label) {
  for (const [k, v] of Object.entries(extras(entry))) if (OPTIONAL_KEYS.includes(k) && pin[k] === undefined) pin[k] = v;
  const own = pin.hoops.map((h) => ({ ...h }));
  const h = hoops(entry, field(entry.field_mm) ?? null, own.map((x) => x.id));
  warnings.push(...h.problems.map((p) => `${label}: ${p}`));
  const added = [];
  for (const x of h.hoops) {
    const match = own.find((y) => sameSize(x, y));
    if (!match) added.push(x);
    else if (match.included === undefined && x.included !== undefined) match.included = x.included;
  }
  pin.hoops = [...own.filter((y) => !y.legacy), ...added, ...own.filter((y) => y.legacy)];
}

/**
 * The built-in list: the pinned profiles of `current` (the output file as it is), first and
 * unchanged but for added facts and hoops, then the valid research entries sorted by class,
 * brand and model. Returns `{ machines, skipped: [{ entry, errors }], warnings }`.
 */
export function buildList(current, research) {
  const pinned = PINNED_IDS.map((id) => current.find((m) => m.id === id));
  const missing = PINNED_IDS.filter((_, i) => !pinned[i]);
  if (missing.length) throw new Error(`the current list lacks the original profiles ${missing.join(', ')}; restore ${DEFAULT_OUT} from git`);
  const out = pinned.map((m) => structuredClone(m));
  const skipped = [];
  const warnings = [];
  const added = [];
  for (const entry of research) {
    const label = `${str(entry?.brand)} ${str(entry?.model)}`.trim() || JSON.stringify(entry).slice(0, 60);
    const pin = out.find((p) => sameId(p.id, str(entry?.id)) || sameName(p, entry ?? {}));
    if (pin) {
      mergePinned(pin, entry, warnings, label);
      continue;
    }
    const r = fromResearch(entry ?? {});
    warnings.push(...r.warnings.map((p) => `${label}: ${p}`));
    if (!r.errors.length && [...out, ...added].some((m) => m.id === r.machine.id)) r.errors.push(`id ${r.machine.id} is used twice`);
    if (!r.errors.length && added.some((m) => sameName(m, r.machine))) r.errors.push('the same brand and model twice');
    if (r.errors.length) skipped.push({ entry: label, errors: r.errors });
    else added.push(r.machine);
  }
  const machines = [...out, ...added.sort(byClassBrandModel)];
  for (const m of machines) {
    const p = validate(m);
    if (p.length) throw new Error(`${m.id}: ${p.join('; ')}`);
  }
  return { machines, skipped, warnings };
}

/** Custom-hoop presets by system: landscape, in range, without repeats. */
export function presetsFrom(research) {
  const out = [];
  const seen = new Set();
  for (const h of research) {
    const w = num(h?.width);
    const hh = num(h?.height);
    const system = str(h?.system) || str(h?.brand);
    const name = str(h?.name);
    if (!system || !name || !inRange(w, HOOP_MM) || !inRange(hh, HOOP_MM)) continue;
    const [W, H] = landscape(w, hh);
    const key = `${system}|${name}|${W}|${H}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const p = { system, brand: str(h.brand) || system, name, width: r2(W), height: r2(H) };
    if (isOval(h.shape)) p.shape = 'oval';
    out.push(p);
  }
  return out.sort((a, b) => a.system.localeCompare(b.system, 'en', { sensitivity: 'base' }));
}

/** JSON with small objects and arrays (hoops, presets) on one line each. */
export function formatMachines(machines) {
  let s = JSON.stringify(machines, null, 2);
  for (;;) {
    const next = s.replace(/([[{])\n\s+([^[\]{}]*?)\n\s*([\]}])/g, (_, a, body, b) => `${a}${body.replace(/\n\s+/g, ' ')}${b}`);
    if (next === s) break;
    s = next;
  }
  return `${s}\n`;
}

function readList(path) {
  const v = JSON.parse(readFileSync(path, 'utf8').replace(/^﻿/, ''));
  const items = Array.isArray(v) ? v : (v?.machines ?? v?.hoops);
  if (!Array.isArray(items)) throw new Error(`${path}: expected a JSON array or { "machines": [...] }`);
  return items;
}

function main(argv) {
  const args = argv.slice(2);
  const opt = (name, fallback) => {
    const i = args.indexOf(name);
    return i >= 0 ? args[i + 1] : fallback;
  };
  const strict = args.includes('--strict');
  const out = opt('--out', DEFAULT_OUT);
  const hoopsFile = opt('--hoops');
  const presetsOut = opt('--presets', DEFAULT_PRESETS);
  const values = new Set(['--out', '--hoops', '--presets'].map((n) => opt(n)).filter(Boolean));
  const input = args.find((a) => !a.startsWith('--') && !values.has(a));
  if (!input) {
    console.error('usage: node scripts/import-machines.mjs <machines.json> [--hoops <hoops.json>] [--out <file>] [--presets <file>] [--strict]');
    return 2;
  }
  const { machines, skipped, warnings } = buildList(readList(out), readList(input));
  for (const w of warnings) console.warn(`warning: ${w}`);
  for (const s of skipped) console.warn(`skipped: ${s.entry}: ${s.errors.join('; ')}`);
  if (strict && (skipped.length || warnings.length)) {
    console.error(`--strict: ${skipped.length} skipped, ${warnings.length} warnings; nothing written`);
    return 1;
  }
  writeFileSync(out, formatMachines(machines));
  const count = (key) => Object.entries(Object.groupBy(machines, key)).map(([k, v]) => `${k} ${v.length}`).join(', ');
  console.log(`wrote ${machines.length} machines to ${out} (${skipped.length} skipped, ${warnings.length} warnings)`);
  console.log(`by class: ${count((m) => m.class ?? 'generic')}`);
  console.log(`by brand: ${count((m) => m.brand)}`);
  console.log(`formats assumed: ${machines.filter((m) => m.notes.includes('File format assumed')).length}; unverified: ${machines.filter((m) => m.unverified).length}`);
  if (hoopsFile) {
    const presets = presetsFrom(readList(hoopsFile));
    writeFileSync(presetsOut, formatMachines(presets));
    console.log(`wrote ${presets.length} hoop presets in ${new Set(presets.map((p) => p.system)).size} systems to ${presetsOut}`);
  }
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) process.exit(main(process.argv));
