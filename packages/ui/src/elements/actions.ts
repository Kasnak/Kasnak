// ui-elements (K4) actions for the registry (app/actions.ts): element library, add frame, monogram
// designer, save selection as element (Arrange menu, palette, shortcuts) and the ten "element on
// key" slots (LB-08) — Alt+1 … Alt+0 on the desktop, Alt+Shift+1 … on the web (where Alt+digits
// switch tabs); every key can be changed in Customise shortcuts.

import { BookmarkPlus, CaseUpper, Frame, Shapes, Stamp } from 'lucide-react';
import type { Point } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import { formatCombo } from '../app/actions';
import { effectiveKeys } from '../app/useActions';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { findItem, insertItem, itemName } from './insert';
import { elementsStore, KEY_SLOTS, type ElementsPanel, type KeySlot } from './state';

export const slotActionId = (slot: KeySlot): string => `elements.key${slot}`;
export const slotCombo = (slot: KeySlot, web: boolean): string => (web ? `alt+shift+${slot}` : `alt+${slot}`);

/** The key shown for a slot (custom shortcuts included). */
export function slotKeyLabel(c: Controller, slot: KeySlot): string {
  const k = effectiveKeys(c, slotActionId(slot))[0];
  return k ? formatCombo(k) : `#${slot}`;
}

export function openLibrary(c: Controller, open?: boolean): void {
  const st = elementsStore(c);
  st.setState({ open: open ?? !st.getState().open });
}

/** Show a floating panel (frame, monogram, save); the previous one's preview ends. */
export function openPanel(c: Controller, panel: ElementsPanel | null): void {
  const st = elementsStore(c);
  if (st.getState().panel) c.cancelPreview();
  st.setState({ panel });
}

/** Frame tiles / "Add frame": around the selection when there is one, else around the whole design. */
export function openFrame(c: Controller, frameId?: string): void {
  const s = c.store.getState();
  if (!s.design?.objects.length) {
    c.toast('info', c.t('elements.frame.nothing'));
    return;
  }
  const cur = elementsStore(c).getState().panel;
  openPanel(c, { kind: 'frame', frameId: frameId ?? (cur?.kind === 'frame' ? cur.frameId : 'circle') });
}

const insideView = (s: AppState, p: Point): boolean => {
  const hw = s.viewport.width / 2 / s.view.zoom;
  const hh = s.viewport.height / 2 / s.view.zoom;
  return Math.abs(p.x - s.view.centerX) <= hw && Math.abs(p.y - s.view.centerY) <= hh;
};

/**
 * LB-08: insert the element on `slot` — at the pointer (or the view centre); pressed again while the
 * last one is still selected, the next lands right beside it, like typing.
 */
export async function insertFromKey(c: Controller, slot: KeySlot): Promise<boolean> {
  const st = elementsStore(c);
  const id = st.getState().keys[slot];
  const item = id ? findItem(c, id) : undefined;
  if (!item) {
    c.toast('info', c.t('elements.keys.noElement', { key: slotKeyLabel(c, slot) }), { label: c.t('elements.keys.open'), run: () => openLibrary(c, true) });
    return false;
  }
  if (item.layout) {
    openPanel(c, { kind: 'monogram', layout: item.layout });
    return true;
  }
  const s = c.store.getState();
  const last = st.getState().lastKey;
  const sel = new Set(s.selection);
  const typing = !!last && last.tab === s.activeTab && last.ids.length === sel.size && last.ids.every((x) => sel.has(x));
  const w = item.size.width;
  const at: Point = typing ? { x: last!.right + 1.5 + w / 2, y: last!.y } : c.pointerWorld && insideView(s, c.pointerWorld) ? c.pointerWorld : { x: s.view.centerX, y: s.view.centerY };
  const ids = await insertItem(c, item, at);
  if (!ids) return false;
  st.setState({ lastKey: { ids, right: at.x + w / 2, y: at.y, tab: c.store.getState().activeTab } });
  return true;
}

const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;
const hasSel = (s: AppState) => s.selection.length > 0;

export function createElementsActions(c: Controller): Action[] {
  const web = c.engine.platform === 'web';
  const list: Action[] = [
    { id: 'arrange.elements', group: 'arrange', label: 'elements.actions.library', icon: Shapes, keys: ['alt+shift+b'], run: () => openLibrary(c) },
    { id: 'arrange.addFrame', group: 'arrange', label: 'elements.actions.addFrame', icon: Frame, keys: ['alt+shift+f'], enabled: hasObjects, run: () => openFrame(c) },
    {
      id: 'arrange.monogram',
      group: 'arrange',
      label: 'elements.actions.monogram',
      icon: CaseUpper,
      keys: ['alt+shift+m'],
      run: () => {
        const cur = elementsStore(c).getState().panel;
        openPanel(c, { kind: 'monogram', layout: cur?.kind === 'monogram' ? cur.layout : 'classic' });
      },
    },
    { id: 'arrange.saveElement', group: 'arrange', label: 'elements.actions.saveElement', icon: BookmarkPlus, enabled: hasSel, run: () => openPanel(c, { kind: 'save' }) },
  ];
  for (const slot of KEY_SLOTS) {
    list.push({
      id: slotActionId(slot),
      group: 'edit',
      label: `elements.actions.slot.s${slot}`,
      icon: Stamp,
      keys: [slotCombo(slot, web)],
      dynamicLabel: () => {
        const id = elementsStore(c).getState().keys[slot];
        const item = id ? findItem(c, id) : undefined;
        return item ? c.t('elements.actions.keyNamed', { n: slot, name: itemName(item, c.store.getState().language) }) : c.t(`elements.actions.slot.s${slot}`);
      },
      run: () => void insertFromKey(c, slot),
    });
  }
  return list;
}
