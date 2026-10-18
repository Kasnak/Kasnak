// Design panel, machine section (CO-14): for multi-needle machines, how many threads have a
// needle and how many needles must be threaded, with "Needle map…".

import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { SlidersHorizontal } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { viewPalette } from './colorways';
import { designMachine, needleCount, padLoads, rethreadNeeded, usedSlots } from './needles';

export function NeedleSummary() {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const count = useApp(needleCount);
  const machine = useApp(designMachine);
  const palette = useApp(viewPalette);
  const stored = useApp((s) => s.production.needleLoads[machine?.id ?? '']);
  const slots = useMemo(() => (design ? usedSlots(design) : []), [design]);
  if (!design || count <= 1 || !slots.length) return null;
  const needles = design.settings.needles ?? [];
  const assigned = slots.filter((s) => (needles[s] ?? 0) > 0).length;
  const rethread = rethreadNeeded(needles, palette, padLoads(stored, count)).length;
  return (
    <div className="k-prod-needle-summary">
      <span className="k-field-hint">
        {assigned ? t('prod.needles.panel', { assigned, total: slots.length, rethread }) : t('prod.needles.panelNone', { total: slots.length })}
      </span>
      <button type="button" className="k-btn ghost small" onClick={() => c.openDialog({ kind: 'production', view: { id: 'needles' } })}>
        <SlidersHorizontal size={14} aria-hidden /> {t('prod.needles.open')}
      </button>
    </div>
  );
}
