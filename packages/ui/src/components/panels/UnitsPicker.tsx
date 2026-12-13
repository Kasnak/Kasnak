// Length unit preference (CV-07): millimetres, centimetres, decimal inches or inch fractions. Changes how every
// length field, ruler and readout shows values; designs are always stored in millimetres.

import { useTranslation } from 'react-i18next';
import { useController } from '../../app/context';
import type { LengthUnit } from '../../lib/units';
import { FieldRow, Segmented } from '../common/controls';
import { setLengthUnit, useLengthUnit } from '../common/useLengthUnit';

export function UnitsPicker({ showHint = true }: { showHint?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const unit = useLengthUnit();
  return (
    <>
      <FieldRow label={t('unitsPref.title')} stacked>
        <Segmented<LengthUnit>
          ariaLabel={t('unitsPref.title')}
          value={unit}
          options={[
            { value: 'mm', label: t('unitsPref.mm'), description: t('unitsPref.mmHint') },
            { value: 'cm', label: t('unitsPref.cm'), description: t('unitsPref.cmHint') },
            { value: 'in', label: t('unitsPref.in'), description: t('unitsPref.inHint') },
            { value: 'in-frac', label: t('unitsPref.inFrac'), description: t('unitsPref.inFracHint') },
          ]}
          onChange={(u) => setLengthUnit(c, u)}
        />
      </FieldRow>
      {showHint && <p className="k-field-hint">{t('unitsPref.hint')}</p>}
    </>
  );
}
