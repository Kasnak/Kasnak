// LT-20 monogram designer logic: the form, letter measuring (each letter's ink box at 10 mm in a
// scratch document, cached), building the monogram with @kasnak/elements and the command that adds
// it (palette merge, objects, one group) — one undo step. Styles keep everything but the initials.

import {
  THREADS,
  buildMonogram,
  localThreadName,
  getElement,
  getLayout,
  layoutFont,
  plainThread,
  type BuiltMonogram,
  type FrameStitch,
  type LetterBox,
  type MonogramInput,
  type MonogramLayoutId,
} from '@kasnak/elements';
import { defaultStitch, defaultTextSpec, newId, type Command, type Design, type FontRef, type KObject, type Point, type Thread } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import type { Controller } from '../store/controller';
import { pasteCommands } from '../lib/clipboard';
import { fontKey } from '../lettering/fonts';
import { scratchAvailable, scratchOutlines } from '../lettering/scratch';
import { boundsOfPolylines } from '../lib/geometry';
import type { MonogramStyle } from './state';

export interface MonogramForm {
  layout: MonogramLayoutId;
  letters: string;
  font: FontRef;
  /** Small letters' font (classic, stacked); null = the main font. */
  sideFont: FontRef | null;
  height: number;
  ornament: string | null;
  frame: string | null;
  /** null = the frame's default. */
  frameMargin: number | null;
  frameStitch: FrameStitch;
  colours: { letters: Thread; accent: Thread; ornament: Thread | null; frame: Thread };
}

export const DEFAULT_COLOURS = (): MonogramForm['colours'] => ({
  letters: plainThread(THREADS.navy),
  accent: plainThread(THREADS.wine),
  ornament: null,
  frame: plainThread(THREADS.gold),
});

/** A fresh form for a layout, with its preferred font among the engine's built-in fonts. */
export function defaultForm(layout: MonogramLayoutId, builtin: readonly string[], keep?: Partial<MonogramForm>): MonogramForm {
  const l = getLayout(layout)!;
  return {
    layout,
    letters: keep?.letters ?? l.sample,
    font: layoutFont(l, builtin),
    sideFont: null,
    height: keep?.height ?? 30,
    ornament: l.ornament,
    frame: l.frame,
    frameMargin: null,
    frameStitch: 'satin',
    colours: keep?.colours ?? DEFAULT_COLOURS(),
  };
}

export function formFromStyle(style: MonogramStyle, letters: string): MonogramForm {
  return {
    layout: style.layout,
    letters,
    font: style.font,
    sideFont: style.sideFont,
    height: style.height,
    ornament: style.ornament,
    frame: style.frame,
    frameMargin: style.frameMargin,
    frameStitch: style.frameStitch,
    colours: structuredClone(style.colours),
  };
}

export function styleFromForm(form: MonogramForm, name: string, id = newId()): MonogramStyle {
  const { letters: _l, ...rest } = form;
  void _l;
  return { id, name: name.trim().slice(0, 60), ...structuredClone(rest) };
}

/** Letters as they are placed (spaces dropped, upper case in the UI language, at most the layout's count). */
export function normaliseLetters(text: string, layout: MonogramLayoutId, lang: string): string {
  const max = getLayout(layout)?.letters.max ?? 3;
  return Array.from(text.replace(/\s+/g, '').toLocaleUpperCase(lang === 'tr' ? 'tr' : 'en'))
    .slice(0, max)
    .join('');
}

// ----- measuring -----------------------------------------------------------------------------------------

const caches = new WeakMap<Controller, Map<string, LetterBox | null>>();

function cacheOf(c: Controller): Map<string, LetterBox | null> {
  let m = caches.get(c);
  if (!m) {
    m = new Map();
    caches.set(c, m);
  }
  return m;
}

const boxKey = (font: FontRef, ch: string) => `${fontKey(font)}|${ch}`;

