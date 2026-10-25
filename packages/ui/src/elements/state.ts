// ui-elements (K4) state: one small vanilla store per app (like the library's), so browsing the
// element library never re-renders the editor. Holds the library panel, the user's own elements
// (LB-07), the key assignments (LB-08), monogram styles (LT-20) and the open floating panel.

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import { useShallow } from 'zustand/react/shallow';
import type { ElementCategory, FrameStitch, MonogramLayoutId } from '@kasnak/elements';
import type { FontRef, Group, KObject, Rect, Thread } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';

/** Host settings of the ui-elements features (all part of the library backup, LB-09). */
export const ELEMENTS_SETTINGS = {
  mine: 'ui.elements',
  keys: 'ui.elementKeys',
  styles: 'ui.monogramStyles',
  prefs: 'ui.elementsPanel',
} as const;

export const MAX_MY_ELEMENTS = 200;
/** Largest user element (JSON characters). */
export const MAX_ELEMENT_CHARS = 2_000_000;
export const MAX_STYLES = 40;

/** An element the user saved from a selection ("My elements"); objects centred on (0, 0). */
export interface UserElement {
  id: string;
  name: string;
  /** Lower-case search words. */
  tags: string[];
  /** RFC 3339. */
  created: string;
  threads: Thread[];
  objects: KObject[];
  /** Groups of the saved objects (D-43), rebuilt on insert. */
  groups: Group[];
  size: { width: number; height: number };
}

/** A saved monogram style: everything but the initials (LT-20, "saved as a reusable template option"). */
export interface MonogramStyle {
  id: string;
  name: string;
  layout: MonogramLayoutId;
  font: FontRef;
  sideFont: FontRef | null;
  height: number;
  ornament: string | null;
  frame: string | null;
  frameMargin: number | null;
  frameStitch: FrameStitch;
  colours: { letters: Thread; accent: Thread; ornament: Thread | null; frame: Thread };
}

export type LibraryCategory = 'all' | ElementCategory | 'mine';

/** The floating panel on show (one at a time). */
export type ElementsPanel =
  | { kind: 'frame'; frameId: string }
  | { kind: 'monogram'; layout: MonogramLayoutId }
  | { kind: 'save'; renameId?: string };

/** Ten key slots: '1' … '9', '0' (LB-08). */
export const KEY_SLOTS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'] as const;
export type KeySlot = (typeof KEY_SLOTS)[number];

export interface ElementsState {
  loaded: boolean;
  /** Library panel shown (docked in the right column). */
  open: boolean;
  query: string;
  category: LibraryCategory;
  /** Insert in the active thread (one colour). */
  mono: boolean;
  mine: UserElement[];
  /** Key slot → element id. */
  keys: Partial<Record<KeySlot, string>>;
  styles: MonogramStyle[];
  panel: ElementsPanel | null;
  /** Box of the frame / monogram being previewed (design mm), drawn dashed on the canvas overlay. */
  previewBox: Rect | null;
  /** Last key insert, so the next press places its element beside it ("typing"). */
  lastKey: { ids: string[]; right: number; y: number; tab: string } | null;
}

export function initialElementsState(): ElementsState {
  return { loaded: false, open: false, query: '', category: 'all', mono: false, mine: [], keys: {}, styles: [], panel: null, previewBox: null, lastKey: null };
}

export type ElementsStore = StoreApi<ElementsState>;

const stores = new WeakMap<Controller, ElementsStore>();

export function elementsStore(c: Controller): ElementsStore {
  let s = stores.get(c);
  if (!s) {
    s = createStore<ElementsState>()(() => initialElementsState());
    stores.set(c, s);
  }
  return s;
}

export function useElements<T>(selector: (s: ElementsState) => T): T {
  return useStore(elementsStore(useController()), selector);
}

export function useElementsShallow<T>(selector: (s: ElementsState) => T): T {
  return useStore(elementsStore(useController()), useShallow(selector));
}
