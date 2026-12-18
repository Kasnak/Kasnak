// The beginner lessons (D-119): what each step points at and when it really happened. A step is
// done by what the user did in the real app (an object exists, a setting changed, a file was saved),
// never by a "Next" button. Targets are CSS selectors on stable hooks (data-tool, data-group,
// data-lesson) or accessible names: `{key}` is replaced by the translated text of that i18n key, so
// `[aria-label="{sim.button}"]` finds the Sew-out button in every language. The first visible one wins.
// Lessons.test.tsx walks every lesson and checks that each target exists.

import type { KObject } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { currentFabric, currentHoop, currentMachine, type AppState } from '../store/store';
import { objectAngle } from '../lib/objects';
import { DIGITIZE_FN, digitizeStore } from '../components/panels/AutoDigitizePanel';
import { isFunctionPanelOpen } from '../functions/functionPanel';

export type LessonId = 'first' | 'shapes' | 'picture' | 'fabric';

export interface StepContext {
  c: Controller;
  s: AppState;
  /** The app when this step began. */
  start: AppState;
  /** The app when the lesson began. */
  base: AppState;
  /** The element the step points at, if it is on screen. */
  target: HTMLElement | null;
  /** Notes a step keeps while it runs (cleared when the next step begins). */
  memo: Record<string, boolean>;
}

export interface LessonStep {
  id: string;
  /** Where the step points, in order of preference (the first visible match wins). */
  targets?: string[];
  /** Placeholders in the step's text → i18n keys of the real controls' names. */
  names?: Record<string, string>;
  /** The target is in the panel of a selected object: say so when it can't be found. */
  needsSelection?: boolean;
  done: (x: StepContext) => boolean;
}

export interface Lesson {
  id: LessonId;
  minutes: number;
  /** Can this edition run it? (D-23: the web edition has no auto-digitize.) */
  available?: (c: Controller) => boolean;
  steps: LessonStep[];
}

const SHAPE_TOOLS = new Set(['rect', 'ellipse', 'ring', 'polygon', 'star']);

const objects = (s: AppState): KObject[] => s.design?.objects ?? [];

/** Objects added since the lesson began, oldest first. */
function added(x: StepContext): KObject[] {
  const before = new Set(objects(x.base).map((o) => o.id));
  return objects(x.s).filter((o) => !before.has(o.id));
}

/** The newest object added in this lesson that matches. */
function newest(x: StepContext, match: (o: KObject) => boolean): KObject | undefined {
  return added(x).reverse().find(match);
}

const isText = (o: KObject) => o.shape.type === 'text';
const isShape = (o: KObject) => o.shape.type !== 'text' && o.shape.type !== 'stitches';

/** Did `value` of this object change since the step began? */
function changed(x: StepContext, o: KObject | undefined, value: (o: KObject) => unknown): boolean {
  const before = o && objects(x.start).find((b) => b.id === o.id);
  return !!before && JSON.stringify(value(before)) !== JSON.stringify(value(o));
}

const textSpec = (o: KObject) => (o.shape.type === 'text' ? o.shape : null);

/** A machine file was saved since the step began (the export history gets a new entry). */
const exported = (x: StepContext) => {
  const last = x.s.production.history[0];
  return !!last && last !== x.start.production.history[0] && last.kind === 'machine';
};

/** A picker step: something was picked, or the picker was opened and closed again (the user looked). */
function lookedOrPicked(x: StepContext, picked: boolean): boolean {
  const open = x.target?.getAttribute('aria-expanded') === 'true';
  if (open) x.memo.opened = true;
  return picked || (!!x.memo.opened && !open);
}

const SEW: LessonStep = { id: 'sew', targets: ['[aria-label="{sim.button}"]'], names: { sew: 'sim.button' }, done: (x) => x.s.simulator.open };
const EXPORT_TARGETS = ['[data-lesson="export-go"]', '[aria-label="{export.button}"]'];

