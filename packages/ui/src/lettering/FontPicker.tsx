// Font picker (LT-02): every font shows the user's own text, grouped (script, serif, sans, block,
// small), favourites first, my fonts and fonts on this computer. Hover or arrow keys preview the
// font live on the canvas; a click / Enter applies it (one undo step); Esc goes back.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ChevronDown, FilePlus2, Star } from 'lucide-react';
import type { FontInfo, KObject, Polyline } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { canHover, coarsePointer, openWithoutKeyboard } from '../app/device';
import type { Mutator } from '../components/panels/useObjectEdit';
import { applyFont, FONT_CATEGORIES, fontCategory, fontFromKey, fontKey, fontName, loadFontInfo, prettyFontName, toggleFavourite, type FontCategory } from './fonts';
import { fontPreviews, previewText } from './probe';
import { fontScript, scriptLabel, scriptSample, SCRIPTS, textScripts, type Script } from './scripts';
import { OutlinePreview } from './controls';
import { scratchAvailable } from './scratch';
import { formatNum } from '../lib/format';
// ui-fn (hooping/roster/font): the font wizard opens in the function panel
import { openFontWizard } from './functions';

export interface FontRow {
  key: string;
  name: string;
  /** 'builtin' | 'mine' | 'design' | 'system' */
  source: 'builtin' | 'mine' | 'design' | 'system';
  category: FontCategory;
  /** Built-in font for Chinese, Japanese or Korean. */
  script?: Script | null;
  info?: FontInfo | null;
}

type Filter = 'all' | 'favourites' | FontCategory | Script | 'mine' | 'system';

/**
 * Rows of the picker for the given filter and search (favourites first, then by name). Fonts for
 * Chinese, Japanese and Korean show in their own groups, and first for a text in that language.
 */
export function fontRows(all: FontRow[], filter: Filter, query: string, favourites: string[], text = ''): FontRow[] {
  const q = query.trim().toLowerCase();
  const fav = new Set(favourites);
  const scripts = textScripts(text);
  const fits = (r: FontRow) => !!r.script && scripts.has(r.script);
  const elsewhere = (r: FontRow) => !!r.script && !fits(r) && !fav.has(r.key) && !q;
  return all
    .filter((r) => {
      if (q && !r.name.toLowerCase().includes(q)) return false;
      switch (filter) {
        case 'all':
          return (r.source !== 'system' || fav.has(r.key) || !!q) && !elsewhere(r);
        case 'favourites':
          return fav.has(r.key);
        case 'mine':
          return r.source === 'mine' || r.source === 'design';
        case 'system':
          return r.source === 'system';
        case 'chinese':
        case 'japanese':
        case 'korean':
        case 'arabic':
        case 'hebrew':
        case 'thai':
        case 'hindi':
          return r.script === filter;
        default:
          return r.category === filter && !elsewhere(r) && (r.source !== 'system' || !!q || fav.has(r.key));
      }
    })
    .sort((a, b) => Number(fav.has(b.key)) - Number(fav.has(a.key)) || Number(fits(b)) - Number(fits(a)) || sourceRank(a) - sourceRank(b) || a.name.localeCompare(b.name));
}

const sourceRank = (r: FontRow) => (r.source === 'design' ? 0 : r.source === 'mine' ? 1 : r.source === 'builtin' ? 2 : 3);

// Previews are kept per text and font for the session.
const previewCache = new Map<string, Polyline[] | null>();

