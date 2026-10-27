// ui-fn (hooping/roster/font): the name list (LT-22, D-56) and "Make embroidery font" (LT-04) open
// in the function panel (functions/functionPanel.ts) — a drawer over the canvas attached to the
// properties panel — instead of a floating panel / a modal dialog. One function at a time; ✕, Esc
// (focus inside), Done / Cancel close it, the collapse button hides it behind its tab with its values
// kept. Entry points: File menu, palette, Ctrl+Alt+N (name list), the text panel's "Name list…"
// button and the font list's "Make embroidery font" button.

import { FileType, UsersRound } from 'lucide-react';
import type { Controller } from '../store/controller';
import { openFunctionPanel } from '../functions/functionPanel';
import { RosterPanelBody, ROSTER_FN } from './RosterPanel';
import { FontWizardBody, FONT_WIZARD_FN } from './FontWizard';

export { ROSTER_FN, FONT_WIZARD_FN };

/** The name list of the design on show (the row being edited previews on the canvas). */
export function openRosterPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: ROSTER_FN,
    title: (t) => t('lettering.roster.title'),
    icon: <UsersRound size={15} aria-hidden />,
    render: () => <RosterPanelBody />,
    appliesTo: (s) => !!s.design,
  });
}

/** Can this engine convert fonts? (optional on the web: the function is hidden without it) */
export function canMakeFonts(c: Controller): boolean {
  return typeof c.engine.convertFont === 'function';
}

/** "Make embroidery font": licence, the system's file dialog, conversion, review, save. */
export function openFontWizard(c: Controller): void {
  if (!canMakeFonts(c)) return;
  openFunctionPanel(c, {
    id: FONT_WIZARD_FN,
    title: (t) => t('lettering.wizard.title'),
    icon: <FileType size={15} aria-hidden />,
    render: () => <FontWizardBody />,
  });
}
