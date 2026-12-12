// Tab bar above the canvas (D-39): one tab per open document. Click switches, × / middle click
// closes, drag reorders, "+" opens a new tab; right click: close others, duplicate, copy the
// whole design to a new tab, open the containing folder (D-71). When the tabs don't fit, the strip
// scrolls and a menu lists all.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as CM from '@radix-ui/react-context-menu';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { ChevronDown, FolderOpen, Plus, X } from 'lucide-react';
import { useApp, useAppShallow, useController } from '../../app/context';
// ui-shell (CU-03): tooltips follow custom shortcuts
import { useShortcut } from '../../app/useActions';
import { documentName, isDirty, type TabInfo } from '../../store/store';
// ui-library (K3): Library button (LB-01), "Import options" of a tab opened from a machine file (IO-07)
import { FileInput } from 'lucide-react';
import { editTabImport, ImportChip, LibraryTabButton, useActiveImport } from '../../library';
// D-71: "Open containing folder" (desktop)
import { reveal } from '../../library/ops';
import { libraryApi } from '../../library/state';

export function TabBar() {
  const c = useController();
  if (!c.tabsSupported) return null;
  return <Tabs />;
}

function Tabs() {
  const { t } = useTranslation();
  const c = useController();
  const stored = useApp((s) => s.tabs);
  const active = useApp((s) => s.activeTab);
  // The active tab's name, dirty dot and path are live.
  const live = useAppShallow((s) => ({ title: documentName(s, t('app.untitled')), dirty: isDirty(s), path: s.file.path }));
  const tabs: TabInfo[] = stored.map((x) => (x.id === active ? { ...x, ...live } : x));

  const stripRef = useRef<HTMLDivElement>(null);
  const [overflow, setOverflow] = useState(false);
  const drag = useRef<{ id: string; x: number; moved: boolean } | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const closeKey = useShortcut('file.closeTab');
  const newKey = useShortcut('file.newTab');
  const dragEnded = useRef(false);
  const activeImport = useActiveImport();
  // Explorer can show a saved design's file (desktop); the web has no folders.
  const canReveal = !!libraryApi(c) || !!c.root.host.revealPath;

  // Overflow: scroll strip + "all tabs" menu.
  useLayoutEffect(() => {
    const el = stripRef.current;
    if (!el) return;
    const check = () => setOverflow(el.scrollWidth > el.clientWidth + 1);
    check();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [tabs.length]);

  // Keep the active tab visible.
  useEffect(() => {
    const el = tabElement(stripRef.current, active);
    el?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [active, tabs.length]);

  const onPointerDown = (e: React.PointerEvent, id: string) => {
    if (e.button !== 0) return;
    drag.current = { id, x: e.clientX, moved: false };
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    const strip = stripRef.current;
    if (!d || !strip) return;
    if (!d.moved && Math.abs(e.clientX - d.x) < 5) return;
    if (!d.moved) {
      d.moved = true;
      setDragging(d.id);
    }
    // Live reorder: the dragged tab takes the slot under the pointer.
    const items = [...strip.querySelectorAll<HTMLElement>('[data-tab-id]')];
    const from = items.findIndex((el) => el.dataset.tabId === d.id);
    let to = items.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return e.clientX < r.left + r.width / 2;
    });
    if (to < 0) to = items.length - 1;
    else if (to > from) to -= 1;
    if (to !== from) c.moveTab(d.id, to);
  };
  const onPointerUp = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    setDragging(null);
    (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
    // A drag ends without switching tabs (the click that follows is ignored).
    dragEnded.current = !!d?.moved;
  };

  return (
    <div className={`k-tabbar${overflow ? ' overflow' : ''}`}>
      <LibraryTabButton />
      <div
        className="k-tabs"
        role="tablist"
        aria-label={t('tabs.label')}
        ref={stripRef}
        onWheel={(e) => {
          if (stripRef.current && Math.abs(e.deltaY) > Math.abs(e.deltaX)) stripRef.current.scrollLeft += e.deltaY;
        }}
      >
        {tabs.map((tab, i) => (
          <CM.Root key={tab.id} modal={false}>
            <CM.Trigger asChild>
              <div
                className={`k-tab${tab.id === active ? ' active' : ''}${dragging === tab.id ? ' dragging' : ''}`}
                data-tab-id={tab.id}
                onAuxClick={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    void c.closeTab(tab.id);
                  }
                }}
                onMouseDown={(e) => {
                  if (e.button === 1) e.preventDefault(); // no autoscroll
                }}
              >
                {renaming === tab.id ? (
                  <input
                    className="k-tab-rename"
                    autoFocus
                    aria-label={t('tabs.rename')}
                    defaultValue={tab.title}
                    onFocus={(e) => e.currentTarget.select()}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === 'Enter') e.currentTarget.blur();
                      if (e.key === 'Escape') setRenaming(null);
                    }}
                    onBlur={(e) => {
                      const v = e.currentTarget.value.trim();
                      setRenaming(null);
                      if (v && v !== tab.title) void c.renameTab(tab.id, v);
                    }}
                  />
                ) : (
                <button
                  type="button"
                  role="tab"
                  className="k-tab-main"
                  title={`${tab.path ?? tab.title} — ${t('tabs.renameHint')}`}
                  onDoubleClick={() => setRenaming(tab.id)}
                  aria-selected={tab.id === active}
                  tabIndex={tab.id === active ? 0 : -1}
                  onPointerDown={(e) => onPointerDown(e, tab.id)}
                  onPointerMove={onPointerMove}
                  onPointerUp={onPointerUp}
                  onClick={() => {
                    if (dragEnded.current) dragEnded.current = false;
                    else void c.activateTab(tab.id);
                  }}
                  onKeyDown={(e) => {
                    const n = tabs.length;
                    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                      e.preventDefault();
                      const next = tabs[(i + (e.key === 'ArrowRight' ? 1 : -1) + n) % n];
                      void c.activateTab(next.id).then(() => tabElement(stripRef.current, next.id)?.querySelector<HTMLElement>('[role=tab]')?.focus());
                    } else if (e.key === 'Delete') {
                      e.preventDefault();
                      void c.closeTab(tab.id);
                    } else if (e.key === 'F2') {
                      e.preventDefault();
                      setRenaming(tab.id);
                    }
                  }}
                >
                  <span className="k-tab-title">{tab.title}</span>
                  {tab.dirty && (
                    <span className="k-tab-dirty" role="img" aria-label={t('tabs.unsaved')}>
                      •
                    </span>
                  )}
                </button>
                )}
                <button
                  type="button"
                  className="k-tab-close"
                  aria-label={t('tabs.closeX', { name: tab.title })}
                  title={closeKey ? `${t('tabs.close')} (${closeKey})` : t('tabs.close')}
                  onClick={() => void c.closeTab(tab.id)}
                >
                  <X size={13} aria-hidden />
                </button>
              </div>
            </CM.Trigger>
            <CM.Portal>
              <CM.Content className="k-menu" collisionPadding={8}>
                <CM.Item className="k-menu-item" onSelect={() => void c.closeTab(tab.id)}>
                  <span className="k-menu-icon" />
                  <span className="k-menu-label">{t('tabs.close')}</span>
                  {closeKey && <span className="k-menu-shortcut">{closeKey}</span>}
                </CM.Item>
                <CM.Item className="k-menu-item" disabled={tabs.length < 2} onSelect={() => void c.closeOtherTabs(tab.id)}>
                  <span className="k-menu-icon" />
                  <span className="k-menu-label">{t('tabs.closeOthers')}</span>
                </CM.Item>
                <CM.Item className="k-menu-item" onSelect={() => setRenaming(tab.id)}>
                  <span className="k-menu-icon" />
                  <span className="k-menu-label">{t('tabs.rename')}</span>
                  <span className="k-menu-shortcut">F2</span>
                </CM.Item>
                <CM.Separator className="k-menu-sep" />
                <CM.Item className="k-menu-item" onSelect={() => void c.duplicateTab(tab.id)}>
                  <span className="k-menu-icon" />
                  <span className="k-menu-label">{t('tabs.duplicate')}</span>
                </CM.Item>
                <CM.Item className="k-menu-item" onSelect={() => void c.copyDesignToNewTab(tab.id)}>
                  <span className="k-menu-icon" />
                  <span className="k-menu-label">{t('tabs.copyDesign')}</span>
                </CM.Item>
                {canReveal && (
                  <>
                    <CM.Separator className="k-menu-sep" />
                    <CM.Item className="k-menu-item" disabled={!tab.path} onSelect={() => tab.path && void reveal(c, tab.path)}>
                      <span className="k-menu-icon">
                        <FolderOpen size={15} aria-hidden />
                      </span>
                      <span className="k-menu-label">{t('tabs.openFolder')}</span>
                      {!tab.path && <span className="k-menu-shortcut">{t('tabs.notSaved')}</span>}
                    </CM.Item>
                  </>
                )}
                {tab.id === active && activeImport && (
                  <CM.Item className="k-menu-item" onSelect={() => editTabImport(c)}>
                    <span className="k-menu-icon">
                      <FileInput size={15} aria-hidden />
                    </span>
                    <span className="k-menu-label">{t('library.import.chipMenu')}</span>
                  </CM.Item>
                )}
              </CM.Content>
            </CM.Portal>
          </CM.Root>
        ))}
      </div>
      {overflow && (
        <Menu.Root modal={false}>
          <Menu.Trigger asChild>
            <button type="button" className="k-icon-btn k-tabs-all" aria-label={t('tabs.all')} title={t('tabs.all')}>
              <ChevronDown size={15} aria-hidden />
            </button>
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Content className="k-menu" align="end" collisionPadding={8}>
              {tabs.map((tab) => (
                <Menu.Item key={tab.id} className="k-menu-item" onSelect={() => void c.activateTab(tab.id)}>
                  <span className="k-menu-icon">{tab.dirty ? '•' : ''}</span>
                  <span className={`k-menu-label${tab.id === active ? ' k-strong' : ''}`}>{tab.title}</span>
                </Menu.Item>
              ))}
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
      )}
      <button type="button" className="k-icon-btn k-tab-new" aria-label={t('tabs.new')} title={newKey ? `${t('tabs.new')} (${newKey})` : t('tabs.new')} onClick={() => void c.newTab()}>
        <Plus size={15} aria-hidden />
      </button>
      <ImportChip />
    </div>
  );
}

function tabElement(strip: HTMLElement | null, id: string): HTMLElement | undefined {
  return [...(strip?.querySelectorAll<HTMLElement>('[data-tab-id]') ?? [])].find((el) => el.dataset.tabId === id);
}
