// View history and hoop zoom (CV-01). Every view the user rests on (unchanged for 350 ms) is
// remembered; "Previous view" (Alt+← on the desktop, Alt+Shift+← on the web where Alt+← changes
// tabs) goes back through them. Switching documents starts a new history.

import type { Controller } from '../store/controller';
import { fitRect, type View } from '../lib/view';
import { currentHoop } from '../store/store';

const SETTLE_MS = 350;
const MAX = 50;

interface History {
  stack: View[];
  settled: View | null;
  timer: ReturnType<typeof setTimeout> | null;
  /** The next view change comes from "Previous view" itself. */
  navigating: boolean;
  tab: string;
}

const histories = new WeakMap<Controller, History>();

const same = (a: View, b: View) => Math.abs(a.centerX - b.centerX) < 1e-6 && Math.abs(a.centerY - b.centerY) < 1e-6 && Math.abs(a.zoom - b.zoom) < 1e-9;

function historyOf(c: Controller): History {
  let h = histories.get(c);
  if (!h) {
    h = { stack: [], settled: c.store.getState().view, timer: null, navigating: false, tab: c.store.getState().activeTab };
    histories.set(c, h);
  }
  return h;
}

/** Start recording (CanvasView calls this once); returns the unsubscribe function. */
export function trackViewHistory(c: Controller): () => void {
  const h = historyOf(c);
  const unsub = c.store.subscribe((s, prev) => {
    if (s.activeTab !== h.tab) {
      h.tab = s.activeTab;
      h.stack = [];
      h.settled = s.view;
      return;
    }
    if (s.view === prev.view) return;
    if (h.navigating) {
      h.navigating = false;
      h.settled = s.view;
      return;
    }
    if (h.timer) clearTimeout(h.timer);
    h.timer = setTimeout(() => {
      h.timer = null;
      const v = c.store.getState().view;
      if (h.settled && !same(h.settled, v)) {
        h.stack.push(h.settled);
        if (h.stack.length > MAX) h.stack.shift();
      }
      h.settled = v;
    }, SETTLE_MS);
  });
  return () => {
    unsub();
    if (h.timer) clearTimeout(h.timer);
    h.timer = null;
  };
}

export function canGoBack(c: Controller): boolean {
  const h = historyOf(c);
  return h.stack.length > 0 || (h.timer !== null && !!h.settled);
}

/** Back to the previous view; false when there is none. */
export function previousView(c: Controller): boolean {
  const h = historyOf(c);
  // A change that hasn't settled yet: its starting view is the one to return to.
  if (h.timer) {
    clearTimeout(h.timer);
    h.timer = null;
    if (h.settled && !same(h.settled, c.store.getState().view)) {
      h.navigating = true;
      c.setView(h.settled);
      return true;
    }
  }
  const v = h.stack.pop();
  if (!v) return false;
  h.navigating = true;
  c.setView(v);
  return true;
}

/** Fit the hoop (sewing field) into the canvas. */
export function zoomToHoop(c: Controller): void {
  const s = c.store.getState();
  const hoop = currentHoop(s);
  if (!hoop) return c.zoomToFit();
  const m = Math.max(hoop.width, hoop.height) * 0.04;
  c.setView(fitRect({ min: { x: -hoop.width / 2 - m, y: -hoop.height / 2 - m }, max: { x: hoop.width / 2 + m, y: hoop.height / 2 + m } }, s.viewport, 12));
}
