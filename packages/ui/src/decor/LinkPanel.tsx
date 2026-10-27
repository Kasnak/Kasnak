// ui-decor (K5): the "Linked copies" function (AR-18 … AR-20, D-59) in the function panel
// (ui-fixes, owner report 2026-10-26: it replaces the old section of the properties panel). It
// follows the selection:
//   - the three kind buttons (Mirror · Wreath · Array) always sit in the same place with the same
//     shape: on an object without copies a press makes them (the source stays selected, one undo
//     step); on a source the active kind is pressed and another press switches the kind (one step);
//   - a source: its values (live preview while dragging a value), copies follow the thread, Select
//     all, Unlink (the copies stay as independent objects), Remove copies;
//   - a copy: "Linked copy of …", Select the source, Unlink;
//   - several objects: the kind buttons act on all of them, and every link is listed with Select.

import { useTranslation } from 'react-i18next';
import { Ban, Link2, MousePointerClick, Trash2, Unlink2, X } from 'lucide-react';
import type { KObject, Link, LinkKind, Point } from '@kasnak/engine-api';
import { useApp, useAppShallow, useController } from '../app/context';
import { NumberField, Segmented, SwitchRow } from '../components/common/controls';
import { LinkIcons } from './icons';
import { linkOf, liveCopies, sourceAnchor } from './linkGeometry';
import { ARRAY_MAX, canLink, commitLinkDrag, createLinks, defaultLinkKind, previewLinkKind, removeCopies, removeDecoration, selectLinked, setLinkKind, setSyncThread, unlinkLinks, WREATH_MAX, WREATH_MIN, type LinkType } from './links';

export const LINK_TYPES: LinkType[] = ['mirror', 'wreath', 'array'];

/**
 * The kind buttons: None (ui-fn (arrange/digitize): the way out — no linked copies) · Mirror ·
 * Wreath · Array, same place and shape whatever the state; `active` is shown pressed ('none' = an
 * object without copies, null = mixed). `onPick` gets the pressed kind, `onNone` the press on None;
 * a press on the active one calls `onActive` (if given) — it never removes anything.
 */
export function LinkKindButtons({
  active,
  disabled,
  onPick,
  onActive,
  onNone,
  compact,
}: {
  active: LinkType | 'none' | null;
  disabled?: boolean;
  onPick: (ty: LinkType) => void;
  onActive?: () => void;
  onNone: () => void;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <div className={`k-decor-link-kinds${compact ? ' compact' : ''}`} role="group" aria-label={t('decor.link.kind')}>
      <button
        type="button"
        className={`k-btn small k-decor-link-none${active === 'none' ? ' active' : ''}`}
        aria-pressed={active === 'none'}
        disabled={disabled}
        title={t('decor.backOut.noneHint')}
        onClick={() => {
          if (active !== 'none') onNone();
          else onActive?.();
        }}
      >
        <Ban size={14} aria-hidden /> <span className="k-btn-label">{t('decor.backOut.none')}</span>
      </button>
      {LINK_TYPES.map((ty) => (
        <button
          key={ty}
          type="button"
          className={`k-btn small${active === ty ? ' active' : ''}`}
          aria-pressed={active === ty}
          disabled={disabled}
          title={t(`decor.link.${ty}Hint`)}
          onClick={() => {
            if (active !== ty) onPick(ty);
            else onActive?.();
          }}
        >
          {LinkIcons[ty]} <span className="k-btn-label">{t(`decor.link.${ty}`)}</span>
        </button>
      ))}
    </div>
  );
}

