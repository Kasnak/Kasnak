// Design start and end point (SQ-11): automatic, hoop centre, or a point — picked on the canvas
// (one click, see lib/pointPick.ts) or typed as X / Y. Also the design info (LB-10: title,
// author, notes) and the travel stitch length (SQ-07).

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Crosshair, X } from 'lucide-react';
import type { Anchor, DesignMeta, Point } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { cmdLabel } from '../../app/labels';
import { cancelPointPick, startPointPick, type PointPickTarget } from '../../lib/pointPick';
import { FieldRow, NumberField, Segmented } from '../common/controls';
import { anchorOf, travelLengthOf } from './legacy';

type AnchorMode = Anchor['type'];

export function DesignPointsSection() {
  const { t } = useTranslation();
  const settings = useApp((s) => s.design?.settings);
  if (!settings) return null;
  return (
    <>
      <AnchorRow target="start" anchor={anchorOf(settings, 'start')} />
      <AnchorRow target="end" anchor={anchorOf(settings, 'end')} />
      <p className="k-field-hint">{t('designPoints.hint')}</p>
    </>
  );
}

function AnchorRow({ target, anchor }: { target: PointPickTarget; anchor: Anchor }) {
  const { t } = useTranslation();
  const c = useController();
  const picking = useApp((s) => s.pointPick?.target === target);
  const label = cmdLabel(target === 'start' ? 'cmd.designStart' : 'cmd.designEnd');
  const set = (a: Anchor) => void c.setSettings({ [target]: a }, label);
  const mode: AnchorMode = picking ? 'point' : anchor.type;
  const at: Point = anchor.type === 'point' ? anchor.at : { x: 0, y: 0 };
  const name = t(`designPoints.${target}`);
  useEffect(() => () => cancelPointPick(c), [c]);
  return (
    <div className="k-anchor-row">
      <FieldRow label={name} stacked>
        <Segmented<AnchorMode>
          ariaLabel={name}
          value={mode}
          options={[
            { value: 'auto', label: t('designPoints.auto'), description: t('designPoints.autoHint') },
            { value: 'centre', label: t('designPoints.centre'), description: t('designPoints.centreHint') },
            { value: 'point', label: t('designPoints.point'), description: t('designPoints.pointHint') },
          ]}
          onChange={(m) => {
            if (m === 'point') {
              // one click here + one on the canvas; or type X / Y below
              if (anchor.type !== 'point') startPointPick(c, target);
              return;
            }
            cancelPointPick(c);
            if (m !== anchor.type) set(m === 'auto' ? { type: 'auto' } : { type: 'centre' });
          }}
        />
      </FieldRow>
      {picking && (
        <div className="k-pick-banner" role="status">
          <Crosshair size={14} aria-hidden /> {t(target === 'start' ? 'designPoints.pickStartHint' : 'designPoints.pickEndHint')}
          <span className="k-pick-actions">
            {anchor.type !== 'point' && (
              <button
                type="button"
                className="k-btn ghost small"
                onClick={() => {
                  cancelPointPick(c);
                  set({ type: 'point', at: { x: 0, y: 0 } });
                }}
              >
                {t('designPoints.typeInstead')}
              </button>
            )}
            <button type="button" className="k-btn ghost small" onClick={() => cancelPointPick(c)}>
              <X size={13} aria-hidden /> {t('common.cancel')}
            </button>
          </span>
        </div>
      )}
      {anchor.type === 'point' && !picking && (
        <div className="k-anchor-point">
          <div>
            <NumberField
              label={`${name} X`}
              value={at.x}
              min={-500}
              max={500}
              step={0.5}
              decimals={1}
              unit={t('units.mm')}
              onCommit={(v) => set({ type: 'point', at: { x: v, y: at.y } })}
            />
            <NumberField
              label={`${name} Y`}
              value={at.y}
              min={-500}
              max={500}
              step={0.5}
              decimals={1}
              unit={t('units.mm')}
              onCommit={(v) => set({ type: 'point', at: { x: at.x, y: v } })}
            />
          </div>
          <button type="button" className="k-btn ghost small" onClick={() => startPointPick(c, target)}>
            <Crosshair size={14} aria-hidden /> {t('designPoints.pick')}
          </button>
        </div>
      )}
    </div>
  );
}

/** Travel stitch length (SQ-07), for the "Jumps and trims" Advanced part. */
export function TravelLengthField() {
  const { t } = useTranslation();
  const c = useController();
  const settings = useApp((s) => s.design?.settings);
  if (!settings) return null;
  return (
    <NumberField
      label={t('design.travelLength')}
      hint={t('design.travelLengthHint')}
      value={travelLengthOf(settings)}
      min={1}
      max={5}
      step={0.1}
      decimals={1}
      unit={t('units.mm')}
      slider
      onCommit={(v) => void c.setSettings({ travel_length: v }, cmdLabel('cmd.travelLength'))}
    />
  );
}

/** Author and notes (LB-10); the title is the design name field above. */
export function DesignInfoFields() {
  const { t } = useTranslation();
  const c = useController();
  const meta = useApp((s) => s.design?.meta);
  const [author, setAuthor] = useState(meta?.author ?? '');
  const [notes, setNotes] = useState(meta?.notes ?? '');
  useEffect(() => setAuthor(meta?.author ?? ''), [meta?.author]);
  useEffect(() => setNotes(meta?.notes ?? ''), [meta?.notes]);
  if (!meta) return null;
  const save = (patch: Partial<DesignMeta>) =>
    void c.exec((d) => {
      const next = { ...d.meta, ...patch };
      if (JSON.stringify(next) === JSON.stringify(d.meta)) return null;
      return c.batch([{ type: 'set_meta', meta: next }], cmdLabel('cmd.designInfo'));
    });
  return (
    <>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-design-author">
          {t('designInfo.author')}
        </label>
        <input
          id="k-design-author"
          className="k-input"
          value={author}
          maxLength={120}
          onChange={(e) => setAuthor(e.target.value)}
          onBlur={() => author.trim() !== meta.author && save({ author: author.trim() })}
          onKeyDown={(e) => {
            if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
            if (e.key === 'Escape') setAuthor(meta.author);
          }}
        />
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-design-notes">
          {t('designInfo.notes')}
        </label>
        <textarea
          id="k-design-notes"
          className="k-input k-textarea"
          rows={3}
          value={notes}
          maxLength={4000}
          placeholder={t('designInfo.notesPlaceholder')}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={() => notes !== meta.notes && save({ notes })}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setNotes(meta.notes);
          }}
        />
      </div>
    </>
  );
}
