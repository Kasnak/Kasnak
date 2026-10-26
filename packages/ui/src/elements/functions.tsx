// ui-elements (function panel, owner rule 2026-10-26): the element library, Add frame, the monogram
// designer and Save as element open in the function panel (functions/functionPanel.ts) — a drawer
// over the canvas attached to the properties panel, never blocking the canvas beside it. One
// function at a time; ✕ / Esc / Cancel close it (live previews are dropped), the collapse button
// hides it behind its tab with its values kept.

import { BookmarkPlus, CaseUpper, Frame, Shapes } from 'lucide-react';
import type { Controller } from '../store/controller';
import { closeFunctionPanel, functionPanelStore, openFunctionPanel, type FunctionSpec } from '../functions/functionPanel';
import { elementsStore, type ElementsPanel } from './state';
import { ElementsLibrary } from './ElementsPanel';
import { FramePanel } from './FramePanel';
import { MonogramPanel } from './MonogramPanel';
import { SavePanel } from './SavePanel';

export const LIBRARY_FN = 'elements.library';
export const FRAME_FN = 'elements.frame';
export const MONOGRAM_FN = 'elements.monogram';
export const SAVE_FN = 'elements.saveElement';

const FN_OF: Record<ElementsPanel['kind'], string> = { frame: FRAME_FN, monogram: MONOGRAM_FN, save: SAVE_FN };

/** Is this element function the one on show (open and not collapsed)? */
export function isElementsFnShown(c: Controller, id: string): boolean {
  const s = functionPanelStore(c).getState();
  return s.current?.id === id && !s.collapsed;
}

/**
 * The element library (LB-07) in the function panel. No argument toggles: shown → closed, hidden
 * behind its tab or closed → shown.
 */
export function openLibrary(c: Controller, open?: boolean): void {
  const want = open ?? !isElementsFnShown(c, LIBRARY_FN);
  if (!want) {
    closeFunctionPanel(c, LIBRARY_FN);
    return;
  }
  elementsStore(c).setState({ open: true });
  openFunctionPanel(c, {
    id: LIBRARY_FN,
    title: (t) => t('elements.panel.title'),
    icon: <Shapes size={15} aria-hidden />,
    render: () => <ElementsLibrary />,
    onClose: () => elementsStore(c).setState({ open: false }),
  });
}

function spec(c: Controller, panel: ElementsPanel): FunctionSpec {
  const onClose = () => {
    const st = elementsStore(c);
    if (st.getState().panel?.kind === panel.kind) st.setState({ panel: null, previewBox: null });
  };
  switch (panel.kind) {
    case 'frame':
      return {
        id: FRAME_FN,
        title: (t) => t('elements.frame.title'),
        icon: <Frame size={15} aria-hidden />,
        render: () => <FramePanel frameId={panel.frameId} />,
        onClose,
        appliesTo: (s) => (s.design?.objects.length ?? 0) > 0,
      };
    case 'monogram':
      return {
        id: MONOGRAM_FN,
        title: (t) => t('elements.monogram.title'),
        icon: <CaseUpper size={15} aria-hidden />,
        render: () => <MonogramPanel layout={panel.layout} />,
        onClose,
      };
    case 'save':
      return {
        id: SAVE_FN,
        title: (t) => t(panel.renameId ? 'elements.save.renameTitle' : 'elements.save.title'),
        icon: <BookmarkPlus size={15} aria-hidden />,
        render: () => <SavePanel key={panel.renameId ?? 'new'} renameId={panel.renameId} />,
        onClose,
        // saving needs a selection; renaming does not
        appliesTo: panel.renameId ? undefined : (s) => s.selection.length > 0,
      };
  }
}

/** Show an element function (frame, monogram, save / rename); null closes the open one. */
export function openPanel(c: Controller, panel: ElementsPanel | null): void {
  const st = elementsStore(c);
  if (!panel) {
    const cur = st.getState().panel;
    if (cur) closeFunctionPanel(c, FN_OF[cur.kind]);
    st.setState({ panel: null, previewBox: null });
    return;
  }
  st.setState({ panel });
  openFunctionPanel(c, spec(c, panel));
}

/** Close an element function from its own Cancel / Done buttons. */
export function closeElementsFn(c: Controller, kind: ElementsPanel['kind']): void {
  closeFunctionPanel(c, FN_OF[kind]);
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
