// The design library view (LB-01 … LB-05, ui-library K3; desktop, `host.library`). Opened from the
// tab bar's Library button, View ▸ Design library or Ctrl+Shift+L. Two modes:
//   side — a column left of the canvas (drag designs onto the canvas to insert them),
//   full — the whole editor area, for browsing and batch work (the tab bar stays).
// Thumbnails load lazily for the tiles on screen; the grid / list is virtualised, so thousands of
// files scroll smoothly. Click / Ctrl+click / Shift+click / arrows select, Enter or double-click
// opens in a tab (D-39), right click or the selection bar: insert, convert, contact sheet, CSV, show
// in folder. The editor store is not touched while browsing.

import { memo, useCallback, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type DragEvent as RDragEvent, type MouseEvent as RMouseEvent } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import * as Popover from '@radix-ui/react-popover';
import * as CM from '@radix-ui/react-context-menu';
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  Check,
  ChevronRight,
  Ellipsis,
  FileImage,
  FileOutput,
  FileSpreadsheet,
  FolderOpen,
  FolderPlus,
  Import,
  LayoutGrid,
  LibraryBig,
  List,
  Maximize2,
  Minimize2,
  RefreshCw,
  Search,
  SlidersHorizontal,
  TriangleAlert,
  X,
  Archive,
  ArchiveRestore,
  FileInput,
  SquareArrowOutUpRight,
  Clock,
} from 'lucide-react';
import type { Hoop, LibraryEntry } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { useShortcut } from '../app/useActions';
import { languageDir } from '../i18n';
import { currentHoop, currentMachine } from '../store/store';
import { formatInt, formatNum } from '../lib/format';
import { IconButton, Segmented, Select, Switch } from '../components/common/controls';
import {
  activeFilterCount,
  COLOR_FILTERS,
  DEFAULT_FILTERS,
  filterEntries,
  folderOf,
  formatsIn,
  gridWindow,
  hoopKey,
  rangeSelect,
  scrollToRow,
  shortFolder,
  sortEntries,
  SORT_KEYS,
  STITCH_FILTERS,
  type ColorFilter,
  type LibraryFilters,
  type SortKey,
  type StitchFilter,
} from './model';
import { libraryApi, libraryStore, setFilters, setLibraryPrefs, SIDE_MAX, SIDE_MIN, useLibrary, type PaneMode, type TileSize } from './state';
import { addFolder, addRecentFolder, closeLibrary, insertEntries, loadRecent, openEntries, RECENT_FOLDER, removeFolder, rescan, reveal, saveContactSheet, saveCsv, setPane } from './ops';
import { useThumbnail } from './thumbs';
import { LIBRARY_DRAG_TYPE } from './install';
import { editImportOptions } from './importOptions';
import { exportBackup, pickRestore } from './backup';

const TILE_PX: Record<TileSize, number> = { s: 104, m: 148, l: 212 };
/** The side view is narrow: two or three columns of small tiles (no size choice there). */
const SIDE_TILE_PX = 100;
const GAP = 10;
const PAD = 10;
const CAPTION = 50;
const LIST_ROW = 44;

// ----- hoops for "fits my hoop" ------------------------------------------------------------------

interface HoopChoice {
  key: string;
  label: string;
  hoop: Hoop;
}

function useHoopChoices(): { choices: HoopChoice[]; current: Hoop | undefined } {
  const { t } = useTranslation();
  const machine = useApp(currentMachine);
  const current = useApp(currentHoop);
  const mine = useApp((s) => s.hoopPrefs.mine);
  const choices = useMemo(() => {
    const size = (h: Hoop) => `${formatNum(h.width, 'en', 0)} × ${formatNum(h.height, 'en', 0)} mm`;
    const out: HoopChoice[] = [];
    const seen = new Set<string>();
    for (const h of machine?.hoops ?? []) {
      out.push({ key: hoopKey('machine', h.id), label: `${h.name} · ${size(h)}`, hoop: h });
      seen.add(h.id);
    }
    for (const h of mine) if (!seen.has(h.id)) out.push({ key: hoopKey('user', h.id), label: `${h.name} · ${size(h)} (${t('library.filters.myHoop')})`, hoop: h });
    return out;
  }, [machine, mine, t]);
  return { choices, current };
}

function resolveHoop(key: string, choices: HoopChoice[], current: Hoop | undefined): Hoop | null {
  if (!key) return null;
  if (key === 'current') return current ?? null;
  return choices.find((x) => x.key === key)?.hoop ?? null;
}

// ----- the pane --------------------------------------------------------------------------------------

/** Mounted inside `.k-main` (KasnakApp); renders nothing on the web or while closed. */
export function LibraryPane() {
  const c = useController();
  const pane = useLibrary((s) => s.pane);
  if (!libraryApi(c) || pane === 'closed') return null;
  return <LibraryView mode={pane} />;
}

