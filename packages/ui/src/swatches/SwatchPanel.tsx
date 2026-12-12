// wave Z (D-66): "Test swatches" for the selected object in the function panel (Arrange menu,
// command palette): one setting (only those of its stitch type), from, to, how many, labels; Make
// applies `engine.makeSwatches`' commands as one `batch` (one undo step). Only offered when the
// engine has `makeSwatches`.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Grid2x2Check } from 'lucide-react';
import type { KObject, SwatchOptions } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import { closeFunctionPanel, openFunctionPanel } from '../functions/functionPanel';
import { FieldRow, NumberField, Select, SwitchRow } from '../components/common/controls';
import { errorMessage } from '../lib/format';
import { isCentreLine } from '../lib/objects';

export const SWATCH_FN = 'arrange.swatches';

type Param = SwatchOptions['param'];

/** The settings a swatch set can step for `o` (empty: none). */
export function swatchParams(o: KObject): Param[] {
  switch (o.stitch.type) {
    case 'satin':
      return ['spacing', 'pull_comp', ...(isCentreLine(o) ? (['width'] as const) : []), 'angle', 'lean'];
    case 'fill':
      return ['spacing', 'stitch_length', 'pull_comp', 'angle'];
    case 'run':
      return ['stitch_length'];
    default:
      return [];
  }
}

/** Starting range per setting, with its unit and decimals. */
const RANGE: Record<Param, { from: number; to: number; max: number; deg?: boolean; decimals: number }> = {
  spacing: { from: 0.3, to: 0.6, max: 3, decimals: 2 },
  stitch_length: { from: 2, to: 4, max: 12, decimals: 1 },
  pull_comp: { from: 0, to: 0.4, max: 2, decimals: 2 },
  width: { from: 2, to: 6, max: 15, decimals: 1 },
  angle: { from: 0, to: 90, max: 360, deg: true, decimals: 0 },
  lean: { from: 0, to: 15, max: 45, deg: true, decimals: 0 },
};

const one = (s: { selection: string[] }) => s.selection.length === 1;

export function openSwatchPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: SWATCH_FN,
    title: (t) => t('swatches.title'),
    icon: <Grid2x2Check size={15} aria-hidden />,
    render: () => <SwatchBody />,
    appliesTo: one,
  });
}

export function swatchAction(c: Controller): Action {
  return {
    id: 'arrange.swatches',
    group: 'arrange',
    label: 'swatches.action',
    icon: Grid2x2Check,
    available: !!c.engine.makeSwatches,
    enabled: one,
    run: () => openSwatchPanel(c),
  };
}

function SwatchBody() {
  const { t } = useTranslation();
  const obj = useApp((s) => (one(s) ? s.design?.objects.find((o) => o.id === s.selection[0]) : undefined));
  if (!obj) return <p className="k-fn-section k-field-hint">{t('swatches.selectOne')}</p>;
  const params = swatchParams(obj);
  if (!params.length) return <p className="k-fn-section k-field-hint">{t('swatches.none')}</p>;
  return <SwatchForm key={obj.id} obj={obj} params={params} />;
}

function SwatchForm({ obj, params }: { obj: KObject; params: Param[] }) {
  const { t } = useTranslation();
  const c = useController();
  const [param, setParam] = useState<Param>(params[0]);
  const [from, setFrom] = useState(RANGE[params[0]].from);
  const [to, setTo] = useState(RANGE[params[0]].to);
  const [steps, setSteps] = useState(5);
  const [labels, setLabels] = useState(true);
  const [busy, setBusy] = useState(false);
  const r = RANGE[param];
  const unit = r.deg ? '°' : t('units.mm');
  const pick = (p: Param) => {
    setParam(p);
    setFrom(RANGE[p].from);
    setTo(RANGE[p].to);
  };
  const make = async () => {
    setBusy(true);
    try {
      const commands = (await c.engine.makeSwatches?.(obj.id, { param, from, to, steps, labels })) ?? [];
      if (commands.length && (await c.exec(() => c.batch(commands, cmdLabel('swatches.cmd'))))) closeFunctionPanel(c, SWATCH_FN);
    } catch (e) {
      c.toast('error', t('swatches.failed', { message: errorMessage(e) }));
    } finally {
      setBusy(false);
    }
  };
  const lo = r.deg ? -r.max : 0;
  return (
    <div className="k-fn-section k-swatches">
      <p className="k-field-hint">{t('swatches.intro')}</p>
      <FieldRow label={t('swatches.setting')}>
        <Select<Param> ariaLabel={t('swatches.setting')} value={param} options={params.map((p) => ({ value: p, label: t(`swatches.params.${p}`) }))} onChange={pick} />
      </FieldRow>
      <NumberField label={t('swatches.from')} value={from} min={lo} max={r.max} step={r.deg ? 5 : 0.05} decimals={r.decimals} unit={unit} onCommit={setFrom} />
      <NumberField label={t('swatches.to')} value={to} min={lo} max={r.max} step={r.deg ? 5 : 0.05} decimals={r.decimals} unit={unit} onCommit={setTo} />
      <NumberField label={t('swatches.steps')} value={steps} min={2} max={25} step={1} decimals={0} slider onPreview={setSteps} onCommit={setSteps} />
      <SwitchRow label={t('swatches.labels')} checked={labels} onChange={setLabels} />
      <p className="k-field-hint" role="status">
        {t('swatches.count', { count: steps, columns: Math.ceil(Math.sqrt(steps)) })}
      </p>
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={() => closeFunctionPanel(c, SWATCH_FN)}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={busy || from === to} onClick={() => void make()}>
          {t('swatches.make')}
        </button>
      </div>
    </div>
  );
}
