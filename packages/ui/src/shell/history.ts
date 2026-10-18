// History panel (SE-09): the list of undo steps with their labels, tracked on the client.
//
// The engine exposes only the next undo / redo label (DocState). The tracker infers each change
// from consecutive DocStates of one document:
//   undo  → the label that was on top of the undo stack is now on top of the redo stack;
//   redo  → the first redo label is now on top of the undo stack;
//   other → a new step (the redo stack is cleared).
// When the states do not fit the model (e.g. history from before tracking started, an external
// undo), it re-synchronises from what the engine reports and marks unknown older / newer steps,
// so the list is never wrong about the labels nearest to the current state. Jumping is repeated
// undo / redo (one engine step each), stopping early when the engine has nothing more to undo.
// Models are kept per document (keyed by the tab's engine object), so tabs never mix histories.

import type { DocState } from '@kasnak/engine-api';

/** Steps the panel keeps (older ones are folded into "earlier steps"). */
export const MAX_HISTORY = 300;

export interface HistoryModel {
  /** Undo stack, oldest first; the last one is undone next. Labels are raw (see displayLabel). */
  past: string[];
  /** Redo stack, next first. */
  future: string[];
  /** There are older steps than `past[0]` whose labels are unknown. */
  older: boolean;
  /** There are later redo steps than the last of `future` whose labels are unknown. */
  newer: boolean;
}

export const EMPTY_HISTORY: HistoryModel = Object.freeze({ past: [], future: [], older: false, newer: false }) as HistoryModel;

/** The model for a document seen for the first time. */
export function modelFromState(doc: DocState): HistoryModel {
  if (!doc.canUndo && !doc.canRedo) return EMPTY_HISTORY;
  return {
    past: doc.canUndo ? [doc.undoLabel ?? ''] : [],
    future: doc.canRedo ? [doc.redoLabel ?? ''] : [],
    older: doc.canUndo,
    newer: doc.canRedo,
  };
}

const lbl = (s: string | null) => s ?? '';

/** Infer how `prev` became `next` and update the model. */
export function nextModel(m: HistoryModel, prev: DocState, next: DocState): HistoryModel {
  if (prev === next || (prev.revision === next.revision && prev.undoLabel === next.undoLabel && prev.redoLabel === next.redoLabel && prev.canUndo === next.canUndo && prev.canRedo === next.canRedo)) return m;
  if (!next.canUndo && !next.canRedo) return EMPTY_HISTORY;
  const top = m.past[m.past.length - 1];
  // Undo: the top undo label moved to the redo stack.
  if (m.past.length > 0 && next.canRedo && lbl(next.redoLabel) === top) {
    const below = m.past[m.past.length - 2];
    // With nothing known below, any state is consistent: learn the label that is now on top.
    const undoOk = below !== undefined ? next.canUndo && lbl(next.undoLabel) === below : true;
    if (undoOk) {
      const past = m.past.slice(0, -1);
      if (!past.length && next.canUndo) past.push(lbl(next.undoLabel));
      return { past, future: [top, ...m.future], older: below !== undefined ? m.older : next.canUndo, newer: m.newer };
    }
  }
  // Undo into unknown older history.
  if (m.past.length === 0 && m.older && next.canRedo) {
    return { past: next.canUndo ? [lbl(next.undoLabel)] : [], future: [lbl(next.redoLabel), ...m.future], older: next.canUndo, newer: m.newer };
  }
  // Redo: the first redo label is back on the undo stack.
  if (m.future.length > 0 && next.canUndo && lbl(next.undoLabel) === m.future[0]) {
    const after = m.future[1];
    const redoOk = after !== undefined ? next.canRedo && lbl(next.redoLabel) === after : true;
    if (redoOk) {
      const future = m.future.slice(1);
      if (!future.length && next.canRedo) future.push(lbl(next.redoLabel));
      return trim({ past: [...m.past, m.future[0]], future, older: m.older, newer: after !== undefined ? m.newer : next.canRedo });
    }
  }
  // A new step (any redo history is gone).
  if (next.canUndo && !next.canRedo) return trim({ past: [...m.past, lbl(next.undoLabel)], future: [], older: m.older, newer: false });
  // Anything else: trust the engine for the nearest labels.
  return modelFromState(next);
}

function trim(m: HistoryModel): HistoryModel {
  if (m.past.length <= MAX_HISTORY) return m;
  return { ...m, past: m.past.slice(m.past.length - MAX_HISTORY), older: true };
}

/** Number of steps from the current state to entry `index` of `[...past, ...future]` (after it). */
export function stepsTo(m: HistoryModel, position: number): number {
  return position - m.past.length;
}

export interface UndoRedo {
  undo(): Promise<void>;
  redo(): Promise<void>;
  canUndo(): boolean;
  canRedo(): boolean;
}

/**
 * Move to `position` = number of applied steps (0 = before every known step; `past.length` = now).
 * `toStart` undoes into unknown older history too. Returns the steps actually taken.
 */
export async function jumpTo(api: UndoRedo, m: HistoryModel, position: number, toStart = false): Promise<number> {
  let delta = stepsTo(m, position);
  let taken = 0;
  if (toStart) delta = -100_000;
  const limit = Math.min(Math.abs(delta), 2000);
  for (let i = 0; i < limit; i++) {
    if (delta < 0) {
      if (!api.canUndo()) break;
      await api.undo();
    } else {
      if (!api.canRedo()) break;
      await api.redo();
    }
    taken++;
  }
  return taken;
}
