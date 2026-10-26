// ui-decor (K5): named stitch styles (CU-07, D-61). ui-fixes (owner report 2026-10-26): the
// properties panel's Styles section became a Style dropdown in the panel header, and the style
// manager moved from a modal dialog into the function panel (it no longer blocks the canvas).
//   dropdown – the styles that fit the selection (favourites first): one click applies (one undo
//              step); "Save as style…" and "Manage styles…" open the function panel
//   panel    – save the selected object as a style (inline name); every style (favourites, mine,
//              this design's, starters): apply to the selection, rename, favourite, delete / hide,
//              "Share with design" (`set_styles`), "Add to my styles" for a design's style, "Show
//              the starter styles again".

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { Bookmark, BookmarkPlus, ChevronDown, Pencil, Settings2, Star, SwatchBook, Trash2 } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useApp, useAppShallow, useController } from '../app/context';
import { Switch } from '../components/common/controls';
import { openFunctionPanel } from '../functions/functionPanel';
import { adoptStyle, applyStyle, canSaveStyle, deleteStyle, renameStyle, restoreStarters, saveStyle, setShared, styleFits, styleName, styleRows, styleSummary, toggleFavourite, type StyleRow } from './styles';
import { decorStore, useDecor } from './state';

export const STYLES_FN = 'decor.styles';

/** Rows re-read when the library, favourites or the design's styles change. */
function useStyleRows(): StyleRow[] {
  const c = useController();
  const prefs = useDecor((s) => s.prefs);
  const designStyles = useApp((s) => s.design?.styles);
  const design = useApp((s) => s.design);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  return useMemo(() => styleRows(c, design), [c, prefs, designStyles]);
}

/** Open the style manager in the function panel; `saveAs` starts naming the selected object's style. */
export function openStylesPanel(c: Controller, opts: { saveAs?: boolean } = {}): void {
  if (opts.saveAs) {
    const s = c.store.getState();
    const o = s.selection.length === 1 ? s.design?.objects.find((x) => x.id === s.selection[0]) : undefined;
    if (o && canSaveStyle(o)) decorStore(c).setState({ styleNaming: o.name || c.t(`stitch.${o.stitch.type}`) });
  }
  openFunctionPanel(c, {
    id: STYLES_FN,
    title: (t) => t('decor.styles.manager'),
    icon: <SwatchBook size={15} aria-hidden />,
    render: () => <StylesPanelBody />,
    onClose: () => decorStore(c).setState({ styleNaming: null }),
  });
}

/** The Style dropdown of the properties panel header (one object or a multi-selection). */
export function StyleMenu({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const rows = useStyleRows();
  const adv = c.engine.features.advancedStitches;
  const fit = rows.filter((r) => objects.some((o) => styleFits(o, r.style, adv)));
  const shown = [...fit.filter((r) => r.favourite), ...fit.filter((r) => !r.favourite)].slice(0, 12);
  const single = objects.length === 1 ? objects[0] : null;
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger className="k-btn ghost small k-style-trigger" aria-label={t('decor.styles.menu')} title={t('decor.styles.menu')}>
        <SwatchBook size={14} aria-hidden />
        <ChevronDown size={12} aria-hidden />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="k-menu k-style-menu" align="end" sideOffset={4} collisionPadding={8}>
          <Menu.Label className="k-menu-heading">{t('decor.styles.apply')}</Menu.Label>
          {shown.length === 0 && (
            <Menu.Item className="k-menu-item" disabled>
              <span className="k-menu-icon" />
              <span className="k-menu-label">{t('decor.styles.none')}</span>
            </Menu.Item>
          )}
          {shown.map((r) => (
            <Menu.Item key={`${r.source}-${r.style.id}`} className="k-menu-item" title={styleSummary(t, r.style)} onSelect={() => void applyStyle(c, r.style, objects.map((o) => o.id))}>
              <span className="k-menu-icon">{r.favourite ? <Star size={13} aria-hidden className="k-decor-star" /> : null}</span>
              <span className="k-menu-label">{styleName(t, r.style)}</span>
              <span className="k-menu-hint">{t(`stitch.${r.style.stitch.type}`)}</span>
            </Menu.Item>
          ))}
          <Menu.Separator className="k-menu-sep" />
          <Menu.Item className="k-menu-item" disabled={!single || !canSaveStyle(single)} onSelect={() => openStylesPanel(c, { saveAs: true })}>
            <span className="k-menu-icon">
              <BookmarkPlus size={14} aria-hidden />
            </span>
            <span className="k-menu-label">{t('decor.styles.save')}</span>
          </Menu.Item>
          <Menu.Item className="k-menu-item" onSelect={() => openStylesPanel(c)}>
            <span className="k-menu-icon">
              <Settings2 size={14} aria-hidden />
            </span>
            <span className="k-menu-label">{t('decor.styles.manage')}</span>
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

/** "Save as style": the name of the selected object's new style. */
function SaveAsStyle() {
  const { t } = useTranslation();
  const c = useController();
  const naming = useDecor((s) => s.styleNaming);
  const single = useApp((s) => (s.selection.length === 1 ? s.design?.objects.find((o) => o.id === s.selection[0]) : undefined));
  const [name, setName] = useState(naming ?? '');
  useEffect(() => setName(naming ?? ''), [naming]);
  if (naming === null) {
    return single && canSaveStyle(single) ? (
      <button type="button" className="k-btn ghost small" onClick={() => decorStore(c).setState({ styleNaming: single.name || t(`stitch.${single.stitch.type}`) })}>
        <BookmarkPlus size={14} aria-hidden /> {t('decor.styles.save')}
      </button>
    ) : null;
  }
  const stop = () => decorStore(c).setState({ styleNaming: null });
  return (
    <form
      className="k-decor-style-name"
      onSubmit={(e) => {
        e.preventDefault();
        if (single && name.trim() && saveStyle(c, single, name)) stop();
      }}
    >
      <input
        className="k-input"
        autoFocus
        aria-label={t('decor.styles.name')}
        value={name}
        maxLength={80}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault();
            stop();
          }
        }}
      />
      <button type="submit" className="k-btn primary small" disabled={!name.trim() || !single || !canSaveStyle(single)}>
        {t('common.save')}
      </button>
    </form>
  );
}

