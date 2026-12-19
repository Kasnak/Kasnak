// The system menu bar (desktop on macOS): the same menus as the top bar's, built from the action
// registry, so labels, languages, shortcuts and greyed-out items stay in step. The top bar hides its
// own menus when the host shows these (`HostApi.appMenu`).

import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { AppMenuItem, AppMenuSection, AppMenuWords } from '@kasnak/engine-api';
import { useController } from '../../app/context';
import type { Action } from '../../app/actions';
import { useActions } from '../../app/useActions';
import type { AppState } from '../../store/store';
import type { Controller } from '../../store/controller';
import { DECORATE_SECTIONS } from './DecorateMenu';
import { EDIT_IDS, FILE_IDS, HELP_IDS } from './TopBar';

/** In the macOS app menu (Kasnak ▸ About, Settings), not in Help. */
const APP_IDS = ['help.about', '-', 'help.settings'];

/** The system's own Cut / Copy / Paste: text fields and the page's clipboard events need them. */
const NATIVE: Record<string, 'cut' | 'copy' | 'paste'> = { 'edit.cut': 'cut', 'edit.copy': 'copy', 'edit.paste': 'paste' };

/** On/off items of the View menu and where their state lives. */
const CHECKS: Record<string, (s: AppState) => boolean> = {
  'view.realistic': (s) => s.renderMode === 'realistic',
  'view.jumps': (s) => s.showJumps,
  'view.grid': (s) => s.showGrid,
  'view.rulers': (s) => s.showRulers,
  'view.sequence': (s) => s.sequenceOpen,
  'view.snap': (s) => s.snapPrefs.enabled,
  'view.smartGuides': (s) => s.snapPrefs.smart,
};

const VIEW_IDS = [
  'view.realistic', 'view.jumps', 'view.grid', 'view.rulers', 'view.sequence', '-',
  'view.finalLook', 'view.productPreview', '-',
  'view.zoomIn', 'view.zoomOut', 'view.fit', 'view.zoom100', 'view.zoomSelection', 'view.zoomHoop', 'view.previous', '-',
  'arrange.hooping', 'view.hoopTemplate', '-',
  'view.snap', 'view.smartGuides', 'view.centreGuides', 'view.clearGuides', 'view.trueSize',
];

/** Text-editing commands: in a text field they edit the text, as in every Mac app. */
const TEXT_COMMANDS: Record<string, string> = { 'edit.undo': 'undo', 'edit.redo': 'redo', 'edit.selectAll': 'selectAll' };

/** Items for `ids` ('-' = separator): unknown ids are left out, separators never double up. */
function items(ids: string[], actions: Action[], s: AppState, t: (key: string) => string): AppMenuItem[] {
  const out: AppMenuItem[] = [];
  for (const id of ids) {
    if (id === '-') {
      if (out.length && out[out.length - 1].kind !== 'separator') out.push({ kind: 'separator' });
      continue;
    }
    const a = actions.find((x) => x.id === id);
    if (!a) continue;
    if (NATIVE[id]) {
      out.push({ kind: 'native', item: NATIVE[id], label: t(a.label) });
      continue;
    }
    out.push({
      kind: 'action',
      id,
      label: a.dynamicLabel ? a.dynamicLabel(s) : t(a.label),
      enabled: a.enabled ? a.enabled(s) : true,
      checked: CHECKS[id]?.(s),
      keys: a.keys?.[0],
    });
  }
  while (out.length && out[out.length - 1].kind === 'separator') out.pop();
  return out;
}

/** The app menu's items and the menus after it, as the top bar shows them. */
export function buildAppMenu(
  actions: Action[],
  s: AppState,
  t: (key: string) => string,
): { app: AppMenuItem[]; menus: AppMenuSection[] } {
  const group = (g: string) => actions.filter((a) => a.group === g).map((a) => a.id);
  const decorate = new Set(DECORATE_SECTIONS.flat());
  const arrange = group('arrange').filter((id) => !decorate.has(id));
  const arrangeIds = [...arrange.slice(0, 6), '-', ...arrange.slice(6)];
  const menus: AppMenuSection[] = [
    { label: t('menu.file'), items: items(FILE_IDS, actions, s, t) },
    { label: t('menu.edit'), items: items(EDIT_IDS, actions, s, t) },
    { label: t('menu.arrange'), items: items(arrangeIds, actions, s, t) },
    { label: t('menu.shape'), items: items(group('shape'), actions, s, t) },
    { label: t('menu.decorate'), items: items(DECORATE_SECTIONS.flatMap((ids) => [...ids, '-']), actions, s, t) },
    { label: t('menu.view'), items: items(VIEW_IDS, actions, s, t) },
    { label: t('menu.help'), items: items(HELP_IDS.filter((id) => !APP_IDS.includes(id)), actions, s, t) },
  ];
  return { app: items(APP_IDS, actions, s, t), menus: menus.filter((m) => m.items.length > 0) };
}

function isTextField(el: Element | null): boolean {
  const e = el as HTMLElement | null;
  if (!e || !e.tagName) return false;
  if (e.isContentEditable || e.tagName === 'TEXTAREA') return true;
  return e.tagName === 'INPUT' && !['checkbox', 'radio', 'range', 'button', 'color'].includes((e as HTMLInputElement).type);
}

/** Run a menu bar choice: text commands go to a focused text field; nothing runs under a dialog. */
export function runAppMenuAction(c: Controller, actions: Action[], id: string): void {
  if (TEXT_COMMANDS[id] && isTextField(document.activeElement)) {
    document.execCommand(TEXT_COMMANDS[id]);
    return;
  }
  const s = c.store.getState();
  const a = actions.find((x) => x.id === id);
  if (!a || (a.enabled && !a.enabled(s))) return;
  // Dialogs keep their own keys and cover the in-window menus; the menu bar follows that.
  if (s.dialog && id !== 'help.about') return;
  a.run();
}

/** Keep the system menu bar in step with the actions and the language (desktop on macOS). */
export function useAppMenu(): void {
  const c = useController();
  const { t, i18n } = useTranslation();
  const actions = useActions();
  const appMenu = c.root.host.appMenu;
  const latest = useRef(actions);
  latest.current = actions;
  const shown = useRef('');

  useEffect(() => {
    if (!appMenu) return;
    const words: AppMenuWords = {
      services: t('appMenu.services'),
      hide: t('appMenu.hide'),
      hideOthers: t('appMenu.hideOthers'),
      showAll: t('appMenu.showAll'),
      quit: t('appMenu.quit'),
      window: t('appMenu.window'),
      minimize: t('appMenu.minimize'),
      zoom: t('appMenu.zoom'),
      fullscreen: t('appMenu.fullscreen'),
    };
    const update = () => {
      const { app, menus } = buildAppMenu(latest.current, c.store.getState(), t);
      // Rebuild only when something shown changed (labels, enabled, checked, keys).
      const key = JSON.stringify([app, menus, words]);
      if (key === shown.current) return;
      shown.current = key;
      void appMenu
        .set(app, menus, words, (id) => runAppMenuAction(c, latest.current, id))
        .catch((e) => console.error('[kasnak] menu bar', e));
    };
    update();
    let pending = 0;
    const unsubscribe = c.store.subscribe(() => {
      // Many store changes per gesture: one rebuild per frame at most.
      if (pending) return;
      pending = requestAnimationFrame(() => {
        pending = 0;
        update();
      });
    });
    return () => {
      unsubscribe();
      if (pending) cancelAnimationFrame(pending);
    };
  }, [c, appMenu, t, i18n.language, actions]);
}
