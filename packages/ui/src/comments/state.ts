// Canvas comments ("pins"): view state of the session, per controller (not saved in the design).
// The comments themselves are `Design.comments` (commands.ts).

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { ObjectId, Point } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';

export type CommentFilter = 'open' | 'resolved' | 'all';

/** The comment whose popover is open: `id` null = a new one being written at `at`. */
export interface CommentEdit {
  tab: string;
  id: string | null;
  at: Point;
  object: ObjectId | null;
  text: string;
}

export interface CommentsState {
  /** Pins shown on the canvas. */
  show: boolean;
  /** The list's filter. */
  filter: CommentFilter;
  edit: CommentEdit | null;
}

const stores = new WeakMap<Controller, StoreApi<CommentsState>>();

export function commentsStore(c: Controller): StoreApi<CommentsState> {
  let s = stores.get(c);
  if (!s) {
    const st = createStore<CommentsState>()(() => ({ show: true, filter: 'open', edit: null }));
    // another tab: its own comments; an open comment taken away (undo, the AI assistant) closes
    c.store.subscribe((a, b) => {
      const e = st.getState().edit;
      if (a.activeTab !== b.activeTab || (e?.id && a.design !== b.design && !a.design?.comments?.some((x) => x.id === e.id))) st.setState({ edit: null });
    });
    stores.set(c, st);
    s = st;
  }
  return s;
}

export function useComments<T>(selector: (s: CommentsState) => T): T {
  return useStore(commentsStore(useController()), selector);
}
