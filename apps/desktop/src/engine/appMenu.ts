// The macOS menu bar (HostApi.appMenu): the UI's menus as native ones. The structure (items, order,
// shortcuts) is rebuilt only when it changes; labels, greyed-out and ticked states are updated in
// place, so a new selection or "Undo Move" costs a few calls, not a new menu bar.

import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from '@tauri-apps/api/menu';
import type { AppMenuApi, AppMenuItem, AppMenuSection, AppMenuWords } from '@kasnak/engine-api';

/** Is this the desktop app on a Mac? */
export function isMacDesktop(): boolean {
  return /mac/i.test(globalThis.navigator?.platform ?? '');
}

const NAMED: Record<string, string> = {
  arrowleft: 'ArrowLeft',
  arrowright: 'ArrowRight',
  arrowup: 'ArrowUp',
  arrowdown: 'ArrowDown',
  delete: 'Delete',
  backspace: 'Backspace',
  tab: 'Tab',
  space: 'Space',
  enter: 'Enter',
  escape: 'Escape',
  home: 'Home',
  end: 'End',
};

/**
 * The menu accelerator of a registry combo ('mod+shift+z' → 'CmdOrCtrl+Shift+Z'), or undefined.
 * Only combos with ⌘ or a function key: plain letters (tool keys) would be taken from text fields.
 * No punctuation: the menu names a key by its place, so ⌘, showed as ⌘Ö on a Turkish keyboard
 * (those shortcuts still work through the app's own key handling).
 */
export function accelerator(combo: string | undefined): string | undefined {
  if (!combo || combo === '+' || combo.endsWith('++')) return undefined;
  const parts = combo.split('+');
  const key = parts.pop() ?? '';
  const mods = parts.map((m) => ({ mod: 'CmdOrCtrl', shift: 'Shift', alt: 'Alt' })[m]);
  if (mods.some((m) => !m)) return undefined;
  const fkey = /^f([1-9]|1[0-9]|2[0-4])$/.test(key);
  if (!mods.includes('CmdOrCtrl') && !fkey) return undefined;
  const name = fkey ? key.toUpperCase() : /^[a-z0-9]$/.test(key) ? key.toUpperCase() : NAMED[key];
  return name ? [...mods, name].join('+') : undefined;
}

type Live = MenuItem | CheckMenuItem;

/** What makes a new menu bar necessary: kinds, ids, shortcuts and order (not labels or states). */
function structure(app: AppMenuItem[], menus: AppMenuSection[]): string {
  const shape = (items: AppMenuItem[]) =>
    items.map((i) => (i.kind === 'action' ? `${i.id}|${i.keys ?? ''}|${i.checked === undefined ? '' : 'c'}` : i.kind === 'native' ? i.item : '-'));
  return JSON.stringify([shape(app), menus.map((m) => shape(m.items))]);
}

