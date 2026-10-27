// ui-fn (hooping/roster/font): the hooping settings (multi-hooping, D-58) open in the function panel
// (functions/functionPanel.ts) — a drawer over the canvas attached to the properties panel — instead
// of a panel floating on the canvas. The canvas beside it keeps working: the hoops are dragged and
// turned there (HoopingOverlay.tsx) while the panel shows the live engine plan.
//
// The panel follows hooping mode (per tab):
//   - entering the mode (Ctrl+Alt+H, the Arrange and View menus, the palette, the Design panel,
//     the split suggestion, Repeat) opens it; switching to a tab in hooping mode opens it again;
//   - leaving the mode (Esc on the canvas, the menus) closes it;
//   - closing it (Done, ✕, Esc inside it, another function opening) leaves the mode;
//   - hiding it behind its tab keeps the mode on (the hoops stay draggable).

import { Frame } from 'lucide-react';
import type { Controller } from '../store/controller';
import { closeFunctionPanel, isFunctionPanelOpen, openFunctionPanel } from '../functions/functionPanel';
import { exitHoopingMode } from './commands';
import { HoopingPanelBody } from './HoopingPanel';
import { HOOPING_FN, hoopingDoc, hoopingStore } from './state';

export { HOOPING_FN };

/** Show the hooping settings in the function panel (replacing another function). */
export function openHoopingPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: HOOPING_FN,
    title: (t) => t('hooping.panel.title'),
    icon: <Frame size={15} aria-hidden />,
    render: () => <HoopingPanelBody />,
    // Closing the function leaves the mode of the tab on show (a tab switch closes it without that).
    onClose: () => {
      if (hoopingDoc(c).mode) exitHoopingMode(c);
    },
  });
}

/** Keep the function panel in step with the active tab's hooping mode. */
export function installHoopingFunction(c: Controller): () => void {
  const sync = () => {
    const on = hoopingDoc(c).mode;
    const open = isFunctionPanelOpen(c, HOOPING_FN);
    if (on && !open) openHoopingPanel(c);
    else if (!on && open) closeFunctionPanel(c, HOOPING_FN);
  };
  const offDocs = hoopingStore(c).subscribe((s, prev) => {
    if (s.docs !== prev.docs) sync();
  });
  const offTab = c.store.subscribe((s, prev) => {
    if (s.activeTab !== prev.activeTab) sync();
  });
  sync();
  return () => {
    offDocs();
    offTab();
  };
}