/** The style manager (function panel body). */
export function StylesPanelBody() {
  const { t } = useTranslation();
  const c = useController();
  const rows = useStyleRows();
  const sel = useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
  const hidden = useDecor((s) => s.prefs.hiddenStarters.length);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const adv = c.engine.features.advancedStitches;
  const q = filter.trim().toLowerCase();
  const list = rows.filter((r) => !q || styleName(t, r.style).toLowerCase().includes(q) || t(`stitch.${r.style.stitch.type}`).toLowerCase().includes(q));
  return (
    <div className="k-fn-section k-decor-styles">
      <p className="k-field-hint">{t('decor.styles.managerHint')}</p>
      <SaveAsStyle />
      <input className="k-input k-decor-style-filter" type="search" aria-label={t('decor.styles.filter')} placeholder={t('decor.styles.filter')} value={filter} onChange={(e) => setFilter(e.target.value)} />
      <ul className="k-decor-style-list" aria-label={t('decor.styles.title')}>
        {list.map((r) => {
          const name = styleName(t, r.style);
          const fits = sel.some((o) => styleFits(o, r.style, adv));
          return (
            <li key={`${r.source}-${r.style.id}`} className="k-decor-style-row">
              <button type="button" className={`k-mini-btn${r.favourite ? ' on' : ''}`} aria-pressed={r.favourite} aria-label={t(r.favourite ? 'decor.styles.unfavourite' : 'decor.styles.favourite', { name })} title={t(r.favourite ? 'decor.styles.unfavourite' : 'decor.styles.favourite', { name })} onClick={() => toggleFavourite(c, r.style.id)}>
                <Star size={13} fill={r.favourite ? 'currentColor' : 'none'} />
              </button>
              <div className="k-decor-style-main">
                {renaming === r.style.id ? (
                  <input
                    className="k-input"
                    autoFocus
                    aria-label={t('decor.styles.rename')}
                    defaultValue={r.style.name}
                    maxLength={80}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                      if (e.key === 'Escape') {
                        e.preventDefault();
                        setRenaming(null);
                      }
                    }}
                    onBlur={(e) => {
                      setRenaming(null);
                      void renameStyle(c, r.style.id, e.target.value);
                    }}
                  />
                ) : (
                  <span className="k-decor-style-title">{name}</span>
                )}
                <span className="k-muted k-decor-style-sub">
                  {styleSummary(t, r.style)} · {t(`decor.styles.source.${r.source}`)}
                </span>
              </div>
              <button type="button" className="k-btn small" disabled={!fits} title={fits ? undefined : t('decor.styles.noFit')} onClick={() => void applyStyle(c, r.style)}>
                {t('decor.styles.applyShort')}
              </button>
              {r.source === 'mine' && (
                <button type="button" className="k-icon-btn small" aria-label={t('decor.styles.renameNamed', { name })} title={t('decor.styles.rename')} onClick={() => setRenaming(r.style.id)}>
                  <Pencil size={13} />
                </button>
              )}
              {r.source === 'design' ? (
                <button type="button" className="k-icon-btn small" aria-label={t('decor.styles.adopt', { name })} title={t('decor.styles.adopt', { name })} onClick={() => adoptStyle(c, r.style)}>
                  <Bookmark size={13} />
                </button>
              ) : (
                <span className="k-decor-style-share" title={t('decor.styles.shareHint')}>
                  <Switch checked={r.shared} label={t('decor.styles.shareNamed', { name })} onChange={(v) => void setShared(c, r.style, v)} />
                  <span className="k-decor-style-share-label">{t('decor.styles.share')}</span>
                </span>
              )}
              {r.source !== 'design' && (
                <button type="button" className="k-icon-btn small" aria-label={t(r.source === 'starter' ? 'decor.styles.hide' : 'decor.styles.delete', { name })} title={t(r.source === 'starter' ? 'decor.styles.hide' : 'decor.styles.delete', { name })} onClick={() => deleteStyle(c, r.style.id)}>
                  <Trash2 size={13} />
                </button>
              )}
            </li>
          );
        })}
      </ul>
      {!sel.length && <p className="k-field-hint">{t('decor.styles.selectToApply')}</p>}
      {hidden > 0 && (
        <button type="button" className="k-link-btn" onClick={() => restoreStarters(c)}>
          {t('decor.styles.restore')}
        </button>
      )}
    </div>
  );
}
