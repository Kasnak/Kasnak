// ui-decor (K5): named stitch styles in the properties panel and the style manager (CU-07, D-61).
//   panel   – style chips that fit the selection (favourites first): one click applies (one undo
//             step); "Save as style…" (inline name) and "Manage styles…"
//   manager – every style (favourites, mine, this design's, starters): apply to the selection,
//             rename, favourite, delete / hide, "Share with design" (`set_styles`), "Add to my
//             styles" for a design's style, "Show the starter styles again".

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Bookmark, BookmarkPlus, Pencil, Settings2, Star, Trash2 } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Modal } from '../components/common/Modal';
import { Section, Switch } from '../components/common/controls';
import { adoptStyle, applyStyle, canSaveStyle, deleteStyle, renameStyle, restoreStarters, saveStyle, setShared, styleFits, styleName, styleRows, styleSummary, toggleFavourite, type StyleRow } from './styles';
import { decorStore, useDecor } from './state';

/** Rows re-read when the library, favourites or the design's styles change. */
function useStyleRows(): StyleRow[] {
  const c = useController();
  const prefs = useDecor((s) => s.prefs);
  const designStyles = useApp((s) => s.design?.styles);
  const design = useApp((s) => s.design);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  return useMemo(() => styleRows(c, design), [c, prefs, designStyles]);
}

export function StylesSection({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const rows = useStyleRows();
  const adv = c.engine.features.advancedStitches;
  const [naming, setNaming] = useState<string | null>(null);
  const fit = rows.filter((r) => objects.some((o) => styleFits(o, r.style, adv)));
  const single = objects.length === 1 ? objects[0] : null;
  // "Save as style" from the palette / shortcut asks this section for the name.
  const focus = useApp((s) => s.focusField);
  useEffect(() => {
    if (focus !== 'decor:saveStyle') return;
    c.store.setState({ focusField: null });
    if (single && canSaveStyle(single)) setNaming(single.name || t(`stitch.${single.stitch.type}`));
  }, [focus, single, c, t]);
  const shown = fit.slice(0, 8);
  return (
    <Section
      title={t('decor.styles.title')}
      actions={
        <button type="button" className="k-icon-btn small" aria-label={t('decor.styles.manage')} title={t('decor.styles.manage')} onClick={() => decorStore(c).setState({ stylesOpen: true })}>
          <Settings2 size={14} />
        </button>
      }
    >
      {shown.length > 0 ? (
        <div className="k-decor-style-chips" role="group" aria-label={t('decor.styles.apply')}>
          {shown.map((r) => (
            <button key={r.style.id} type="button" className={`k-decor-style-chip${r.favourite ? ' fav' : ''}`} title={`${styleName(t, r.style)} — ${styleSummary(t, r.style)}`} onClick={() => void applyStyle(c, r.style, objects.map((o) => o.id))}>
              {r.favourite && <Star size={11} aria-hidden className="k-decor-star" />}
              {styleName(t, r.style)}
            </button>
          ))}
          {fit.length > shown.length && (
            <button type="button" className="k-link-btn" onClick={() => decorStore(c).setState({ stylesOpen: true })}>
              {t('decor.styles.more', { count: fit.length - shown.length })}
            </button>
          )}
        </div>
      ) : (
        <p className="k-field-hint">{t('decor.styles.none')}</p>
      )}
      {single && canSaveStyle(single) && (naming === null ? (
        <button type="button" className="k-btn ghost small" onClick={() => setNaming(single.name || t(`stitch.${single.stitch.type}`))}>
          <BookmarkPlus size={14} aria-hidden /> {t('decor.styles.save')}
        </button>
      ) : (
        <form
          className="k-decor-style-name"
          onSubmit={(e) => {
            e.preventDefault();
            if (naming.trim() && saveStyle(c, single, naming)) setNaming(null);
          }}
        >
          <input className="k-input" autoFocus aria-label={t('decor.styles.name')} value={naming} maxLength={80} onChange={(e) => setNaming(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setNaming(null)} />
          <button type="submit" className="k-btn primary small" disabled={!naming.trim()}>
            {t('common.save')}
          </button>
        </form>
      ))}
    </Section>
  );
}

/** The style manager (opened from the panel, the palette or the Design panel). */
export function StylesDialog() {
  const { t } = useTranslation();
  const c = useController();
  const open = useDecor((s) => s.stylesOpen);
  const rows = useStyleRows();
  const selection = useApp((s) => s.selection);
  const objects = useApp((s) => s.design?.objects);
  const hidden = useDecor((s) => s.prefs.hiddenStarters.length);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  if (!open) return null;
  const adv = c.engine.features.advancedStitches;
  const sel = (objects ?? []).filter((o) => selection.includes(o.id));
  const q = filter.trim().toLowerCase();
  const list = rows.filter((r) => !q || styleName(t, r.style).toLowerCase().includes(q) || t(`stitch.${r.style.stitch.type}`).toLowerCase().includes(q));
  const close = () => decorStore(c).setState({ stylesOpen: false });
  return (
    <Modal open onClose={close} title={t('decor.styles.manager')} description={t('decor.styles.managerHint')} size="md" className="k-decor-styles-modal">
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
                      if (e.key === 'Escape') setRenaming(null);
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
    </Modal>
  );
}
