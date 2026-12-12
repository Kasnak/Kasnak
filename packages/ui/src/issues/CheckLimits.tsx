// wave Z (D-66): the "Checks" group of the machine editor (components/panels/MachineSection.tsx):
// where the design checks draw the line for this machine (`MachineProfile.check_limits`). An empty
// field is Kasnak's built-in value; "Reset to defaults" empties them all. The limits travel with
// the machine's `.kasmachine` file (lib/userMachines.ts keeps them when sanitizing).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CheckLimits } from '@kasnak/engine-api';
import { Disclosure } from '../components/common/controls';
import { CHECK_LIMIT_KEYS, sanitizeCheckLimits } from '../lib/userMachines';

export function CheckLimitsGroup({ value, onChange }: { value: CheckLimits | null; onChange: (v: CheckLimits | null) => void }) {
  const { t } = useTranslation();
  // remounts the (uncontrolled) inputs after a reset
  const [gen, setGen] = useState(0);
  const set = (k: (typeof CHECK_LIMIT_KEYS)[number], text: string) => {
    const n = text.trim() === '' ? null : Number(text);
    if (n !== null && !(Number.isFinite(n) && n >= 0)) return;
    onChange(sanitizeCheckLimits({ ...value, [k]: n }));
  };
  return (
    <Disclosure title={t('issues.checks.title')}>
      <p className="k-field-hint">{t('issues.checks.intro')}</p>
      <div className="k-check-limits" key={gen}>
        {CHECK_LIMIT_KEYS.map((k) => (
          <label key={k} className="k-check-limit">
            <span>{t(`issues.checks.${k}`)}</span>
            <input
              className="k-input"
              type="number"
              min={0}
              step={0.1}
              placeholder={t('issues.checks.builtIn')}
              defaultValue={value?.[k] ?? ''}
              onChange={(e) => set(k, e.target.value)}
            />
            <span className="k-muted">{k === 'density' ? t('issues.checks.densityUnit') : t('units.mm')}</span>
          </label>
        ))}
      </div>
      <button
        type="button"
        className="k-btn ghost small"
        disabled={!value}
        onClick={() => {
          onChange(null);
          setGen(gen + 1);
        }}
      >
        {t('issues.checks.reset')}
      </button>
    </Disclosure>
  );
}