export function createAppMenu(): AppMenuApi {
  let built = '';
  let bar: Menu | null = null;
  let resources: { close(): Promise<void> }[] = [];
  let live = new Map<string, { item: Live; label: string; enabled: boolean; checked?: boolean }>();
  let sections: Submenu[] = [];
  let sectionLabels: string[] = [];
  let run: (id: string) => void = () => undefined;
  let queue: Promise<void> = Promise.resolve();

  async function make(i: AppMenuItem): Promise<MenuItem | CheckMenuItem | PredefinedMenuItem> {
    if (i.kind === 'separator') return PredefinedMenuItem.new({ item: 'Separator' });
    if (i.kind === 'native') return PredefinedMenuItem.new({ item: i.item === 'cut' ? 'Cut' : i.item === 'copy' ? 'Copy' : 'Paste', text: i.label });
    const base = { id: i.id, text: i.label, enabled: i.enabled, action: () => run(i.id) };
    const accel = accelerator(i.keys);
    const create = (a?: string) =>
      i.checked === undefined ? MenuItem.new({ ...base, accelerator: a }) : CheckMenuItem.new({ ...base, checked: i.checked, accelerator: a });
    // A shortcut the system refuses must not cost the item.
    const item = await create(accel).catch(() => create(undefined));
    live.set(i.id, { item, label: i.label, enabled: i.enabled, checked: i.checked });
    return item;
  }

  async function makeAll(items: AppMenuItem[]) {
    const out = [];
    for (const i of items) out.push(await make(i));
    resources.push(...out);
    return out;
  }

  async function rebuild(app: AppMenuItem[], menus: AppMenuSection[], words: AppMenuWords) {
    const old = resources;
    resources = [];
    live = new Map();
    const appItems = await makeAll(app);
    const system = await Promise.all([
      PredefinedMenuItem.new({ item: 'Separator' }),
      PredefinedMenuItem.new({ item: 'Services', text: words.services }),
      PredefinedMenuItem.new({ item: 'Separator' }),
      PredefinedMenuItem.new({ item: 'Hide', text: words.hide }),
      PredefinedMenuItem.new({ item: 'HideOthers', text: words.hideOthers }),
      PredefinedMenuItem.new({ item: 'ShowAll', text: words.showAll }),
      PredefinedMenuItem.new({ item: 'Separator' }),
      PredefinedMenuItem.new({ item: 'Quit', text: words.quit }),
    ]);
    resources.push(...system);
    const appMenu = await Submenu.new({ text: 'Kasnak', items: [...appItems, ...system] });
    sections = [];
    for (const m of menus) sections.push(await Submenu.new({ text: m.label, items: await makeAll(m.items) }));
    sectionLabels = menus.map((m) => m.label);
    const windowItems = await Promise.all([
      PredefinedMenuItem.new({ item: 'Minimize', text: words.minimize }),
      PredefinedMenuItem.new({ item: 'Maximize', text: words.zoom }),
      PredefinedMenuItem.new({ item: 'Separator' }),
      PredefinedMenuItem.new({ item: 'Fullscreen', text: words.fullscreen }),
    ]);
    resources.push(...windowItems);
    const windowMenu = await Submenu.new({ text: words.window, items: windowItems });
    resources.push(appMenu, ...sections, windowMenu);
    // Window before Help, as on every Mac (Help is the last of the UI's menus).
    const help = sections[sections.length - 1];
    const next = await Menu.new({ items: [appMenu, ...sections.slice(0, -1), windowMenu, ...(help ? [help] : [])] });
    await next.setAsAppMenu();
    await windowMenu.setAsWindowsMenuForNSApp().catch(() => undefined);
    if (help) await help.setAsHelpMenuForNSApp().catch(() => undefined);
    const previous = bar;
    bar = next;
    await previous?.close().catch(() => undefined);
    for (const r of old) await r.close().catch(() => undefined);
  }

  /** Same structure: only labels, greyed-out and ticked states that changed. */
  async function refresh(app: AppMenuItem[], menus: AppMenuSection[]) {
    for (const i of [...app, ...menus.flatMap((m) => m.items)]) {
      if (i.kind !== 'action') continue;
      const l = live.get(i.id);
      if (!l) continue;
      if (l.label !== i.label) await l.item.setText(i.label);
      if (l.enabled !== i.enabled) await l.item.setEnabled(i.enabled);
      if (i.checked !== undefined && l.checked !== i.checked) await (l.item as CheckMenuItem).setChecked(i.checked);
      live.set(i.id, { item: l.item, label: i.label, enabled: i.enabled, checked: i.checked });
    }
    for (let k = 0; k < menus.length; k++) {
      if (sectionLabels[k] !== menus[k].label) await sections[k]?.setText(menus[k].label);
    }
    sectionLabels = menus.map((m) => m.label);
  }

  return {
    set(app, menus, words, onAction) {
      run = onAction;
      // One update at a time, in order; the last one wins.
      queue = queue
        .catch(() => undefined)
        .then(async () => {
          const shape = structure(app, menus) + JSON.stringify(words);
          if (shape !== built) {
            await rebuild(app, menus, words);
            built = shape;
          } else {
            await refresh(app, menus);
          }
        });
      return queue;
    },
  };
}
