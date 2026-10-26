// ui-fixes (owner report 2026-10-26): function triggers, installed once per app by KasnakApp:
//   - selecting the source of a link shows the linked copies (decor/functions.tsx);
//   - starting the envelope tool (Shift+E, menus) shows the envelope's options.

import type { Controller } from '../store/controller';
import { installLinkAutoOpen } from '../decor/functions';
import { ENVELOPE_FN, openEnvelopePanel } from '../lettering/EnvelopePanel';
import { functionPanelStore } from './functionPanel';

export function installFunctions(c: Controller): () => void {
  functionPanelStore(c);
  const offLinks = installLinkAutoOpen(c);
  const offTool = c.store.subscribe((s, prev) => {
    if (s.tool === prev.tool || s.tool !== 'envelope') return;
    if (functionPanelStore(c).getState().current?.id !== ENVELOPE_FN) openEnvelopePanel(c);
  });
  return () => {
    offLinks();
    offTool();
  };
}
