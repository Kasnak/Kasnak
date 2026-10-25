// LB-07 / LB-08: the element library, docked in the right column. Categories, search (EN + TR,
// accents folded), vector previews; click inserts at the view centre (frames: around the
// selection; monogram layouts: the designer), drag onto the canvas inserts at the drop point;
// "⋯" menu: insert, frame the selection, put on a key, rename / delete (my elements); my elements
// are saved from the selection; the keys section lists what is on Alt+1 … Alt+0.

import { useDeferredValue, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { BookmarkPlus, ChevronRight, Ellipsis, Search, X } from 'lucide-react';
import { CATEGORIES, CATEGORY_NAMES, searchElements } from '@kasnak/elements';
import { useApp, useController } from '../app/context';
import { IconButton, SwitchRow } from '../components/common/controls';
import { allItems, findItem, insertItem, itemName, type ElementItem } from './insert';
import { itemPreview } from './previews';
import { elementsStore, KEY_SLOTS, useElements, useElementsShallow, type KeySlot, type LibraryCategory } from './state';
import { openFrame, openLibrary, openPanel, slotKeyLabel } from './actions';
import { setPanelPrefs } from './prefs';
import { assignKey, removeElement } from './userElements';
import type { Controller } from '../store/controller';

/** Drag data type of element tiles: JSON `{ id: string }`. */
export const ELEMENT_DRAG_TYPE = 'application/x-kasnak-element';

/** What a click on a tile does. */
export function activateItem(c: Controller, item: ElementItem): void {
  if (item.layout) {
    openPanel(c, { kind: 'monogram', layout: item.layout });
    return;
  }
  if (item.frame && c.store.getState().selection.length > 0) {
    openFrame(c, item.frame);
    return;
  }
  void insertItem(c, item);
}

export function ElementsDock() {
  const open = useElements((s) => s.open);
  return open ? <ElementsPanel /> : null;
}

function ElementsPanel() {
  const { t } = useTranslation();
  const c = useController();
  const lang = useApp((s) => s.language);
  const { query, category, mono, mine } = useElementsShallow((s) => ({ query: s.query, category: s.category, mono: s.mono, mine: s.mine }));
  const hasSel = useApp((s) => s.selection.length > 0);
  const deferred = useDeferredValue(query);
  const items = allItems(mine);
  const shown = useMemo(() => searchElements(category === 'all' ? items : items.filter((i) => i.category === category), deferred), [items, category, deferred]);
  const cats: LibraryCategory[] = ['all', ...CATEGORIES, 'mine'];
  const catLabel = (k: LibraryCategory) => (k === 'all' ? t('elements.panel.all') : k === 'mine' ? t('elements.panel.mine') : CATEGORY_NAMES[k][lang === 'tr' ? 'tr' : 'en']);
  return (
    <section
      className="k-el-panel"
      aria-label={t('elements.panel.title')}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          openLibrary(c, false);
        }
      }}
    >
      <header className="k-el-head">
        <h3>{t('elements.panel.title')}</h3>
        <IconButton label={t('elements.panel.close')} onClick={() => openLibrary(c, false)}>
          <X size={16} />
        </IconButton>
      </header>
      <label className="k-el-search">
        <Search size={14} aria-hidden />
        <input
          type="search"
          className="k-input"
          placeholder={t('elements.panel.search')}
          aria-label={t('elements.panel.search')}
          value={query}
          onChange={(e) => elementsStore(c).setState({ query: e.target.value })}
        />
      </label>
      <div className="k-el-cats" role="group" aria-label={t('elements.panel.title')}>
        {cats.map((k) => (
          <button key={k} type="button" className={`k-el-cat${category === k ? ' on' : ''}`} aria-pressed={category === k} onClick={() => setPanelPrefs(c, { category: k })}>
            {catLabel(k)}
          </button>
        ))}
      </div>
      <div className="k-el-grid" role="list">
        {shown.map((item) => (
          <Tile key={item.id} item={item} />
        ))}
        {!shown.length && <p className="k-el-empty">{category === 'mine' && !query ? t('elements.panel.mineEmpty') : t('elements.panel.empty', { query })}</p>}
      </div>
      <footer className="k-el-foot">
        <SwitchRow checked={mono} onChange={(v) => setPanelPrefs(c, { mono: v })} label={t('elements.panel.useActive')} hint={t('elements.panel.useActiveHint')} />
        <button type="button" className="k-btn small block" disabled={!hasSel} onClick={() => openPanel(c, { kind: 'save' })}>
          <BookmarkPlus size={14} aria-hidden />
          {t('elements.panel.save')}
        </button>
      </footer>
      <KeysSection />
    </section>
  );
}

