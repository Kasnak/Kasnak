// ui-decor (K5): the "Linked copies" section of the properties panel (AR-18 … AR-20, D-59).
//   not linked – Mirror · Wreath · Array: make copies linked to this object (one undo step)
//   source     – the kind and its values (live preview while dragging a value), copies follow the
//                thread, Select all, Unlink (the copies stay as independent objects), Remove copies
//   copy       – "Linked copy of …": Select the source, Unlink; editing a copy unlinks it.

import { useTranslation } from 'react-i18next';
import { Link2, MousePointerClick, Trash2, Unlink2 } from 'lucide-react';
import type { KObject, Link, LinkKind, Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { NumberField, Section, Segmented, SwitchRow } from '../components/common/controls';
import { LinkIcons } from './icons';
import { linkOf, liveCopies, sourceAnchor } from './linkGeometry';
import { ARRAY_MAX, canLink, createLinks, defaultLinkKind, previewLinkKind, removeCopies, selectLinked, setLinkKind, setSyncThread, unlinkLinks, WREATH_MAX, WREATH_MIN, commitLinkDrag, type LinkType } from './links';

const TYPES: LinkType[] = ['mirror', 'wreath', 'array'];

export function LinkSection({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const info = linkOf(design, obj.id);
  if (!info) {
    if (!canLink(obj, design) || obj.guide) return null;
    return (
      <Section title={t('decor.link.title')}>
        <p className="k-field-hint">{t('decor.link.intro')}</p>
        <div className="k-decor-link-make" role="group" aria-label={t('decor.link.make')}>
          {TYPES.map((ty) => (
            <button key={ty} type="button" className="k-btn small" title={t(`decor.link.${ty}Hint`)} onClick={() => void createLinks(c, ty)}>
              {LinkIcons[ty]} {t(`decor.link.${ty}`)}
            </button>
          ))}
        </div>
      </Section>
    );
  }
  const { link } = info;
  const source = design?.objects.find((o) => o.id === link.source);
  if (info.role === 'copy') {
    return (
      <Section title={t('decor.link.title')}>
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
      </Section>
    );
  }
  return (
    <Section title={t('decor.link.title')}>
      <p className="k-field-hint">{t('decor.link.sourceOf', { count: liveCopies(link).length, kind: t(`decor.link.${link.kind.type}`) })}</p>
      <Segmented<LinkType>
        ariaLabel={t('decor.link.kind')}
        value={link.kind.type}
        options={TYPES.map((ty) => ({ value: ty, label: t(`decor.link.${ty}`), description: t(`decor.link.${ty}Hint`) }))}
        onChange={(ty) => {
          if (ty === link.kind.type) return;
          const b = c.store.getState().bounds[obj.id] ?? null;
          void setLinkKind(c, link.id, defaultLinkKind(ty, b));
        }}
      />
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
    </Section>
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
