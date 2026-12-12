// wave Z (D-66): "Make it quicker to sew" in the function panel (Arrange menu, command palette):
// merge threads, leave out tiny details, sew across short gaps, sew each thread in one go, join
// touching shapes — with the totals before → after (threads, colour changes, trims, stitches,
// sewing time) worked out live by `engine.simplifyDesign` (pure). Apply = its commands as one
// `batch` (one undo step). Only offered when the engine has `simplifyDesign`.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Gauge } from 'lucide-react';
import type { SimplifyOptions, SimplifyResult, SimplifyTotals } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { durationText } from '../app/time';
import type { Controller } from '../store/controller';
import { closeFunctionPanel, openFunctionPanel } from '../functions/functionPanel';
import { FieldRow, NumberField, Segmented, SwitchRow } from '../components/common/controls';
import { errorMessage, formatInt } from '../lib/format';

export const SIMPLIFY_FN = 'arrange.simplify';

/** The last choices (for the session). */
const memory: SimplifyOptions = { threads: null, min_detail_mm: null, connect_mm: null, group_threads: true, unite: 'none' };
/** Values a switched-on option starts with. */
const START = { threads: 4, min_detail_mm: 1.5, connect_mm: 3 };

export function openSimplifyPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: SIMPLIFY_FN,
    title: (t) => t('simplify.title'),
    icon: <Gauge size={15} aria-hidden />,
    render: () => <SimplifyBody />,
    appliesTo: (s) => !!s.design?.objects.length,
  });
}

export function simplifyAction(c: Controller): Action {
  return {
    id: 'arrange.simplify',
    group: 'arrange',
    label: 'simplify.action',
    icon: Gauge,
    available: !!c.engine.simplifyDesign,
    enabled: (s) => (s.design?.objects.length ?? 0) > 0,
    run: () => openSimplifyPanel(c),
  };
}

const ROWS: [keyof SimplifyTotals, string][] = [
  ['threads', 'simplify.rows.threads'],
  ['color_changes', 'simplify.rows.colorChanges'],
  ['trims', 'simplify.rows.trims'],
  ['stitches', 'simplify.rows.stitches'],
  ['time_s', 'simplify.rows.time'],
];

function SimplifyBody() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const revision = useApp((s) => s.doc.revision);
  const [o, setO] = useState<SimplifyOptions>(() => ({ ...memory }));
  const [res, setRes] = useState<SimplifyResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  // live totals: latest wins, a short pause while a value is dragged
  useEffect(() => {
    let off = false;
    const timer = setTimeout(() => {
      c.engine.simplifyDesign?.(o).then(
        (r) => {
          if (off) return;
          setRes(r);
          setError(null);
        },
        (e) => !off && setError(errorMessage(e)),
      );
    }, 120);
    return () => {
      off = true;
      clearTimeout(timer);
    };
  }, [c, o, revision]);
  const change = (patch: Partial<SimplifyOptions>) => {
    const next = { ...o, ...patch };
    Object.assign(memory, next);
    setO(next);
  };
  const apply = async () => {
    const r = await c.engine.simplifyDesign?.(o).catch(() => null);
    if (!r?.commands.length) return;
    if (await c.exec(() => c.batch(r.commands, cmdLabel('simplify.cmd')))) closeFunctionPanel(c, SIMPLIFY_FN);
  };
  const cell = (k: keyof SimplifyTotals, v: number) => (k === 'time_s' ? durationText(t, v) : formatInt(v, i18n.language));
  const mm = t('units.mm');
  // Merging starts one thread below what the design sews, so switching it on always shows a change.
  const startValue = (key: keyof typeof START): number =>
    key === 'threads' && res ? Math.max(1, res.before.threads - 1) : START[key];
  const toggled =(key: keyof typeof START, label: string, hint: string, sizeLabel: string, max: number, decimals: number) => (
    <>
      <SwitchRow label={t(label)} hint={t(hint)} checked={o[key] != null} onChange={(on) => change({ [key]: on ? startValue(key) : null })} />
      {o[key] != null && (
        <NumberField
          label={t(sizeLabel)}
          value={o[key] as number}
          min={key === 'threads' ? 1 : 0.1}
          max={max}
          step={key === 'threads' ? 1 : 0.5}
          decimals={decimals}
          unit={key === 'threads' ? undefined : mm}
          slider
          onPreview={(v) => change({ [key]: v })}
          onCommit={(v) => change({ [key]: v })}
        />
      )}
    </>
  );
  return (
    <div className="k-fn-section k-simplify">
      <p className="k-field-hint">{t('simplify.intro')}</p>
      {toggled('threads', 'simplify.threads', 'simplify.threadsHint', 'simplify.threadsLeft', 15, 0)}
      {toggled('min_detail_mm', 'simplify.details', 'simplify.detailsHint', 'simplify.detailsSize', 10, 1)}
      {toggled('connect_mm', 'simplify.connect', 'simplify.connectHint', 'simplify.connectSize', 10, 1)}
      <SwitchRow label={t('simplify.group')} hint={t('simplify.groupHint')} checked={!!o.group_threads} onChange={(v) => change({ group_threads: v })} />
      <FieldRow label={t('simplify.unite')} stacked>
        <Segmented<NonNullable<SimplifyOptions['unite']>>
          ariaLabel={t('simplify.unite')}
          value={o.unite ?? 'none'}
          options={[
            { value: 'none', label: t('simplify.uniteNone') },
            { value: 'same_type', label: t('simplify.uniteSame') },
            { value: 'all', label: t('simplify.uniteAll') },
          ]}
          onChange={(v) => change({ unite: v })}
        />
      </FieldRow>
      <table className="k-simplify-totals" aria-label={t('simplify.totals')}>
        <thead>
          <tr>
            <th />
            <th colSpan={2}>{t('simplify.totals')}</th>
          </tr>
        </thead>
        <tbody>
          {ROWS.map(([k, label]) => (
            <tr key={k} className={res && res.after[k] < res.before[k] ? 'better' : undefined}>
              <th scope="row">{t(label)}</th>
              <td>{res ? cell(k, res.before[k]) : '–'}</td>
              <td>{res ? cell(k, res.after[k]) : '–'}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {error ? (
        <p className="k-field-error" role="alert">
          {t('simplify.failed', { message: error })}
        </p>
      ) : (
        <p className="k-field-hint" role="status">
          {!res ? t('simplify.working') : !res.commands.length ? t('simplify.nothing') : null}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={() => closeFunctionPanel(c, SIMPLIFY_FN)}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={!res?.commands.length} onClick={() => void apply()}>
          {t('simplify.apply')}
        </button>
      </div>
    </div>
  );
}