function LibraryView({ mode }: { mode: Exclude<PaneMode, 'closed'> }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const locale = i18n.language;
  const entries = useLibrary((s) => s.entries);
  const query = useLibrary((s) => s.query);
  const prefs = useLibrary((s) => s.prefs);
  const scanning = useLibrary((s) => s.scanning);
  const loaded = useLibrary((s) => s.loaded);
  const folders = useLibrary((s) => s.folders);
  // D-73: the recent designs show under "Recent", and by themselves while no folder is watched
  const recent = useLibrary((s) => s.recent);
  const showRecent = prefs.filters.folder === RECENT_FOLDER || folders.length === 0;
  const base = showRecent ? recent : entries;
  const viewFilters = prefs.filters.folder === RECENT_FOLDER ? { ...prefs.filters, folder: '' } : prefs.filters;
  const selectionCount = useLibrary((s) => s.selection.length);
  const dragging = useLibrary((s) => s.dragging);
  const { choices, current } = useHoopChoices();
  const libraryKey = useShortcut('view.library');

  const deferredQuery = useDeferredValue(query);
  const hoop = resolveHoop(prefs.filters.hoop, choices, current);
  const sorted = useMemo(() => sortEntries(base, prefs.sort, prefs.desc), [base, prefs.sort, prefs.desc]);
  const shown = useMemo(() => filterEntries(sorted, deferredQuery, viewFilters, hoop), [sorted, deferredQuery, viewFilters, hoop]);
  const filtered = shown.length !== base.length;
  const tile: TileSize = prefs.tile;
  const layout = mode === 'side' ? 'grid' : prefs.layout;

  // Keys typed in the library stay in the library (the editor's single-key shortcuts don't fire);
  // Ctrl / ⌘ combinations it does not use (save, open, palette, tabs…) and F-keys still work.
  // (Menus and popovers are portals: their keys reach these handlers through React but are not
  // inside the pane's DOM; they handle Escape themselves.)
  const inPane = (e: React.KeyboardEvent) => e.currentTarget.contains(e.target as Node);
  const onKeyDownCapture = (e: React.KeyboardEvent) => {
    if (e.key !== 'Escape' || !inPane(e) || (e.target as HTMLElement).closest('.k-lib-scroll')) return;
    const input = e.target as HTMLInputElement;
    if (input.tagName === 'INPUT' && input.value) return;
    e.preventDefault();
    e.stopPropagation();
    closeLibrary(c);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (/^F\d+$/.test(e.key)) return;
    if (e.ctrlKey || e.metaKey) return;
    e.stopPropagation();
  };

  const countText = filtered
    ? t('library.countOf', { shown: formatInt(shown.length, locale), total: formatInt(base.length, locale) })
    : t('library.count', { count: base.length, n: formatInt(base.length, locale) });

  return (
    <section
      className="k-lib-pane"
      data-mode={mode}
      data-dragging={dragging && mode === 'full' ? '' : undefined}
      aria-label={t('library.title')}
      style={{ '--k-lib-w': `${prefs.width}px` } as CSSProperties}
      onKeyDownCapture={onKeyDownCapture}
      onKeyDown={onKeyDown}
    >
      <header className="k-lib-head">
        <LibraryBig size={16} aria-hidden className="k-lib-head-icon" />
        <h2 className="k-lib-title">{t('library.title')}</h2>
        {mode === 'full' && loaded && base.length > 0 && <span className="k-lib-count">{countText}</span>}
        <div className="k-lib-head-actions">
          <FoldersMenu folders={folders} current={prefs.filters.folder} />
          <IconButton
            label={t('library.rescan')}
            onClick={() => {
              void rescan(c);
              void loadRecent(c);
            }}
            disabled={!!scanning}
          >
            <RefreshCw size={15} aria-hidden className={scanning ? 'k-spin' : undefined} />
          </IconButton>
          <MoreMenu shown={shown} />
          <IconButton label={mode === 'side' ? t('library.expand') : t('library.toSide')} onClick={() => setPane(c, mode === 'side' ? 'full' : 'side')}>
            {mode === 'side' ? <Maximize2 size={15} aria-hidden /> : <Minimize2 size={15} aria-hidden />}
          </IconButton>
          <IconButton label={t('library.close')} shortcut={libraryKey} onClick={() => closeLibrary(c)}>
            <X size={15} aria-hidden />
          </IconButton>
        </div>
      </header>
      <div className="k-lib-toolbar">
        <SearchBox />
        <FiltersPopover entries={base} choices={choices} current={current} folders={folders} />
        <SortControl />
        {mode === 'side' && loaded && base.length > 0 && <span className="k-lib-count side">{countText}</span>}
        {mode === 'full' && (
          <>
            <Segmented
              ariaLabel={t('library.layout')}
              value={prefs.layout}
              options={[
                { value: 'grid', label: <LayoutGrid size={15} aria-hidden />, title: t('library.layoutGrid') },
                { value: 'list', label: <List size={15} aria-hidden />, title: t('library.layoutList') },
              ]}
              onChange={(v) => setLibraryPrefs(c, { layout: v })}
            />
            {prefs.layout === 'grid' && (
              <Segmented<TileSize>
                ariaLabel={t('library.tileSize')}
                value={prefs.tile}
                options={(['s', 'm', 'l'] as const).map((v) => ({ value: v, label: t(`library.tile.${v}`), title: t(`library.tileTitle.${v}`) }))}
                onChange={(v) => setLibraryPrefs(c, { tile: v })}
              />
            )}
          </>
        )}
      </div>
      <FilterChips choices={choices} current={current} />
      {scanning && (
        <div className="k-lib-progress" role="status">
          <div className="k-lib-progress-bar">
            <span style={{ width: scanning.total ? `${Math.round((scanning.done / scanning.total) * 100)}%` : '30%' }} className={scanning.total ? undefined : 'indeterminate'} />
          </div>
          <span>{scanning.total ? t('library.scanning', { done: formatInt(scanning.done, locale), total: formatInt(scanning.total, locale) }) : t('library.scanningStart')}</span>
        </div>
      )}
      {loaded && folders.length === 0 && recent.length > 0 && <RecentFolderOffer path={recent[0].path} />}
      <div className="k-lib-body">
        {!loaded ? null : folders.length === 0 && recent.length === 0 ? (
          <NoFolders />
        ) : showRecent && base.length === 0 ? (
          <div className="k-lib-empty">
            <Clock size={32} aria-hidden />
            <p>{t('library.recentEmpty')}</p>
          </div>
        ) : entries.length === 0 && !scanning && !showRecent ? (
          <div className="k-lib-empty">
            <LibraryBig size={36} aria-hidden />
            <p>{t('library.noDesigns')}</p>
            <button type="button" className="k-btn" onClick={() => void addFolder(c)}>
              <FolderPlus size={15} aria-hidden /> {t('library.addFolder')}
            </button>
          </div>
        ) : shown.length === 0 && base.length > 0 ? (
          <div className="k-lib-empty">
            <Search size={32} aria-hidden />
            <p>{t('library.noMatch')}</p>
            <button
              type="button"
              className="k-btn"
              onClick={() => {
                libraryStore(c).setState({ query: '' });
                setLibraryPrefs(c, { filters: DEFAULT_FILTERS });
              }}
            >
              {t('library.clearFilters')}
            </button>
          </div>
        ) : (
          <Results items={shown} layout={layout} tile={tile} mode={mode} />
        )}
      </div>
      {selectionCount > 0 && <SelectionBar mode={mode} />}
      {mode === 'side' && <ResizeHandle />}
    </section>
  );
}

