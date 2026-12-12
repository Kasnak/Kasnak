// ui-arrange (K1): store slices of the arrange / grouping / shaping / selection commands.
// `arrangeDoc` belongs to one document (it is swapped with the tab, store DOC_KEYS);
// `arrangeUi` is shared by every tab.

import type { GroupId, KObject, ObjectId, Point } from '@kasnak/engine-api';

/** Copied stitch settings (SE-13): what "Paste stitch settings" gives other objects. */
export interface StitchSettings {
  stitch: KObject['stitch'];
  underlay: KObject['underlay'];
  locks: KObject['locks'];
  remove_overlaps?: boolean;
  skip_hidden_edge_run?: boolean;
  connector?: KObject['connector'];
}

/** The parameterised shaping commands (function panel: live preview, Apply / Cancel; ArrangePanels.tsx). */
export type ArrangePanel =
  | { kind: 'offset'; ids: ObjectId[] }
  | { kind: 'simplify'; id: ObjectId }
  | { kind: 'divide'; ids: ObjectId[] }
  | { kind: 'fillHole'; id: ObjectId }
  | { kind: 'stepRepeat'; ids: ObjectId[] };

export interface ArrangeDocState {
  /** Group "entered" by a double-click: its members are clicked one by one (AR-08). */
  enteredGroup: GroupId | null;
  /** "Sew in click order" (SQ-03): objects clicked so far, in order; null = mode off. */
  clickOrder: ObjectId[] | null;
  /** One thread shown alone (CV-11): palette index; the others dimmed or hidden. */
  colorSolo: { thread: number; hide: boolean } | null;
  /** Step and repeat (SE-08): the last duplicate — originals, copies and the offset used. */
  lastDuplicate: { sourceIds: ObjectId[]; ids: ObjectId[]; offset: Point } | null;
}

export interface ArrangeUiState {
  /** Copied stitch settings (Ctrl+Alt+C), shared by all tabs. */
  stitchClipboard: StitchSettings | null;
  /** The palette hides threads no object uses (CO-09). */
  hideUnusedThreads: boolean;
}

export const INITIAL_ARRANGE_DOC: ArrangeDocState = { enteredGroup: null, clickOrder: null, colorSolo: null, lastDuplicate: null };

export const INITIAL_ARRANGE_UI: ArrangeUiState = { stitchClipboard: null, hideUnusedThreads: false };
