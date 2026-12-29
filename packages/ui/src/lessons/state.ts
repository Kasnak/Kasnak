// Beginner lessons (D-119): the card's state, the step checks and the gentle highlight. Nothing here
// blocks the app: the card is a small panel beside the canvas, the user does every step in the real
// app, and a check every 300 ms moves the lesson on once the step really happened. Finished lessons
// and "offered on the first start" are kept in the host setting `ui.lessons`.

import { createStore, type StoreApi } from 'zustand/vanilla';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { findTarget, lessonById, LESSONS, type LessonId } from './lessons';

export const LESSONS_SETTING = 'ui.lessons';
const TICK_MS = 300;
/** The attribute that draws the highlight (lessons.css). */
export const TARGET_ATTR = 'data-lesson-target';

export interface LessonsState {
  /** The card is shown. */
  open: boolean;
  /** Opened by itself after the first-start welcome: a friendlier heading. */
  offer: boolean;
  lesson: LessonId | null;
  /** Index of the current step; the step count once the lesson is finished. */
  step: number;
  /** Folded to a small tab; no checks, no highlight. */
  paused: boolean;
  /** The current step's target is not on screen. */
  missing: boolean;
  /** Saved: lessons finished at least once, and whether the first-start offer was made. */
  done: LessonId[];
  offered: boolean;
  loaded: boolean;
}

const INITIAL: LessonsState = { open: false, offer: false, lesson: null, step: 0, paused: false, missing: false, done: [], offered: false, loaded: false };

interface Runtime {
  base: AppState | null;
  start: AppState | null;
  target: HTMLElement | null;
  scrolledTo: HTMLElement | null;
  memo: Record<string, unknown>;
}

const stores = new WeakMap<Controller, StoreApi<LessonsState>>();
const runtimes = new WeakMap<Controller, Runtime>();

export function lessonsStore(c: Controller): StoreApi<LessonsState> {
  let s = stores.get(c);
  if (!s) {
    s = createStore<LessonsState>()(() => ({ ...INITIAL }));
    stores.set(c, s);
  }
  return s;
}

function runtime(c: Controller): Runtime {
  let r = runtimes.get(c);
  if (!r) {
    r = { base: null, start: null, target: null, scrolledTo: null, memo: {} };
    runtimes.set(c, r);
  }
  return r;
}

function save(c: Controller): void {
  const { done, offered } = lessonsStore(c).getState();
  void c.root.host.saveSetting(LESSONS_SETTING, { done, offered }).catch(() => undefined);
}

/** Moves the highlight to `el` (or removes it). */
function mark(c: Controller, el: HTMLElement | null): void {
  const r = runtime(c);
  if (r.target === el) return;
  r.target?.removeAttribute(TARGET_ATTR);
  el?.setAttribute(TARGET_ATTR, '');
  r.target = el;
}

/** Shows the card: the running lesson if there is one, else the list. Whoever has seen it is never offered it again. */
export function openLessons(c: Controller, offer = false): void {
  const store = lessonsStore(c);
  const st = store.getState();
  store.setState({ open: true, paused: false, offer: offer && !st.lesson, offered: true });
  // (before the saved progress has loaded, the load below saves it, so a finished lesson is never lost)
  if (!st.offered && st.loaded) save(c);
}

/** Hides the card and stops the running lesson. */
export function closeLessons(c: Controller): void {
  mark(c, null);
  lessonsStore(c).setState({ open: false, lesson: null, step: 0, paused: false, missing: false, offer: false });
}

/** Back to the list of lessons (stops the running one). */
export function showLessonList(c: Controller): void {
  mark(c, null);
  lessonsStore(c).setState({ open: true, lesson: null, step: 0, paused: false, missing: false, offer: false });
}

export function startLesson(c: Controller, id: LessonId): void {
  const r = runtime(c);
  r.base = c.store.getState();
  r.scrolledTo = null;
  mark(c, null);
  lessonsStore(c).setState({ open: true, offer: false, lesson: id, step: 0, paused: false, missing: false });
  enterStep(c);
}

