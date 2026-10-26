// ui-fixes (owner report 2026-10-26): how the selected object(s) are sewn, in the sewing-order
// strip's own row (they used to be sections of the properties panel):
//   - after the object: Auto · Trim · Travel · Stop (SQ-06; multi-selection aware, one undo step);
//   - entry / exit points: Automatic or Pinned (one object; pinned points drag on the canvas);
//   - machine functions pinned to its stitching (SM-03) and the branch / redwork unit (SQ-09/10).
// The row is always there while the strip is open (no canvas jump on selection). When the strip is
// folded, `SequenceChip` shows in its header that something is set ("↦ trim") and opens it.

import { useTranslation } from 'react-i18next';
import { CornerDownRight } from 'lucide-react';
import type { Connector, KObject } from '@kasnak/engine-api';
import { useAppShallow, useApp, useController } from '../../app/context';
import { cmdLabel } from '../../app/labels';
import { Segmented } from '../common/controls';
import { common, connectorOf } from '../panels/legacy';
import { EntryExitSection } from '../panels/StitchParams';
import { useObjectEdit } from '../panels/useObjectEdit';
import { branchOf } from '../../decor/branches';
import { BranchUnitInline, PinsInline } from '../../decor/DecorObjectExtras';
import type { Design } from '@kasnak/engine-api';

const CONNECTORS: Connector[] = ['auto', 'trim', 'travel', 'stop'];

function useSelected(): KObject[] {
  return useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
}

export function SequenceDetails() {
  const { t } = useTranslation();
  const objects = useSelected();
  const { preview, commit, cancel } = useObjectEdit(objects.map((o) => o.id));
  if (!objects.length) {
    return (
      <div className="k-seq-details empty" role="group" aria-label={t('layout.seq.details')}>
        <span className="k-seq-details-text">{t('layout.seq.none')}</span>
      </div>
    );
  }
  const editable = objects.filter((o) => !o.locked);
  const c = common(objects, connectorOf);
  const single = objects.length === 1 ? objects[0] : null;
  return (
    <div className="k-seq-details" role="group" aria-label={t('layout.seq.details')}>
      <span className="k-seq-details-item" role="group" aria-label={t('connector.title')} title={c.mixed ? t('props.mixedValues') : t(`connectorHint.${c.value}`)}>
        <CornerDownRight size={14} aria-hidden className="k-seq-details-icon" />
        <span className="k-seq-details-label">{t('connector.title')}</span>
        <Segmented<Connector>
          ariaLabel={t('connector.title')}
          value={(c.mixed ? '' : c.value) as Connector}
          options={CONNECTORS.map((k) => ({ value: k, label: t(`connector.${k}`), description: t(`connectorHint.${k}`) }))}
          onChange={(k) => {
            if (editable.length) commit((o) => (o.locked || connectorOf(o) === k ? o : { ...o, connector: k }), cmdLabel('cmd.connector'));
          }}
        />
      </span>
      {single && single.shape.type !== 'stitches' && !single.locked && <EntryExitSection obj={single} preview={preview} commit={commit} cancel={cancel} inline />}
      {single && <PinsInline obj={single} />}
      {single && <BranchUnitInline obj={single} />}
    </div>
  );
}

/** Short texts of what is set for the selection's sewing (empty = nothing special). */
export function sewingSummary(t: (k: string, o?: Record<string, unknown>) => string, design: Design | null, objects: KObject[]): string[] {
  const out: string[] = [];
  const conns = new Set(objects.map(connectorOf));
  for (const k of ['trim', 'travel', 'stop'] as const) if (conns.has(k)) out.push(`↦ ${t(`layout.seq.chip.${k}`)}`);
  if (objects.some((o) => o.entry || o.exit)) out.push(`⇥ ${t('layout.seq.chip.entry')}`);
  const pins = objects.reduce((n, o) => n + (o.pins?.length ?? 0), 0);
  if (pins) out.push(`✂ ${t('layout.seq.chip.pins', { count: pins })}`);
  const unit = objects.length === 1 ? branchOf(design, objects[0].id) : null;
  if (unit) out.push(`⑂ ${t('layout.seq.chip.unit', { n: unit.n })}`);
  return out;
}

/** Folded strip: a chip in its header saying what is set; a click opens the strip. */
export function SequenceChip() {
  const { t } = useTranslation();
  const c = useController();
  const objects = useSelected();
  const design = useApp((s) => s.design);
  const parts = sewingSummary(t, design, objects);
  if (!parts.length) return null;
  return (
    <button type="button" className="k-seq-chip" title={t('layout.seq.chipOpen')} aria-label={`${t('layout.seq.chipOpen')}: ${parts.join(', ')}`} onClick={() => c.setPref('sequenceOpen', true)}>
      {parts.join(' · ')}
    </button>
  );
}