// ----- header menus ------------------------------------------------------------------------------------

function FoldersMenu({ folders, current }: { folders: string[]; current: string }) {
  const { t } = useTranslation();
  const c = useController();
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger asChild>
        <button type="button" className="k-icon-btn" aria-label={t('library.folders')} title={t('library.folders')}>
          <FolderOpen size={15} aria-hidden />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="k-menu k-lib-menu" align="end" sideOffset={4} collisionPadding={8}>
          <Menu.Label className="k-menu-heading">{t('library.watched')}</Menu.Label>
          <Menu.RadioGroup value={current} onValueChange={(v) => setFilters(c, { folder: v })}>
            {/* D-73: designs opened or saved in Kasnak */}
            {libraryApi(c)?.recent && (
              <Menu.RadioItem className="k-menu-item" value={RECENT_FOLDER} onSelect={(e) => e.preventDefault()}>
                <span className="k-menu-icon">{current === RECENT_FOLDER ? <Check size={15} aria-hidden /> : <Clock size={15} aria-hidden />}</span>
                <span className="k-menu-label">{t('library.recent')}</span>
              </Menu.RadioItem>
            )}
            <Menu.RadioItem className="k-menu-item" value="" onSelect={(e) => e.preventDefault()}>
              <span className="k-menu-icon">{current === '' && <Check size={15} aria-hidden />}</span>
              <span className="k-menu-label">{t('library.allFolders')}</span>
            </Menu.RadioItem>
            {folders.map((f) => (
              <Menu.RadioItem key={f} className="k-menu-item" value={f} title={f} onSelect={(e) => e.preventDefault()}>
                <span className="k-menu-icon">{current === f && <Check size={15} aria-hidden />}</span>
                <span className="k-menu-label">{shortFolder(f)}</span>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
          <Menu.Separator className="k-menu-sep" />
          <Menu.Item className="k-menu-item" onSelect={() => void addFolder(c)}>
            <span className="k-menu-icon">
              <FolderPlus size={15} aria-hidden />
            </span>
            <span className="k-menu-label">{t('library.addFolder')}</span>
          </Menu.Item>
          {folders.length > 0 && (
            <Menu.Sub>
              <Menu.SubTrigger className="k-menu-item">
                <span className="k-menu-icon" />
                <span className="k-menu-label">{t('library.removeFolder')}</span>
                <ChevronRight size={14} aria-hidden className="k-menu-chevron" />
              </Menu.SubTrigger>
              <Menu.Portal>
                <Menu.SubContent className="k-menu" collisionPadding={8}>
                  {folders.map((f) => (
                    <Menu.Item key={f} className="k-menu-item" title={f} onSelect={() => void removeFolder(c, f)}>
                      <span className="k-menu-icon" />
                      <span className="k-menu-label">{shortFolder(f)}</span>
                    </Menu.Item>
                  ))}
                  <Menu.Separator className="k-menu-sep" />
                  <Menu.Label className="k-menu-note">{t('library.removeFolderNote')}</Menu.Label>
                </Menu.SubContent>
              </Menu.Portal>
            </Menu.Sub>
          )}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

/** Paths a command acts on: the selection, else every design shown. */
function targetPaths(c: ReturnType<typeof useController>, shown: readonly LibraryEntry[]): string[] {
  const sel = libraryStore(c).getState().selection;
  return sel.length ? sel : shown.map((e) => e.path);
}

function MoreMenu({ shown }: { shown: readonly LibraryEntry[] }) {
  const { t } = useTranslation();
  const c = useController();
  const selCount = useLibrary((s) => s.selection.length);
  const n = selCount || shown.length;
  const which = selCount ? 'Selected' : 'Shown';
  const item = (icon: React.ReactNode, label: string, run: () => void, disabled = false) => (
    <Menu.Item className="k-menu-item" disabled={disabled} onSelect={run}>
      <span className="k-menu-icon">{icon}</span>
      <span className="k-menu-label">{label}</span>
    </Menu.Item>
  );
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger asChild>
        <button type="button" className="k-icon-btn" aria-label={t('library.more')} title={t('library.more')}>
          <Ellipsis size={15} aria-hidden />
        </button>
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="k-menu k-lib-menu" align="end" sideOffset={4} collisionPadding={8}>
          {item(<FileOutput size={15} aria-hidden />, t(`library.convert${which}`, { count: n }), () => c.openDialog({ kind: 'library', dialog: { type: 'convert', paths: targetPaths(c, shown) } }), !n)}
          {item(<FileImage size={15} aria-hidden />, t(`library.contactSheet${which}`, { count: n }), () => void saveContactSheet(c, targetPaths(c, shown)), !n)}
          {item(
            <FileSpreadsheet size={15} aria-hidden />,
            t(`library.csv${which}`, { count: n }),
            () => {
              const paths = new Set(targetPaths(c, shown));
              void saveCsv(
                c,
                shown.filter((e) => paths.has(e.path)),
              );
            },
            !n,
          )}
          <Menu.Separator className="k-menu-sep" />
          {item(<FileInput size={15} aria-hidden />, t('library.actions.importOptions'), () => editImportOptions(c))}
          <Menu.Separator className="k-menu-sep" />
          {item(<Archive size={15} aria-hidden />, t('library.actions.backup'), () => void exportBackup(c))}
          {item(<ArchiveRestore size={15} aria-hidden />, t('library.actions.restore'), () => void pickRestore(c))}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

// ----- search, filters, sort -----------------------------------------------------------------------

function SearchBox() {
  const { t } = useTranslation();
  const c = useController();
  const query = useLibrary((s) => s.query);
  return (
    <label className="k-lib-search">
      <Search size={14} aria-hidden />
      <input
        type="search"
        value={query}
        aria-label={t('library.search')}
        placeholder={t('library.searchPlaceholder')}
        spellCheck={false}
        onChange={(e) => libraryStore(c).setState({ query: e.target.value })}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') {
            e.preventDefault();
            (e.currentTarget.closest('.k-lib-pane')?.querySelector('.k-lib-scroll') as HTMLElement | null)?.focus();
          }
        }}
      />
    </label>
  );
}

function FiltersPopover({ entries, choices, current, folders }: { entries: readonly LibraryEntry[]; choices: HoopChoice[]; current: Hoop | undefined; folders: string[] }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const filters = useLibrary((s) => s.prefs.filters);
  const formats = useMemo(() => formatsIn(entries), [entries]);
  const count = activeFilterCount(filters);
  const set = (patch: Partial<LibraryFilters>) => setFilters(c, patch);
  const hoopOptions = [
    { value: '', label: t('library.filters.anyHoop') },
    ...(current ? [{ value: 'current', label: t('library.filters.currentHoop', { size: `${formatNum(current.width, i18n.language, 0)} × ${formatNum(current.height, i18n.language, 0)} mm` }) }] : []),
    ...choices.map((h) => ({ value: h.key, label: h.label, group: t('library.filters.hoops') })),
  ];
  return (
    <Popover.Root>
      <Popover.Trigger asChild>
        <button type="button" className={`k-btn small k-lib-filter-btn${count ? ' on' : ''}`} aria-label={t('library.filters.title')}>
          <SlidersHorizontal size={14} aria-hidden />
          <span className="k-lib-btn-text">{t('library.filters.title')}</span>
          {count > 0 && <span className="k-lib-badge">{count}</span>}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-lib-filters" align="start" sideOffset={6} collisionPadding={8}>
          <div className="k-lib-filter-row">
            <span className="k-field-label">{t('library.filters.fits')}</span>
            <Select ariaLabel={t('library.filters.fits')} value={filters.hoop} options={hoopOptions} onChange={(v) => set({ hoop: v })} />
          </div>
          {filters.hoop && (
            <div className="k-lib-filter-row">
              <span className="k-field-label">{t('library.filters.rotate')}</span>
              <Switch checked={filters.rotate} label={t('library.filters.rotate')} onChange={(v) => set({ rotate: v })} />
            </div>
          )}
          {formats.length > 1 && (
            <div className="k-lib-filter-block">
              <span className="k-field-label">{t('library.filters.format')}</span>
              <div className="k-lib-chips" role="group" aria-label={t('library.filters.format')}>
                {formats.map((f) => {
                  const on = filters.formats.includes(f.ext);
                  return (
                    <button
                      key={f.ext}
                      type="button"
                      className={`k-lib-chip${on ? ' on' : ''}`}
                      aria-pressed={on}
                      onClick={() => set({ formats: on ? filters.formats.filter((x) => x !== f.ext) : [...filters.formats, f.ext] })}
                    >
                      {f.ext.toUpperCase()} <span className="k-muted">{formatInt(f.count, i18n.language)}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
          <div className="k-lib-filter-block">
            <span className="k-field-label">{t('library.filters.colors')}</span>
            <Segmented<ColorFilter> ariaLabel={t('library.filters.colors')} value={filters.colors} options={COLOR_FILTERS.map((v) => ({ value: v, label: t(`library.filters.colorOpt.${v}`) }))} onChange={(v) => set({ colors: v })} />
          </div>
          <div className="k-lib-filter-row">
            <span className="k-field-label">{t('library.filters.stitches')}</span>
            <Select<StitchFilter>
              ariaLabel={t('library.filters.stitches')}
              value={filters.stitches}
              options={STITCH_FILTERS.map((v) => ({
                value: v,
                label: v === 'any' ? t('library.filters.anyStitches') : v === 'more' ? t('library.filters.moreStitches', { n: formatInt(50000, i18n.language) }) : t('library.filters.upToStitches', { n: formatInt(Number(v), i18n.language) }),
              }))}
              onChange={(v) => set({ stitches: v })}
            />
          </div>
          {folders.length > 1 && (
            <div className="k-lib-filter-row">
              <span className="k-field-label">{t('library.filters.folder')}</span>
              <Select ariaLabel={t('library.filters.folder')} value={filters.folder} options={[{ value: '', label: t('library.allFolders') }, ...folders.map((f) => ({ value: f, label: shortFolder(f) }))]} onChange={(v) => set({ folder: v })} />
            </div>
          )}
          <div className="k-lib-filter-foot">
            <button type="button" className="k-btn ghost small" disabled={!count} onClick={() => setLibraryPrefs(c, { filters: DEFAULT_FILTERS })}>
              {t('library.filters.reset')}
            </button>
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function FilterChips({ choices, current }: { choices: HoopChoice[]; current: Hoop | undefined }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const f = useLibrary((s) => s.prefs.filters);
  const chips: { key: string; label: string; clear: Partial<LibraryFilters> }[] = [];
  if (f.hoop) {
    const h = resolveHoop(f.hoop, choices, current);
    const size = h ? `${formatNum(h.width, i18n.language, 0)} × ${formatNum(h.height, i18n.language, 0)} mm` : '?';
    chips.push({ key: 'hoop', label: t(f.rotate ? 'library.chips.fitsTurned' : 'library.chips.fits', { size }), clear: { hoop: '' } });
  }
  if (f.formats.length) chips.push({ key: 'formats', label: f.formats.map((x) => x.toUpperCase()).join(', '), clear: { formats: [] } });
  if (f.colors !== 'any') chips.push({ key: 'colors', label: t(`library.chips.colors.${f.colors}`), clear: { colors: 'any' } });
  if (f.stitches !== 'any')
    chips.push({
      key: 'stitches',
      label: f.stitches === 'more' ? t('library.filters.moreStitches', { n: formatInt(50000, i18n.language) }) : t('library.filters.upToStitches', { n: formatInt(Number(f.stitches), i18n.language) }),
      clear: { stitches: 'any' },
    });
  if (f.folder) chips.push({ key: 'folder', label: shortFolder(f.folder), clear: { folder: '' } });
  if (!chips.length) return null;
  return (
    <div className="k-lib-active" role="group" aria-label={t('library.filters.active')}>
      {chips.map((ch) => (
        <span key={ch.key} className="k-lib-active-chip">
          {ch.label}
          <button type="button" aria-label={t('library.filters.remove', { name: ch.label })} onClick={() => setFilters(c, ch.clear)}>
            <X size={12} aria-hidden />
          </button>
        </span>
      ))}
    </div>
  );
}

function SortControl() {
  const { t } = useTranslation();
  const c = useController();
  const sort = useLibrary((s) => s.prefs.sort);
  const desc = useLibrary((s) => s.prefs.desc);
  return (
    <div className="k-lib-sort">
      <Select<SortKey> ariaLabel={t('library.sortBy')} value={sort} options={SORT_KEYS.map((k) => ({ value: k, label: t(`library.sort.${k}`) }))} onChange={(v) => setLibraryPrefs(c, { sort: v, desc: v === 'modified' })} />
      <button
        type="button"
        className="k-icon-btn"
        aria-label={desc ? t('library.descending') : t('library.ascending')}
        title={desc ? t('library.descending') : t('library.ascending')}
        onClick={() => setLibraryPrefs(c, { desc: !desc })}
      >
        {desc ? <ArrowDownWideNarrow size={15} aria-hidden /> : <ArrowUpNarrowWide size={15} aria-hidden />}
      </button>
    </div>
  );
}

// ----- results (virtualised) ---------------------------------------------------------------------------

function Results({ items, layout, tile, mode }: { items: readonly LibraryEntry[]; layout: 'grid' | 'list'; tile: TileSize; mode: 'side' | 'full' }) {
  const { t } = useTranslation();
  const c = useController();
  const st = libraryStore(c);
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [scrollTop, setScrollTop] = useState(0);
  const selection = useLibrary((s) => s.selection);
  const focus = useLibrary((s) => s.focus);
  const selected = useMemo(() => new Set(selection), [selection]);
  const raf = useRef(0);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setSize({ width: el.clientWidth, height: el.clientHeight });
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => () => cancelAnimationFrame(raf.current), []);

  // jsdom / not yet laid out: assume a typical size so tests and the first frame render tiles.
  const width = size.width || (mode === 'side' ? 340 : 960);
  const height = size.height || 640;
  const win = gridWindow({ width, height, scrollTop, count: items.length, minTile: mode === 'side' ? SIDE_TILE_PX : TILE_PX[tile], gap: GAP, pad: PAD, caption: CAPTION, fixedRow: layout === 'list' ? LIST_ROW : undefined });
  const order = useMemo(() => items.map((e) => e.path), [items]);
  const indexOf = useMemo(() => new Map(order.map((p, i) => [p, i])), [order]);
  const focusIndex = focus ? (indexOf.get(focus) ?? -1) : -1;

  const select = useCallback(
    (path: string, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => {
      const s = st.getState();
      if (e.shiftKey) {
        const range = rangeSelect(order, s.anchor, path);
        const sel = e.ctrlKey || e.metaKey ? [...new Set([...s.selection, ...range])] : range;
        st.setState({ selection: sel, focus: path });
      } else if (e.ctrlKey || e.metaKey) {
        const sel = s.selection.includes(path) ? s.selection.filter((p) => p !== path) : [...s.selection, path];
        st.setState({ selection: sel, anchor: path, focus: path });
      } else st.setState({ selection: [path], anchor: path, focus: path });
    },
    [order, st],
  );

  const reveal = (index: number) => {
    const el = ref.current;
    if (!el) return;
    const row = Math.floor(index / win.cols);
    const next = scrollToRow(row, win.rowHeight, PAD, el.scrollTop, el.clientHeight || height);
    if (next !== null) {
      el.scrollTop = next;
      setScrollTop(next);
    }
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    const n = order.length;
    if (!n) return;
    const mod = e.ctrlKey || e.metaKey;
    const i = focusIndex;
    const perPage = Math.max(1, Math.floor((ref.current?.clientHeight || height) / win.rowHeight)) * win.cols;
    let next: number | null = null;
    switch (e.key) {
      case 'ArrowRight':
        next = layout === 'list' ? null : Math.min(n - 1, i + 1);
        break;
      case 'ArrowLeft':
        next = layout === 'list' ? null : Math.max(0, i - 1);
        break;
      case 'ArrowDown':
        next = i < 0 ? 0 : Math.min(n - 1, i + win.cols);
        break;
      case 'ArrowUp':
        next = i < 0 ? 0 : Math.max(0, i - win.cols);
        break;
      case 'Home':
        next = 0;
        break;
      case 'End':
        next = n - 1;
        break;
      case 'PageDown':
        next = Math.min(n - 1, Math.max(0, i) + perPage);
        break;
      case 'PageUp':
        next = Math.max(0, i - perPage);
        break;
      case 'Enter': {
        e.preventDefault();
        e.stopPropagation();
        const sel = st.getState().selection;
        const paths = sel.length ? sel : focus ? [focus] : [];
        if (paths.length) void openEntries(c, paths);
        return;
      }
      case ' ':
        if (focus) {
          e.preventDefault();
          select(focus, { shiftKey: false, ctrlKey: true, metaKey: false });
        }
        return;
      case 'a':
      case 'A':
        if (mod) {
          e.preventDefault();
          e.stopPropagation();
          st.setState({ selection: order.slice() });
        }
        return;
      case 'Escape':
        e.stopPropagation();
        if (st.getState().selection.length) st.setState({ selection: [] });
        else closeLibrary(c);
        return;
      default:
        return;
    }
    if (next === null || next < 0) return;
    e.preventDefault();
    const path = order[next];
    if (e.shiftKey) select(path, { shiftKey: true, ctrlKey: mod, metaKey: false });
    else if (mod) st.setState({ focus: path });
    else select(path, { shiftKey: false, ctrlKey: false, metaKey: false });
    reveal(next);
  };

  const onDragStart = useCallback(
    (e: RDragEvent, path: string) => {
      const sel = st.getState().selection;
      const paths = sel.includes(path) ? sel : [path];
      e.dataTransfer.setData(LIBRARY_DRAG_TYPE, JSON.stringify({ paths }));
      e.dataTransfer.setData('text/plain', paths.join('\n'));
      e.dataTransfer.effectAllowed = 'copy';
      // Let the drag start before the full view turns see-through (changing it now can cancel the drag).
      setTimeout(() => st.setState({ dragging: true }), 0);
    },
    [st],
  );

  const onContextMenu = (e: RMouseEvent) => {
    const tileEl = (e.target as HTMLElement).closest<HTMLElement>('[data-path]');
    const path = tileEl?.dataset.path;
    if (path && !st.getState().selection.includes(path)) st.setState({ selection: [path], anchor: path, focus: path });
  };

  const visible: { entry: LibraryEntry; index: number }[] = [];
  for (let r = win.first; r <= win.last; r++) {
    for (let col = 0; col < win.cols; col++) {
      const index = r * win.cols + col;
      if (index >= items.length) break;
      visible.push({ entry: items[index], index });
    }
  }

  return (
    <>
      {layout === 'list' && <ListHeader />}
      <CM.Root modal={false}>
        <CM.Trigger asChild>
          <div
            ref={ref}
            className={`k-lib-scroll ${layout}`}
            role="listbox"
            aria-multiselectable
            aria-label={t('library.designs')}
            aria-activedescendant={focusIndex >= 0 ? `k-lib-opt-${focusIndex}` : undefined}
            tabIndex={0}
            onScroll={(e) => {
              const top = e.currentTarget.scrollTop;
              cancelAnimationFrame(raf.current);
              raf.current = requestAnimationFrame(() => setScrollTop(top));
            }}
            onKeyDown={onKeyDown}
            onContextMenu={onContextMenu}
            onClick={(e) => {
              if (e.target === e.currentTarget) st.setState({ selection: [] });
            }}
            onFocus={() => {
              if (focusIndex < 0 && order.length) st.setState({ focus: order[0] });
            }}
          >
            <div className="k-lib-space" style={{ height: win.height }}>
              {visible.map(({ entry, index }) => {
                const row = Math.floor(index / win.cols);
                const col = index % win.cols;
                // (plain numbers, so memoised tiles that stay on screen don't re-render while scrolling)
                const box =
                  layout === 'list'
                    ? { y: PAD + row * win.rowHeight, x: PAD, w: win.tile, h: win.rowHeight - 2 }
                    : { y: PAD + row * win.rowHeight, x: PAD + col * (win.tile + GAP), w: win.tile, h: win.tile + CAPTION };
                return layout === 'list' ? (
                  <Row key={entry.path} entry={entry} index={index} total={items.length} {...box} selected={selected.has(entry.path)} focused={index === focusIndex} onSelect={select} onDragStart={onDragStart} />
                ) : (
                  <Tile key={entry.path} entry={entry} index={index} total={items.length} {...box} selected={selected.has(entry.path)} focused={index === focusIndex} small={win.tile < 120} onSelect={select} onDragStart={onDragStart} />
                );
              })}
            </div>
          </div>
        </CM.Trigger>
        <CM.Portal>
          <ItemMenu />
        </CM.Portal>
      </CM.Root>
    </>
  );
}

interface ItemProps {
  entry: LibraryEntry;
  index: number;
  total: number;
  x: number;
  y: number;
  w: number;
  h: number;
  selected: boolean;
  focused: boolean;
  onSelect: (path: string, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => void;
  onDragStart: (e: RDragEvent, path: string) => void;
}

function useItemHandlers(p: ItemProps) {
  const c = useController();
  return {
    id: `k-lib-opt-${p.index}`,
    role: 'option' as const,
    'aria-selected': p.selected,
    'aria-setsize': p.total,
    'aria-posinset': p.index + 1,
    'data-path': p.entry.path,
    draggable: true,
    style: { top: p.y, left: p.x, width: p.w, height: p.h } as CSSProperties,
    onClick: (e: RMouseEvent) => p.onSelect(p.entry.path, e),
    onDoubleClick: () => void openEntries(c, [p.entry.path]),
    onDragStart: (e: RDragEvent) => p.onDragStart(e, p.entry.path),
    onDragEnd: () => libraryStore(c).setState({ dragging: false }),
  };
}

function Thumb({ entry, size }: { entry: LibraryEntry; size?: number }) {
  const url = useThumbnail(entry);
  return (
    <span className={`k-lib-thumb${url === undefined ? ' loading' : ''}`} style={size ? { width: size, height: size } : undefined}>
      {url ? <img src={url} alt="" draggable={false} decoding="async" /> : url === null ? <span className="k-lib-thumb-none">{entry.ext.toUpperCase()}</span> : null}
    </span>
  );
}

function sizeText(e: LibraryEntry, locale: string): string {
  return e.width_mm === null || e.height_mm === null ? '' : `${formatNum(e.width_mm, locale, 0)} × ${formatNum(e.height_mm, locale, 0)} mm`;
}

function Dots({ entry, max }: { entry: LibraryEntry; max: number }) {
  const shown = entry.threads.slice(0, max);
  const more = entry.threads.length - shown.length;
  return (
    <span className="k-lib-dots" aria-hidden>
      {shown.map((th, i) => (
        <span key={i} className="k-lib-dot" style={{ background: th.color }} title={th.name} />
      ))}
      {more > 0 && <span className="k-lib-more">+{more}</span>}
    </span>
  );
}

const Tile = memo(function Tile(p: ItemProps & { small: boolean }) {
  const { t, i18n } = useTranslation();
  const h = useItemHandlers(p);
  const e = p.entry;
  const stitches = e.stitch_count === null ? '' : t('library.stitchesShort', { n: formatInt(e.stitch_count, i18n.language) });
  const meta = [sizeText(e, i18n.language), stitches].filter(Boolean).join(' · ');
  const label = [e.name, e.ext.toUpperCase(), meta, e.color_count !== null ? t('library.colorsCount', { count: e.color_count }) : '', e.error ? t('library.unreadable') : ''].filter(Boolean).join(', ');
  return (
    <div {...h} aria-label={label} title={e.error ? `${e.path}\n${e.error}` : e.path} className={`k-lib-tile${p.selected ? ' selected' : ''}${p.focused ? ' focused' : ''}${p.small ? ' small' : ''}`}>
      <span className="k-lib-tile-img">
        <Thumb entry={e} />
        <span className="k-lib-fmt">{e.ext.toUpperCase()}</span>
        {e.error && <TriangleAlert size={16} className="k-lib-err" aria-hidden />}
      </span>
      <span className="k-lib-name">{e.name}</span>
      <span className="k-lib-meta">{meta || ' '}</span>
      <Dots entry={e} max={p.small ? 6 : 10} />
    </div>
  );
});

const Row = memo(function Row(p: ItemProps) {
  const { t, i18n } = useTranslation();
  const h = useItemHandlers(p);
  const e = p.entry;
  const date = (() => {
    const d = Date.parse(e.modified);
    return Number.isFinite(d) ? new Intl.DateTimeFormat(i18n.language, { dateStyle: 'medium' }).format(d) : '';
  })();
  return (
    <div {...h} aria-label={`${e.name}, ${e.ext.toUpperCase()}`} title={e.error ? `${e.path}\n${e.error}` : e.path} className={`k-lib-row${p.selected ? ' selected' : ''}${p.focused ? ' focused' : ''}`}>
      <Thumb entry={e} size={34} />
      <span className="k-lib-col name">
        <span className="k-lib-name">{e.name}</span>
        {e.error && <TriangleAlert size={14} className="k-lib-err-inline" aria-label={t('library.unreadable')} />}
      </span>
      <span className="k-lib-col fmt">{e.ext.toUpperCase()}</span>
      <span className="k-lib-col size">{sizeText(e, i18n.language)}</span>
      <span className="k-lib-col num">{e.stitch_count === null ? '' : formatInt(e.stitch_count, i18n.language)}</span>
      <span className="k-lib-col colors">
        <Dots entry={e} max={8} />
      </span>
      <span className="k-lib-col date">{date}</span>
      <span className="k-lib-col folder" title={folderOf(e.path)}>
        {shortFolder(folderOf(e.path))}
      </span>
    </div>
  );
});

function ListHeader() {
  const { t } = useTranslation();
  const c = useController();
  const sort = useLibrary((s) => s.prefs.sort);
  const desc = useLibrary((s) => s.prefs.desc);
  const col = (key: SortKey | null, cls: string, label: string) =>
    key ? (
      <button
        type="button"
        className={`k-lib-col ${cls}${sort === key ? ' sorted' : ''}`}
        aria-sort={sort === key ? (desc ? 'descending' : 'ascending') : undefined}
        onClick={() => setLibraryPrefs(c, sort === key ? { desc: !desc } : { sort: key, desc: key === 'modified' })}
      >
        {label}
        {sort === key && (desc ? <ArrowDownWideNarrow size={12} aria-hidden /> : <ArrowUpNarrowWide size={12} aria-hidden />)}
      </button>
    ) : (
      <span className={`k-lib-col ${cls}`}>{label}</span>
    );
  return (
    <div className="k-lib-list-head" role="presentation">
      <span className="k-lib-col thumb" />
      {col('name', 'name', t('library.sort.name'))}
      {col('format', 'fmt', t('library.sort.format'))}
      {col('size', 'size', t('library.sort.size'))}
      {col('stitches', 'num', t('library.sort.stitches'))}
      {col('colors', 'colors', t('library.sort.colors'))}
      {col('modified', 'date', t('library.sort.modified'))}
      {col(null, 'folder', t('library.folder'))}
    </div>
  );
}

// ----- selection actions ------------------------------------------------------------------------------

function ItemMenu() {
  const { t } = useTranslation();
  const c = useController();
  const count = useLibrary((s) => s.selection.length);
  const sel = () => libraryStore(c).getState().selection;
  const entriesOf = (paths: string[]) => {
    const set = new Set(paths);
    return libraryStore(c)
      .getState()
      .entries.filter((e) => set.has(e.path));
  };
  const item = (icon: React.ReactNode, label: string, run: () => void, shortcut?: string) => (
    <CM.Item className="k-menu-item" onSelect={run}>
      <span className="k-menu-icon">{icon}</span>
      <span className="k-menu-label">{label}</span>
      {shortcut && <span className="k-menu-shortcut">{shortcut}</span>}
    </CM.Item>
  );
  if (!count) return null;
  return (
    <CM.Content className="k-menu k-lib-menu" collisionPadding={8}>
      {item(<SquareArrowOutUpRight size={15} aria-hidden />, t('library.openN', { count }), () => void openEntries(c, sel()), 'Enter')}
      {item(<Import size={15} aria-hidden />, t('library.insertN', { count }), () => void insertEntries(c, sel()))}
      <CM.Separator className="k-menu-sep" />
      {item(<FileOutput size={15} aria-hidden />, t('library.convertSelected', { count }), () => c.openDialog({ kind: 'library', dialog: { type: 'convert', paths: sel() } }))}
      {item(<FileImage size={15} aria-hidden />, t('library.contactSheetSelected', { count }), () => void saveContactSheet(c, sel()))}
      {item(<FileSpreadsheet size={15} aria-hidden />, t('library.csvSelected', { count }), () => void saveCsv(c, entriesOf(sel())))}
      <CM.Separator className="k-menu-sep" />
      {item(<FolderOpen size={15} aria-hidden />, t('library.showInFolder'), () => void reveal(c, sel()[0]))}
    </CM.Content>
  );
}

function SelectionBar({ mode }: { mode: 'side' | 'full' }) {
  const { t } = useTranslation();
  const c = useController();
  const selection = useLibrary((s) => s.selection);
  const count = selection.length;
  const compact = mode === 'side';
  const entriesOf = () => {
    const set = new Set(selection);
    return libraryStore(c)
      .getState()
      .entries.filter((e) => set.has(e.path));
  };
  const btn = (icon: React.ReactNode, label: string, run: () => void, primary = false) =>
    compact ? (
      <IconButton label={label} tipSide="top" onClick={run} className={primary ? 'k-lib-primary' : undefined}>
        {icon}
      </IconButton>
    ) : (
      <button type="button" className={`k-btn small${primary ? ' primary' : ''}`} onClick={run}>
        {icon}
        {label}
      </button>
    );
  return (
    <footer className="k-lib-selbar" role="toolbar" aria-label={t('library.selectionActions')}>
      <span className="k-lib-selcount">{t('library.selected', { count })}</span>
      <div className="k-lib-selbtns">
        {btn(<SquareArrowOutUpRight size={14} aria-hidden />, t('library.open'), () => void openEntries(c, selection), true)}
        {btn(<Import size={14} aria-hidden />, t('library.insert'), () => void insertEntries(c, selection))}
        {btn(<FileOutput size={14} aria-hidden />, t('library.convert'), () => c.openDialog({ kind: 'library', dialog: { type: 'convert', paths: selection } }))}
        {btn(<FileImage size={14} aria-hidden />, t('library.contactSheet'), () => void saveContactSheet(c, selection))}
        {btn(<FileSpreadsheet size={14} aria-hidden />, t('library.csvList'), () => void saveCsv(c, entriesOf()))}
        {btn(<FolderOpen size={14} aria-hidden />, t('library.showInFolder'), () => void reveal(c, selection[0]))}
        <IconButton label={t('library.clearSelection')} tipSide="top" onClick={() => libraryStore(c).setState({ selection: [] })}>
          <X size={14} aria-hidden />
        </IconButton>
      </div>
    </footer>
  );
}

/** D-73: offer to watch the folder of the newest recent design, in one click. */
function RecentFolderOffer({ path }: { path: string }) {
  const { t } = useTranslation();
  const c = useController();
  const folder = path.replace(/[\\/][^\\/]*$/, '');
  if (!folder || !libraryApi(c)?.addRecentFolder) return null;
  return (
    <div className="k-lib-offer" role="note">
      <FolderPlus size={16} aria-hidden />
      <p title={folder}>
        <strong>{shortFolder(folder)}</strong> · {t('library.addRecentFolderHint')}
      </p>
      <button type="button" className="k-btn small primary" onClick={() => void addRecentFolder(c, folder)}>
        {t('library.addRecentFolder', { folder: shortFolder(folder) })}
      </button>
    </div>
  );
}

function NoFolders() {
  const { t } = useTranslation();
  const c = useController();
  return (
    <div className="k-lib-empty">
      <FolderPlus size={36} aria-hidden />
      <h3>{t('library.welcomeTitle')}</h3>
      <p>{t('library.welcomeText')}</p>
      <button type="button" className="k-btn primary" onClick={() => void addFolder(c)}>
        <FolderPlus size={15} aria-hidden /> {t('library.addFolder')}
      </button>
    </div>
  );
}

/** Drag the right edge of the side view to resize it. */
function ResizeHandle() {
  const { t } = useTranslation();
  const c = useController();
  const width = useLibrary((s) => s.prefs.width);
  const rtl = useApp((s) => languageDir(s.language) === 'rtl'); // D-116: the pane sits on the right, its edge on its left
  const drag = useRef<{ x: number; w: number } | null>(null);
  return (
    <div
      className="k-lib-resize"
      role="separator"
      aria-orientation="vertical"
      aria-label={t('library.resize')}
      aria-valuemin={SIDE_MIN}
      aria-valuemax={SIDE_MAX}
      aria-valuenow={width}
      tabIndex={0}
      onPointerDown={(e) => {
        drag.current = { x: e.clientX, w: width };
        (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (d) setLibraryPrefs(c, { width: d.w + (e.clientX - d.x) * (rtl ? -1 : 1) });
      }}
      onPointerUp={(e) => {
        drag.current = null;
        (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
      }}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
          e.preventDefault();
          setLibraryPrefs(c, { width: width + (e.key === (rtl ? 'ArrowLeft' : 'ArrowRight') ? 20 : -20) });
        }
      }}
    />
  );
}
