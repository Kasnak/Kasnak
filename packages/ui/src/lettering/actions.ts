// ui-lettering (K4) commands for the registry (app/actions.ts): menus, command palette, custom
// shortcuts (CU-03) and the quick strip (CU-05) all see them. Every document change is one undo step.

import { CaseSensitive, FileType, Omega, Rainbow, RotateCcw, SquareDashedBottom, Type, Unlink, UsersRound } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { canConvertText, canToggleGuide, convertTextToObjects, resetLetters, singleObject, singleText, toggleGuide } from './commands';
import { canEnvelope } from './envelope';
import { placeholders } from './roster';
// ui-fn (hooping/roster/font): the name list and the font wizard open in the function panel
import { openFontWizard, openRosterPanel } from './functions';
import { selectedObjects } from '../store/store';

const hasLetterOverrides = (s: AppState) => {
  const o = singleText(s);
  return !!(o && o.shape.type === 'text' && o.shape.glyph_overrides?.length);
};

/** Ask the text panel to open one of its pickers (font list, symbols) for the selected text. */
export function openTextPicker(c: Controller, which: 'font' | 'symbols'): void {
  c.store.setState({ focusField: `lettering:${which}` });
}

export function createLetteringActions(c: Controller): Action[] {
  const e = c.engine;
  return [
    // ----- letters (LT-10) and envelopes (LT-11, AR-21) -----
    { id: 'edit.adjustLetters', group: 'edit', label: 'lettering.actions.adjustLetters', icon: CaseSensitive, keys: ['shift+l'], enabled: (s) => !!singleText(s), run: () => c.setTool('letters') },
    {
      id: 'edit.resetLetters',
      group: 'edit',
      label: 'lettering.actions.resetLetters',
      icon: RotateCcw,
      enabled: hasLetterOverrides,
      run: () => {
        const o = singleText(c.store.getState());
        if (o) void resetLetters(c, o.id, null);
      },
    },
    {
      id: 'edit.envelope',
      group: 'edit',
      label: 'lettering.actions.envelope',
      icon: Rainbow,
      keys: ['shift+e'],
      enabled: (s) => {
        const o = singleObject(s);
        return !!o && canEnvelope(o);
      },
      run: () => c.setTool('envelope'),
    },
    // ----- fonts and characters (LT-02, LT-16, LT-04) -----
    { id: 'edit.chooseFont', group: 'edit', label: 'lettering.actions.chooseFont', icon: Type, keys: ['mod+shift+f'], enabled: (s) => !!singleText(s), run: () => openTextPicker(c, 'font') },
    { id: 'edit.insertSymbol', group: 'edit', label: 'lettering.actions.insertSymbol', icon: Omega, enabled: (s) => !!singleText(s), run: () => openTextPicker(c, 'symbols') },
    { id: 'file.makeFont', group: 'file', label: 'lettering.actions.makeFont', icon: FileType, available: typeof e.convertFont === 'function', run: () => openFontWizard(c) },
    // ----- convert (LT-18) -----
    { id: 'edit.textToObjects', group: 'edit', label: 'lettering.actions.textToObjects', icon: Unlink, keys: ['mod+alt+t'], available: typeof e.textToObjects === 'function', enabled: (s) => canConvertText(c, s), run: () => void convertTextToObjects(c) },
    // ----- guides (OS-13) -----
    {
      id: 'edit.toggleGuide',
      group: 'edit',
      label: 'lettering.actions.toggleGuide',
      icon: SquareDashedBottom,
      keys: ['mod+alt+g'],
      enabled: canToggleGuide,
      dynamicLabel: (s) => {
        const sel = selectedObjects(s);
        return c.t(sel.length && sel.every((o) => o.guide) ? 'lettering.actions.makeStitched' : 'lettering.actions.makeGuide');
      },
      run: () => void toggleGuide(c),
    },
    // ----- personalisation (LT-22) -----
    {
      id: 'file.roster',
      group: 'file',
      label: 'lettering.actions.roster',
      icon: UsersRound,
      keys: ['mod+alt+n'],
      enabled: (s) => !!s.design && (placeholders(s.design).length > 0 || !!singleText(s) || (s.design.roster?.rows.length ?? 0) > 0),
      run: () => openRosterPanel(c),
    },
  ];
}

/**
 * Break apart (AR-14) also takes text: through "convert to objects" (LT-18). Wraps ui-arrange's
 * action in place (its own behaviour for shapes is unchanged).
 */
export function extendBreakApart(list: Action[], c: Controller): void {
  const i = list.findIndex((a) => a.id === 'shape.breakApart');
  if (i < 0 || typeof c.engine.textToObjects !== 'function') return;
  const base = list[i];
  const textOnly = (s: AppState) => selectedObjects(s).length > 0 && selectedObjects(s).every((o) => o.shape.type === 'text');
  list[i] = {
    ...base,
    available: true,
    enabled: (s) => (textOnly(s) ? canConvertText(c, s) : base.available !== false && (base.enabled ? base.enabled(s) : true)),
    run: () => (textOnly(c.store.getState()) ? void convertTextToObjects(c) : base.run()),
  };
}