/** The function panel's body. */
export function LinkPanelBody() {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const objects = useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
  if (!design || objects.length === 0) return <p className="k-field-hint">{t('decor.link.selectFirst')}</p>;
  if (objects.length > 1) return <MultiLinks objects={objects} />;
  const obj = objects[0];
  const info = linkOf(design, obj.id);
  if (!info) {
    const ok = canLink(obj, design);
    return (
      <div className="k-fn-section">
        <LinkKindButtons active="none" disabled={!ok} onPick={(ty) => void createLinks(c, ty)} onNone={() => undefined} />
        <p className="k-field-hint">{ok ? t('decor.link.intro') : t('decor.link.cannot')}</p>
      </div>
    );
  }
  const { link } = info;
  const source = design.objects.find((o) => o.id === link.source);
  if (info.role === 'copy') {
    return (
      <div className="k-fn-section">
        <LinkKindButtons active={link.kind.type} disabled onPick={() => undefined} onNone={() => undefined} />
        <p className="k-banner info" role="note">
          <Link2 size={14} aria-hidden /> {t('decor.link.copyOf', { name: source?.name || t(`stitch.${source?.stitch.type ?? 'fill'}`), kind: t(`decor.link.${link.kind.type}`) })}
        </p>
        <p className="k-field-hint">{t('decor.link.copyHint')}</p>
        <div className="k-inline-actions">
          <button type="button" className="k-btn small" onClick={() => c.select([link.source], { exact: true })}>
            <MousePointerClick size={14} aria-hidden /> {t('decor.link.selectSource')}
          </button>
          <button type="button" className="k-btn ghost small" onClick={() => void unlinkLinks(c, [link.id])}>
            <Unlink2 size={14} aria-hidden /> {t('decor.link.unlink')}
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="k-fn-section">
      <LinkKindButtons
        active={link.kind.type}
        onPick={(ty) => {
          const b = c.store.getState().bounds[obj.id] ?? null;
          void setLinkKind(c, link.id, defaultLinkKind(ty, b));
        }}
        onNone={() => void removeDecoration(c, [obj.id])}
      />
      {/* ui-fn (arrange/digitize): the way out, at the top next to the kinds */}
      <div className="k-inline-actions k-decor-backout">
        <button type="button" className="k-btn small danger" title={t('decor.backOut.removeDecorationHint')} onClick={() => void removeDecoration(c, [obj.id])}>
          <X size={14} aria-hidden /> {t('decor.backOut.removeDecoration')}
        </button>
      </div>
      <p className="k-field-hint" aria-live="polite">
        {t('decor.link.sourceOf', { count: liveCopies(link).length, kind: t(`decor.link.${link.kind.type}`) })}
      </p>
      {source && <LinkFields link={link} source={source} />}
      <SwitchRow label={t('decor.link.syncThread')} hint={t('decor.link.syncThreadHint')} checked={link.sync_thread !== false} onChange={(v) => void setSyncThread(c, link.id, v)} />
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={() => selectLinked(c, link.id)}>
          <MousePointerClick size={14} aria-hidden /> {t('decor.link.selectAll')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => void unlinkLinks(c, [link.id])} title={t('decor.link.unlinkHint')}>
          <Unlink2 size={14} aria-hidden /> {t('decor.link.unlink')}
        </button>
        <button type="button" className="k-btn ghost small danger" onClick={() => void removeCopies(c, link.id)}>
          <Trash2 size={14} aria-hidden /> {t('decor.link.removeCopies')}
        </button>
      </div>
      <p className="k-field-hint">{t('decor.link.handlesHint')}</p>
    </div>
  );
}

/** Several objects: one kind for all of them, and each link with Select. */
function MultiLinks({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const links: Link[] = [];
  for (const o of objects) {
    const l = linkOf(design, o.id);
    if (l && !links.some((x) => x.id === l.link.id)) links.push(l.link);
  }
  const linkable = objects.filter((o) => canLink(o, design));
  const kinds = new Set(linkable.map((o) => linkOf(design, o.id)?.link.kind.type ?? null));
  const active = kinds.size === 1 ? [...kinds][0] : null;
  const name = (id: string) => {
    const o = design?.objects.find((x) => x.id === id);
    return o?.name || t(`stitch.${o?.stitch.type ?? 'fill'}`);
  };
  const decorated = objects.filter((o) => linkOf(design, o.id)?.role === 'source').map((o) => o.id);
  return (
    <div className="k-fn-section">
      <LinkKindButtons
        active={kinds.size === 1 ? (active ?? 'none') : null}
        disabled={!linkable.length}
        onPick={(ty) => void createLinks(c, ty)}
        onNone={() => void removeDecoration(c, decorated)}
      />
      {decorated.length > 0 && (
        <div className="k-inline-actions k-decor-backout">
          <button type="button" className="k-btn small danger" title={t('decor.backOut.removeDecorationHint')} onClick={() => void removeDecoration(c, decorated)}>
            <X size={14} aria-hidden /> {t('decor.backOut.removeDecoration')}
          </button>
        </div>
      )}
      <p className="k-field-hint">{t(linkable.length ? 'decor.link.multiHint' : 'decor.link.notSource', { count: linkable.length })}</p>
      {links.length > 0 && (
        <ul className="k-decor-link-list" aria-label={t('decor.link.title')}>
          {links.map((l) => (
            <li key={l.id} className="k-decor-link-row">
              <span className="k-decor-link-ico" aria-hidden>
                {LinkIcons[l.kind.type]}
              </span>
              <span className="k-decor-link-name">
                {name(l.source)}
                <span className="k-muted"> · {t('decor.link.sourceOf', { count: liveCopies(l).length, kind: t(`decor.link.${l.kind.type}`) })}</span>
              </span>
              <button type="button" className="k-btn ghost small" aria-label={t('decor.link.selectNamed', { name: name(l.source) })} onClick={() => c.select([l.source], { exact: true })}>
                <MousePointerClick size={14} aria-hidden /> {t('decor.link.select')}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function LinkFields({ link, source }: { link: Link; source: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const k = link.kind;
  const mm = t('units.mm');
  const field = (key: string, label: string, value: number, make: (v: number) => LinkKind, o: { min: number; max: number; step: number; decimals: number; unit?: string; hardMin?: number; hardMax?: number; slider?: boolean }, move?: (v: number) => Point | null) => (
    <NumberField
      key={key}
      label={label}
      value={value}
      min={o.min}
      max={o.max}
      step={o.step}
      decimals={o.decimals}
      unit={o.unit ?? mm}
      slider={o.slider}
      hardMin={o.hardMin}
      hardMax={o.hardMax}
      onPreview={(v) => previewLinkKind(c, link.id, make(v), move?.(v) ?? null)}
      onCommit={(v) => void commitLinkDrag(c, link.id, make(v), move?.(v) ?? null, 'decor.cmd.editLink')}
      onCancel={() => c.cancelPreview()}
    />
  );
  if (k.type === 'mirror') {
    return (
      <>
        <Segmented<'horizontal' | 'vertical' | 'both'>
          ariaLabel={t('decor.link.axis')}
          value={k.axis}
          options={(['horizontal', 'vertical', 'both'] as const).map((a) => ({ value: a, label: t(`decor.link.axes.${a}`), description: t(`decor.link.axesHint.${a}`) }))}
          onChange={(axis) => void setLinkKind(c, link.id, { ...k, axis })}
        />
        {k.axis !== 'vertical' && field('cx', t('decor.link.axisX'), k.centre.x, (v) => ({ ...k, centre: { ...k.centre, x: v } }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
        {k.axis !== 'horizontal' && field('cy', t('decor.link.axisY'), k.centre.y, (v) => ({ ...k, centre: { ...k.centre, y: v } }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
      </>
    );
  }
  if (k.type === 'wreath') {
    const a = sourceAnchor(source);
    const r = Math.hypot(a.x - k.centre.x, a.y - k.centre.y);
    const unit = r > 1e-6 ? { x: (a.x - k.centre.x) / r, y: (a.y - k.centre.y) / r } : { x: 0, y: -1 };
    return (
      <>
        {field('count', t('decor.link.count'), k.count, (v) => ({ ...k, count: Math.round(v) }), { min: WREATH_MIN, max: 24, step: 1, decimals: 0, unit: '', hardMax: WREATH_MAX, slider: true })}
        {field('radius', t('decor.link.radius'), Math.round(r * 10) / 10, () => k, { min: 0, max: 150, step: 0.5, decimals: 1, hardMax: 2000, slider: true }, (v) => ({ x: unit.x * (v - r), y: unit.y * (v - r) }))}
        <SwitchRow label={t('decor.link.kaleidoscope')} hint={t('decor.link.kaleidoscopeHint')} checked={!!k.kaleidoscope} onChange={(v) => void setLinkKind(c, link.id, { ...k, kaleidoscope: v })} />
        {field('cx', t('decor.link.centreX'), k.centre.x, (v) => ({ ...k, centre: { ...k.centre, x: v } }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
        {field('cy', t('decor.link.centreY'), k.centre.y, (v) => ({ ...k, centre: { ...k.centre, y: v } }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
      </>
    );
  }
  return (
    <>
      {field('rows', t('decor.link.rows'), k.rows, (v) => ({ ...k, rows: Math.round(v) }), { min: 1, max: 10, step: 1, decimals: 0, unit: '', hardMax: ARRAY_MAX, slider: true })}
      {field('cols', t('decor.link.cols'), k.cols, (v) => ({ ...k, cols: Math.round(v) }), { min: 1, max: 10, step: 1, decimals: 0, unit: '', hardMax: ARRAY_MAX, slider: true })}
      {field('dx', t('decor.link.dx'), k.dx, (v) => ({ ...k, dx: v }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
      {field('dy', t('decor.link.dy'), k.dy, (v) => ({ ...k, dy: v }), { min: -200, max: 200, step: 0.5, decimals: 1, hardMin: -2000, hardMax: 2000 })}
    </>
  );
}