/** The measured ink box of a letter at 10 mm, or null (not measured / not measurable → estimate). */
export function measuredBox(c: Controller, font: FontRef, ch: string): LetterBox | null {
  return cacheOf(c).get(boxKey(font, ch)) ?? null;
}

/** Letters of `form` that still need measuring. */
export function unmeasured(c: Controller, form: MonogramForm): { font: FontRef; ch: string }[] {
  const cache = cacheOf(c);
  const out: { font: FontRef; ch: string }[] = [];
  const seen = new Set<string>();
  const fonts = [form.font, ...(form.sideFont ? [form.sideFont] : [])];
  for (const ch of Array.from(form.letters)) {
    for (const font of fonts) {
      const k = boxKey(font, ch);
      if (!cache.has(k) && !seen.has(k)) {
        seen.add(k);
        out.push({ font, ch });
      }
    }
  }
  return out;
}

/**
 * Measure letters in the scratch document: one text object each at 10 mm, no transform; the bounds of
 * its outlines are the ink box. `scratchOutlines` copies embedded fonts (the design's own and my fonts)
 * into the scratch document, so they measure too. Without scratch documents the estimate is used
 * (cached as null).
 */
export async function measureLetters(c: Controller, items: { font: FontRef; ch: string }[]): Promise<void> {
  const cache = cacheOf(c);
  if (!items.length) return;
  if (!scratchAvailable(c)) {
    for (const it of items) cache.set(boxKey(it.font, it.ch), null);
    return;
  }
  try {
    const objs: KObject[] = items.map((it) => ({
      id: newId(),
      name: it.ch,
      thread: 0,
      shape: { type: 'text', ...defaultTextSpec(), text: it.ch, font: it.font, height_mm: 10, align: 'center' },
      stitch: defaultStitch('satin'),
      underlay: { mode: 'none' },
      locks: { tie_in: false, tie_off: false, style: 'none', length: 1, count: 1 },
      visible: true,
      locked: false,
    }));
    const outlines = await scratchOutlines(c, objs);
    items.forEach((it, i) => {
      const r = outlines[i] ? boundsOfPolylines(outlines[i]!) : null;
      cache.set(boxKey(it.font, it.ch), r && r.max.x > r.min.x && r.max.y > r.min.y ? r : null);
    });
  } catch {
    for (const it of items) cache.set(boxKey(it.font, it.ch), null);
  }
}

// ----- building ----------------------------------------------------------------------------------------------

export function monogramInput(form: MonogramForm, centre: Point): MonogramInput {
  return {
    layout: form.layout,
    letters: form.letters,
    font: form.font,
    sideFont: form.sideFont,
    height: form.height,
    ornament: form.ornament,
    frame: form.frame,
    frameMargin: form.frameMargin ?? undefined,
    frameStitch: form.frameStitch,
    colours: form.colours,
    centre,
  };
}

export function buildForm(c: Controller, form: MonogramForm, centre: Point): BuiltMonogram {
  return buildMonogram(monogramInput(form, centre), { box: (f, ch) => measuredBox(c, f, ch), element: getElement });
}

/** Commands adding a built monogram as one group "Monogram ABC". Pure. */
export function monogramCommands(d: Design, built: BuiltMonogram, letters: string, t: TFunction, lang: 'en' | 'tr' = 'en'): { commands: Command[]; ids: string[] } {
  const objects = built.objects.map((o) => (o.shape.type === 'text' ? o : { ...o, name: t(`elements.parts.${o.name}`, { defaultValue: o.name }) }));
  const commands = pasteCommands(d, built.threads.map((th) => ({ ...th, name: localThreadName(th, lang) })), objects);
  if (objects.length > 1) {
    commands.push({ type: 'set_groups', groups: [...structuredClone(d.groups ?? []), { id: newId(), name: t('elements.monogram.group', { letters }), parent: null, members: objects.map((o) => o.id) }] });
  }
  return { commands, ids: objects.map((o) => o.id) };
}