export function FontPicker({ obj, preview, cancel }: { obj: KObject; preview: (m: Mutator) => void; cancel: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const fonts = useApp((s) => s.fonts);
  const lettering = useApp((s) => s.lettering);
  const design = useApp((s) => s.design);
  const focusField = useApp((s) => s.focusField);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const [infos, setInfos] = useState<Record<string, FontInfo | null>>({});
  const [, setTick] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const previewing = useRef(false);
  const hoverTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // "Choose font…" (palette, Ctrl+Shift+F) opens the list.
  useEffect(() => {
    if (focusField === 'lettering:font') {
      setOpen(true);
      c.store.setState({ focusField: null });
    }
  }, [focusField, c]);

  const curKey = spec ? fontKey(spec.font) : '';
  const all = useMemo<FontRow[]>(() => {
    const rows: FontRow[] = [];
    const seen = new Set<string>();
    const add = (r: FontRow) => {
      if (seen.has(r.key)) return;
      seen.add(r.key);
      rows.push(r);
    };
    // Embedded fonts used in this design (my fonts already embedded, fonts of opened files).
    for (const o of design?.objects ?? []) {
      if (o.shape.type === 'text' && o.shape.font.source === 'embedded') {
        const f = o.shape.font;
        const mine = lettering.myFonts.find((m) => m.asset === f.asset);
        add({ key: fontKey(f), name: fontName(f, lettering.myFonts), source: 'design', category: fontCategory(mine?.name ?? f.asset) });
      }
    }
    for (const m of lettering.myFonts) if (!m.asset || !seen.has(`e:${m.asset}`)) add({ key: `m:${m.id}`, name: m.name, source: 'mine', category: fontCategory(m.name) });
    for (const b of fonts.builtin) add({ key: `b:${b}`, name: prettyFontName(b), source: 'builtin', category: fontCategory(b, infos[`b:${b}`]), script: fontScript(b) });
    for (const s of fonts.system) add({ key: `s:${s}`, name: s, source: 'system', category: fontCategory(s) });
    if (spec && !seen.has(curKey)) add({ key: curKey, name: fontName(spec.font, lettering.myFonts), source: spec.font.source === 'system' ? 'system' : spec.font.source === 'builtin' ? 'builtin' : 'design', category: fontCategory(fontName(spec.font)) });
    return rows.map((r) => ({ ...r, info: infos[r.key] }));
  }, [fonts, lettering.myFonts, design, infos, spec, curKey]);

  const rows = useMemo(() => fontRows(all, filter, query, lettering.favourites, spec?.text), [all, filter, query, lettering.favourites, spec?.text]);
  const userText = previewText(spec?.text, t('lettering.fonts.sample'));
  // A font of another writing system shows a word of its own.
  const textFor = (key: string): string => {
    const name = key.startsWith('b:') ? key.slice(2) : '';
    const script = fontScript(name);
    return script && !textScripts(userText).has(script) ? scriptSample(name) : userText;
  };
  const cacheKey = (key: string) => `${textFor(key)}|${key}`;

  // Font facts (size ranges, groups) for the built-in and design fonts while the list is open.
  useEffect(() => {
    if (!open) return;
    let live = true;
    // The large fonts are only read when they are on show (the web edition downloads them then).
    const shown = new Set(rows.map((r) => r.key));
    const keys = all.filter((r) => (r.source === 'builtin' && (!r.script || shown.has(r.key))) || r.source === 'design').map((r) => r.key).filter((k) => !(k in infos));
    if (!keys.length) return;
    void Promise.all(keys.map((k) => loadFontInfo(c.engine, fontFromKey(k)).then((i) => [k, i] as const))).then((res) => {
      if (live) setInfos((cur) => ({ ...cur, ...Object.fromEntries(res) }));
    });
    return () => {
      live = false;
    };
  }, [open, all, rows, infos, c]);

  // Previews of the rows on show (at most 40 at a time), in the scratch document.
  const shownKeys = rows.slice(0, 40).map((r) => r.key);
  const missing = shownKeys.filter((k) => !previewCache.has(cacheKey(k)));
  const missingKey = missing.map(cacheKey).join(',');
  useEffect(() => {
    if (!open || !missing.length || !scratchAvailable(c)) return;
    let live = true;
    const byText = new Map<string, string[]>();
    for (const k of missing) byText.set(textFor(k), [...(byText.get(textFor(k)) ?? []), k]);
    for (const [text, keys] of byText)
      void fontPreviews(c, text, keys).then((m) => {
        for (const k of keys) previewCache.set(`${text}|${k}`, m.get(k) ?? null);
        if (live) setTick((n) => n + 1);
      });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, missingKey, c]);

  useEffect(() => setActive(Math.max(0, rows.findIndex((r) => r.key === curKey))), [open, filter, query]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!spec) return null;

  const livePreview = (key: string) => {
    // My fonts are previewed once embedded (applying them embeds them).
    if (key.startsWith('m:') || key === curKey) {
      if (previewing.current) cancel();
      previewing.current = false;
      return;
    }
    const f = fontFromKey(key);
    previewing.current = true;
    preview((o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, font: o.shape.font.source === 'system' && f.source === 'system' ? { ...f, bold: o.shape.font.bold, italic: o.shape.font.italic } : f } } : o));
  };
  const stopPreview = () => {
    if (hoverTimer.current) clearTimeout(hoverTimer.current);
    if (previewing.current) cancel();
    previewing.current = false;
  };
  const choose = (key: string) => {
    if (hoverTimer.current) clearTimeout(hoverTimer.current);
    previewing.current = false;
    setOpen(false);
    if (key === curKey) {
      cancel();
      return;
    }
    void applyFont(c, [obj.id], key);
  };
  const move = (i: number) => {
    const n = Math.max(0, Math.min(rows.length - 1, i));
    setActive(n);
    const r = rows[n];
    if (r) {
      livePreview(r.key);
      listRef.current?.querySelector(`[data-index="${n}"]`)?.scrollIntoView?.({ block: 'nearest' });
    }
  };

  const filters: { id: Filter; label: string }[] = [
    { id: 'all', label: t('lettering.fonts.all') },
    { id: 'favourites', label: `★ ${t('lettering.fonts.favourites')}` },
    ...FONT_CATEGORIES.map((cat) => ({ id: cat as Filter, label: t(`lettering.fonts.cat.${cat}`) })),
    ...SCRIPTS.filter((s) => all.some((r) => r.script === s)).map((s) => ({ id: s as Filter, label: scriptLabel(t, s) })),
    ...(all.some((r) => r.source === 'mine' || r.source === 'design') ? [{ id: 'mine' as Filter, label: t('lettering.fonts.mine') }] : []),
    ...(fonts.system.length ? [{ id: 'system' as Filter, label: t('lettering.fonts.system') }] : []),
  ];
  const curRow = all.find((r) => r.key === curKey);
  const range = (i: FontInfo | null | undefined) => (i && i.max_height_mm > 0 ? t('lettering.fonts.range', { min: formatNum(i.min_height_mm, i18n.language), max: formatNum(i.max_height_mm, i18n.language) }) : '');

  return (
    <Popover.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (!o) stopPreview();
      }}
    >
      <Popover.Trigger asChild>
        <button type="button" className="k-lt-font-button" aria-haspopup="listbox" aria-label={`${t('text.font')}: ${curRow?.name ?? ''}`}>
          <span className="k-lt-font-name">{curRow?.name ?? fontName(spec.font, lettering.myFonts)}</span>
          <OutlinePreview lines={previewCache.get(cacheKey(curKey)) ?? (scratchAvailable(c) ? undefined : null)} height={18} />
          <ChevronDown size={14} aria-hidden />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-lt-font-popover" side="left" align="start" sideOffset={8} collisionPadding={8} onEscapeKeyDown={stopPreview} onOpenAutoFocus={openWithoutKeyboard}>
          <input
            className="k-input k-lt-font-search"
            type="search"
            autoFocus={!coarsePointer()}
            placeholder={t('lettering.fonts.search')}
            aria-label={t('lettering.fonts.search')}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              if (listRef.current) listRef.current.scrollTop = 0; // the best match, not where the whole list was scrolled to
            }}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                move(active + 1);
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                move(active - 1);
              } else if (e.key === 'Enter' && rows[active]) {
                e.preventDefault();
                choose(rows[active].key);
              }
            }}
            aria-controls="k-lt-font-list"
            aria-activedescendant={rows[active] ? `k-lt-font-${active}` : undefined}
          />
          <div className="k-lt-chips" role="radiogroup" aria-label={t('lettering.fonts.groups')}>
            {filters.map((f) => (
              <button key={f.id} type="button" role="radio" aria-checked={filter === f.id} className={`k-chip${filter === f.id ? ' on' : ''}`} onClick={() => setFilter(f.id)}>
                {f.label}
              </button>
            ))}
          </div>
          <div id="k-lt-font-list" ref={listRef} className="k-lt-font-list" role="listbox" aria-label={t('text.font')} onMouseLeave={stopPreview}>
            {rows.length === 0 && <p className="k-muted k-lt-empty">{filter === 'favourites' ? t('lettering.fonts.noFavourites') : t('lettering.fonts.none')}</p>}
            {rows.map((r, i) => {
              const fav = lettering.favourites.includes(r.key);
              return (
                <div
                  key={r.key}
                  id={`k-lt-font-${i}`}
                  data-index={i}
                  role="option"
                  aria-selected={r.key === curKey}
                  className={`k-lt-font-row${i === active ? ' active' : ''}${r.key === curKey ? ' current' : ''}`}
                  onPointerEnter={(e) => {
                    if (e.pointerType === 'touch') return; // on touch the change would swallow the tap (iOS)
                    setActive(i);
                    if (hoverTimer.current) clearTimeout(hoverTimer.current);
                    hoverTimer.current = setTimeout(() => livePreview(r.key), 90);
                  }}
                  onClick={() => choose(r.key)}
                >
                  <div className="k-lt-font-meta">
                    <span className="k-lt-font-title">{r.name}</span>
                    <span className="k-muted k-lt-font-sub">
                      {r.script ? `${scriptLabel(t, r.script)} · ` : ''}
                      {t(`lettering.fonts.cat.${r.category}`)}
                      {r.source === 'mine' || r.source === 'design' ? ` · ${t('lettering.fonts.mineShort')}` : r.source === 'system' ? ` · ${t('lettering.fonts.systemShort')}` : ''}
                      {range(r.info) ? ` · ${range(r.info)}` : ''}
                    </span>
                  </div>
                  <OutlinePreview lines={previewCache.has(cacheKey(r.key)) ? previewCache.get(cacheKey(r.key)) : scratchAvailable(c) ? undefined : null} height={26} />
                  <button
                    type="button"
                    className={`k-icon-btn small k-lt-star${fav ? ' on' : ''}`}
                    aria-pressed={fav}
                    aria-label={fav ? t('lettering.fonts.unfavourite', { name: r.name }) : t('lettering.fonts.favourite', { name: r.name })}
                    title={fav ? t('lettering.fonts.unfavourite', { name: r.name }) : t('lettering.fonts.favourite', { name: r.name })}
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleFavourite(c, r.key);
                    }}
                  >
                    <Star size={14} aria-hidden fill={fav ? 'currentColor' : 'none'} />
                  </button>
                </div>
              );
            })}
          </div>
          <div className="k-lt-font-foot">
            {canHover() && <span className="k-muted">{t('lettering.fonts.previewHint')}</span>}
            {typeof c.engine.convertFont === 'function' && (
              <button
                type="button"
                className="k-btn ghost small"
                onClick={() => {
                  stopPreview();
                  setOpen(false);
                  openFontWizard(c);
                }}
              >
                <FilePlus2 size={14} aria-hidden /> {t('lettering.actions.makeFont')}
              </button>
            )}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