export const LESSONS: Lesson[] = [
  {
    id: 'first',
    minutes: 2,
    steps: [
      {
        id: 'text',
        targets: ['[data-lesson="empty-text"]', '[data-tool="text"]', '[data-group="lettering"]'],
        names: { addText: 'empty.text', tool: 'tools.text' },
        done: (x) => !!newest(x, isText),
      },
      {
        id: 'type',
        targets: ['textarea[id^="text-"]'],
        names: { box: 'text.text' },
        needsSelection: true,
        done: (x) => changed(x, newest(x, isText), (o) => textSpec(o)?.text),
      },
      {
        id: 'font',
        targets: ['[aria-label^="{text.font}: "]'],
        names: { font: 'text.font' },
        needsSelection: true,
        done: (x) => changed(x, newest(x, isText), (o) => textSpec(o)?.font),
      },
      {
        id: 'size',
        targets: ['input[aria-label="{text.height}"]'],
        names: { height: 'text.height' },
        needsSelection: true,
        done: (x) => changed(x, newest(x, isText), (o) => textSpec(o)?.height_mm),
      },
      SEW,
      { id: 'export', targets: EXPORT_TARGETS, names: { export: 'export.button' }, done: exported },
    ],
  },
  {
    id: 'shapes',
    minutes: 2,
    steps: [
      {
        id: 'tool',
        targets: ['[data-tool="ellipse"]', '[data-group="shapes"]'],
        names: { ellipse: 'tools.ellipse' },
        done: (x) => SHAPE_TOOLS.has(x.s.tool) || !!newest(x, isShape),
      },
      { id: 'draw', done: (x) => !!newest(x, isShape) },
      {
        id: 'satin',
        targets: ['[role="radiogroup"][aria-label="{props.stitchType}"]'],
        names: { type: 'props.stitchType', satin: 'stitch.satin' },
        needsSelection: true,
        done: (x) => newest(x, isShape)?.stitch.type === 'satin',
      },
      {
        id: 'fill',
        targets: ['[role="radiogroup"][aria-label="{props.stitchType}"]'],
        names: { fill: 'stitch.fill' },
        needsSelection: true,
        done: (x) => newest(x, isShape)?.stitch.type === 'fill',
      },
      {
        id: 'angle',
        targets: ['[role="group"][aria-label="{angle.quick}"]', '[aria-label="{angle.dial}"]'],
        names: { angle: 'angle.label' },
        needsSelection: true,
        done: (x) => changed(x, newest(x, isShape), objectAngle),
      },
      {
        id: 'color',
        targets: ['[role="radiogroup"][aria-label="{props.thread}"]'],
        names: { thread: 'props.thread' },
        needsSelection: true,
        done: (x) => changed(x, newest(x, isShape), (o) => o.thread),
      },
      {
        id: 'border',
        targets: ['[data-lesson="add-border"]'],
        names: { border: 'menu.addBorder' },
        needsSelection: true,
        // the border is a satin object of its own, added after the (filled) shape
        done: (x) => added(x).some((o) => isShape(o) && o.stitch.type === 'satin') && added(x).some((o) => isShape(o) && o.stitch.type === 'fill'),
      },
    ],
  },
  {
    id: 'picture',
    minutes: 3,
    available: (c) => c.engine.features.autoDigitize,
    steps: [
      {
        id: 'open',
        targets: ['[data-lesson="empty-image"]', '[aria-label="{menu.importImage}"]'],
        names: { image: 'empty.image' },
        done: (x) => isFunctionPanelOpen(x.c, DIGITIZE_FN),
      },
      { id: 'pick', targets: ['[data-lesson="digitize-pick"]'], done: (x) => !!digitizeStore(x.c).getState().image },
      { id: 'make', targets: ['[data-lesson="digitize-make"]'], names: { make: 'digitize.make' }, done: (x) => added(x).length > 0 },
      {
        id: 'clean',
        targets: ['[role="listbox"][aria-label="{sequence.title}"]'],
        names: { order: 'sequence.title' },
        // a piece deleted, or its stitch type or thread changed
        done: (x) => pieces(x.s) !== pieces(x.start),
      },
      SEW,
    ],
  },
  {
    id: 'fabric',
    minutes: 2,
    steps: [
      { id: 'design', targets: ['[data-lesson="empty-templates"]'], names: { templates: 'empty.templates' }, done: (x) => objects(x.s).length > 0 },
      {
        id: 'machine',
        targets: ['[aria-label="{machine.pickerTip}"]', '[data-group="design.machine"]'],
        names: { machine: 'machine.pickerTip' },
        done: (x) => lookedOrPicked(x, currentMachine(x.s)?.id !== currentMachine(x.start)?.id || currentHoop(x.s)?.id !== currentHoop(x.start)?.id),
      },
      {
        id: 'fabric',
        targets: ['[aria-label="{fabric.title}"]', '[data-group="design.fabric"]'],
        names: { fabric: 'fabric.title' },
        done: (x) => lookedOrPicked(x, currentFabric(x.s)?.id !== currentFabric(x.start)?.id),
      },
      {
        id: 'order',
        targets: ['[role="listbox"][aria-label="{sequence.title}"]'],
        names: { order: 'sequence.title', auto: 'sequence.auto' },
        // nothing to order with one object
        done: (x) => objects(x.s).length < 2 || order(x.s) !== order(x.start),
      },
      { id: 'look', targets: ['[aria-label="{finalLook.button}"]'], names: { look: 'finalLook.button' }, done: (x) => x.s.dialog?.kind === 'finalLook' },
      { id: 'save', targets: EXPORT_TARGETS, names: { export: 'export.button' }, done: exported },
    ],
  },
];

const order = (s: AppState) => objects(s).map((o) => o.id).join(' ');
const pieces = (s: AppState) => JSON.stringify(objects(s).map((o) => [o.id, o.stitch.type, o.thread]));

export function lessonById(id: LessonId): Lesson {
  return LESSONS.find((l) => l.id === id) as Lesson;
}

/** `{key}` → the translated text, quoted for a CSS attribute value. */
export function resolveSelector(c: Controller, selector: string): string {
  return selector.replace(/\{([\w.]+)\}/g, (_, key: string) => c.t(key).replace(/["\\]/g, '\\$&'));
}

function visible(el: HTMLElement): boolean {
  // jsdom has no layout: there every element in the document counts as visible
  return typeof el.checkVisibility === 'function' ? el.checkVisibility() : true;
}

/** The first visible element of the step's targets, or null. */
export function findTarget(c: Controller, step: LessonStep): HTMLElement | null {
  for (const sel of step.targets ?? []) {
    for (const el of document.querySelectorAll<HTMLElement>(resolveSelector(c, sel))) if (visible(el)) return el;
  }
  return null;
}
