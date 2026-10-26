// ui-decor (K5): the decorative details of the selected object that belong to its sewing — shown in
// the sewing-order strip's details row (ui-fixes, owner report 2026-10-26: they used to be sections
// of the properties panel):
//   - the branch / redwork unit it is sewn with (SQ-09, SQ-10): Select the unit, Leave the unit;
//   - machine functions pinned to its stitching (SM-03): each with Remove, Remove all.
// Making linked copies, branching, redwork and batch appliqués moved to the selection bar
// (functions/SelectionBar.tsx), linked copies' and motif settings to the function panel, styles to
// the Style dropdown of the panel header.

import { useTranslation } from 'react-i18next';
import { Scissors, Trash2, Unlink } from 'lucide-react';
import type { FunctionPin, KObject } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { branchOf, removeBranching, selectUnit } from './branches';
import { removeAllPins, removePin } from './pins';
import { badgeColor } from './colors';

/** The unit the object is sewn with (nothing when it is not in one). */
export function BranchUnitInline({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const info = branchOf(design, obj.id);
  if (!info) return null;
  const { unit, n } = info;
  return (
    <span className="k-seq-details-item" role="group" aria-label={t(unit.redwork ? 'decor.branch.redworkTitle' : 'decor.branch.title')}>
      <span className="k-decor-unit-dot" style={{ background: badgeColor(n - 1) }} aria-hidden />
      <span className="k-seq-details-text">{t(unit.redwork ? 'decor.branch.inRedwork' : 'decor.branch.inUnit', { n, count: unit.members.length })}</span>
      <button type="button" className="k-btn ghost small" onClick={() => selectUnit(c, unit.id)}>
        {t('decor.branch.selectUnit')}
      </button>
      <button type="button" className="k-btn ghost small" onClick={() => void removeBranching(c, [obj.id])}>
        <Unlink size={14} aria-hidden /> {t('decor.branch.leave')}
      </button>
    </span>
  );
}

const PIN_ICON: Record<FunctionPin['kind'], React.ReactNode> = {
  trim: <Scissors size={13} aria-hidden />,
  stop: <span className="k-decor-pin-glyph" aria-hidden>▮▮</span>,
  tie_off: <span className="k-decor-pin-glyph" aria-hidden>⌒</span>,
};

/** Machine functions pinned to the object's stitching (nothing when there are none). */
export function PinsInline({ obj }: { obj: KObject }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const pins = obj.pins ?? [];
  if (!pins.length) return null;
  const fmt = (v: number) => v.toLocaleString(i18n.language, { maximumFractionDigits: 1 });
  return (
    <span className="k-seq-details-item" role="group" aria-label={t('decor.pin.title')}>
      <span className="k-seq-details-label">{t('decor.pin.title')}</span>
      {pins.map((p, i) => (
        <span key={i} className={`k-decor-pin-chip ${p.kind}`} title={`${t(`decor.pin.kinds.${p.kind}`)} · ${fmt(p.at.x)}, ${fmt(p.at.y)} ${t('units.mm')}`}>
          <span className={`k-decor-pin-kind ${p.kind}`}>{PIN_ICON[p.kind]}</span>
          {t(`decor.pin.kinds.${p.kind}`)}
          <button type="button" className="k-mini-btn" aria-label={t('decor.pin.remove', { kind: t(`decor.pin.kinds.${p.kind}`) })} title={t('decor.pin.remove', { kind: t(`decor.pin.kinds.${p.kind}`) })} onClick={() => void removePin(c, obj.id, i)}>
            <Trash2 size={11} />
          </button>
        </span>
      ))}
      {pins.length > 1 && (
        <button type="button" className="k-link-btn" onClick={() => void removeAllPins(c, [obj.id])}>
          {t('decor.pin.removeAll')}
        </button>
      )}
    </span>
  );
}