function Tile({ item }: { item: ElementItem }) {
  const { t } = useTranslation();
  const c = useController();
  const lang = useApp((s) => s.language);
  const keys = useElements((s) => s.keys);
  useApp((s) => s.shortcutOverrides);
  const name = itemName(item, lang);
  const slots = KEY_SLOTS.filter((k) => keys[k] === item.id);
  const hint = item.layout ? t('elements.panel.monogramHint') : item.frame ? t('elements.panel.frameHint') : t('elements.panel.tileHint');
  return (
    <div className="k-el-tile" role="listitem">
      <button
        type="button"
        className="k-el-tile-main"
        title={`${name} — ${hint}`}
        draggable={!item.layout}
        onDragStart={(e) => {
          e.dataTransfer.setData(ELEMENT_DRAG_TYPE, JSON.stringify({ id: item.id }));
          e.dataTransfer.effectAllowed = 'copy';
        }}
        onClick={() => activateItem(c, item)}
      >
        <img className="k-el-pv" src={itemPreview(item)} alt="" draggable={false} />
        <span className="k-el-name">{name}</span>
        {slots.length > 0 && <kbd className="k-kbd k-el-slot">{slotKeyLabel(c, slots[0])}</kbd>}
      </button>
      <Menu.Root modal={false}>
        <Menu.Trigger className="k-el-more" aria-label={t('elements.panel.more', { name })}>
          <Ellipsis size={14} aria-hidden />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Content className="k-menu" align="end" sideOffset={4} collisionPadding={8}>
            {item.layout ? (
              <Menu.Item className="k-menu-item" onSelect={() => openPanel(c, { kind: 'monogram', layout: item.layout! })}>
                <span className="k-menu-label">{t('elements.panel.openDesigner')}</span>
              </Menu.Item>
            ) : (
              <Menu.Item className="k-menu-item" onSelect={() => void insertItem(c, item)}>
                <span className="k-menu-label">{t('elements.panel.insert')}</span>
              </Menu.Item>
            )}
            {item.frame && (
              <Menu.Item className="k-menu-item" onSelect={() => openFrame(c, item.frame)}>
                <span className="k-menu-label">{t('elements.panel.aroundSelection')}</span>
              </Menu.Item>
            )}
            <Menu.Sub>
              <Menu.SubTrigger className="k-menu-item">
                <span className="k-menu-label">{t('elements.panel.putOnKey')}</span>
                <ChevronRight size={14} aria-hidden className="k-menu-chevron" />
              </Menu.SubTrigger>
              <Menu.Portal>
                <Menu.SubContent className="k-menu" collisionPadding={8}>
                  {KEY_SLOTS.map((slot) => (
                    <Menu.Item key={slot} className="k-menu-item" onSelect={() => putOnKey(c, slot, item)}>
                      <span className="k-menu-label">{keyChoiceLabel(c, keys[slot], lang, t('elements.panel.keyFree'))}</span>
                      <span className="k-menu-shortcut">{slotKeyLabel(c, slot)}</span>
                    </Menu.Item>
                  ))}
                </Menu.SubContent>
              </Menu.Portal>
            </Menu.Sub>
            {item.mine && (
              <>
                <Menu.Separator className="k-menu-sep" />
                <Menu.Item className="k-menu-item" onSelect={() => openPanel(c, { kind: 'save', renameId: item.id })}>
                  <span className="k-menu-label">{t('elements.panel.rename')}</span>
                </Menu.Item>
                <Menu.Item className="k-menu-item" onSelect={() => removeElement(c, item.id)}>
                  <span className="k-menu-label">{t('elements.panel.delete')}</span>
                </Menu.Item>
              </>
            )}
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
    </div>
  );
}

function keyChoiceLabel(c: Controller, id: string | undefined, lang: string, free: string): string {
  const item = id ? findItem(c, id) : undefined;
  return item ? itemName(item, lang) : free;
}

function putOnKey(c: Controller, slot: KeySlot, item: ElementItem): void {
  assignKey(c, slot, item.id);
  c.toast('success', c.t('elements.keys.assigned', { name: itemName(item, c.store.getState().language), key: slotKeyLabel(c, slot) }));
}

function KeysSection() {
  const { t } = useTranslation();
  const c = useController();
  const lang = useApp((s) => s.language);
  const keys = useElements((s) => s.keys);
  useElements((s) => s.mine);
  useApp((s) => s.shortcutOverrides);
  return (
    <details className="k-el-keys">
      <summary>{t('elements.keys.title')}</summary>
      <p className="k-el-hint">{t('elements.keys.hint')}</p>
      <ul>
        {KEY_SLOTS.map((slot) => {
          const id = keys[slot];
          const item = id ? findItem(c, id) : undefined;
          const key = slotKeyLabel(c, slot);
          return (
            <li key={slot}>
              <kbd className="k-kbd">{key}</kbd>
              <span className={item ? '' : 'k-el-muted'}>{item ? itemName(item, lang) : t('elements.keys.none')}</span>
              {id && (
                <IconButton label={t('elements.keys.clear', { key })} className="k-el-clear" onClick={() => assignKey(c, slot, null)}>
                  <X size={13} />
                </IconButton>
              )}
            </li>
          );
        })}
      </ul>
    </details>
  );
}