export function pauseLesson(c: Controller, paused: boolean): void {
  if (paused) mark(c, null);
  else runtime(c).scrolledTo = null;
  lessonsStore(c).setState({ paused });
  if (!paused) tick(c);
}

export function skipStep(c: Controller): void {
  next(c);
}

/** A new step begins: its checks compare against the app as it is now. */
function enterStep(c: Controller): void {
  const r = runtime(c);
  r.start = c.store.getState();
  r.memo = {};
  r.scrolledTo = null;
  tick(c);
}

function next(c: Controller): void {
  const store = lessonsStore(c);
  const { lesson, step, done } = store.getState();
  if (!lesson) return;
  const count = lessonById(lesson).steps.length;
  const n = step + 1;
  mark(c, null);
  store.setState({ step: n, missing: false });
  if (n >= count) {
    if (!done.includes(lesson)) {
      store.setState({ done: [...done, lesson] });
      save(c);
    }
    return;
  }
  enterStep(c);
}

/** One check: find and highlight the target, and move on when the step happened. */
export function tick(c: Controller): void {
  const store = lessonsStore(c);
  const st = store.getState();
  if (!st.open || st.paused || !st.lesson) return;
  const lesson = lessonById(st.lesson);
  const step = lesson.steps[st.step];
  if (!step) return;
  const r = runtime(c);
  const target = findTarget(c, step);
  const s = c.store.getState();
  if (step.done({ c, s, start: r.start ?? s, base: r.base ?? s, target, memo: r.memo })) return next(c);
  mark(c, target);
  // Bring it into view once (a tool far down the tool bar, a field lower in the panel).
  if (target && r.scrolledTo !== target) {
    r.scrolledTo = target;
    target.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }
  const missing = !!step.targets?.length && !target;
  // Phones show one panel at a time (D-121): the step opens the one it is about, once.
  if (missing && s.phone && step.lost && !r.memo.sheet && (step.lost !== 'select' || s.selection.length)) {
    r.memo.sheet = true;
    if (step.lost === 'design') c.select([]);
    c.store.setState({ propsCollapsed: step.lost === 'order', sequenceOpen: step.lost === 'order' });
  }
  if (missing !== st.missing) store.setState({ missing });
}

/** The lessons this edition can run, in order. */
export function availableLessons(c: Controller) {
  return LESSONS.filter((l) => !l.available || l.available(c));
}

function sanitize(v: unknown): Pick<LessonsState, 'done' | 'offered'> {
  const o = v && typeof v === 'object' ? (v as Record<string, unknown>) : {};
  const ids = new Set<string>(LESSONS.map((l) => l.id));
  const done = Array.isArray(o.done) ? (o.done.filter((x) => typeof x === 'string' && ids.has(x)) as LessonId[]) : [];
  return { done, offered: o.offered === true };
}

/** Loads the saved progress, offers the lessons once after the first-start welcome, runs the checks. */
export function installLessons(c: Controller): () => void {
  const store = lessonsStore(c);
  let alive = true;
  void c.root.host
    .loadSetting<unknown>(LESSONS_SETTING)
    .catch(() => null)
    .then((v) => {
      if (!alive) return;
      const saved = sanitize(v);
      const openedMeanwhile = store.getState().offered && !saved.offered;
      store.setState({ ...saved, offered: saved.offered || openedMeanwhile, loaded: true });
      if (openedMeanwhile) save(c);
    });
  const unsubscribe = c.store.subscribe((s, prev) => {
    const st = store.getState();
    // The first-start welcome just closed: offer the lessons, once. Help ▸ Welcome, the empty hoop's template
    // link and the library open it at the templates (`startAt`): that is no first start.
    const first = prev.dialog?.kind === 'welcome' && !prev.dialog.startAt;
    if (first && !s.dialog && st.loaded && !st.offered && !st.open) openLessons(c, true);
  });
  const timer = setInterval(() => tick(c), TICK_MS);
  return () => {
    alive = false;
    clearInterval(timer);
    unsubscribe();
    mark(c, null);
  };
}
