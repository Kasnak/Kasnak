// ui-hooping (K5): the Design panel's hoop section additions — basting for any design (HO-10:
// off / first / at the first stop, distance outside the design with live preview), multi-hooping
// (split a design that is larger than the hoop, or the hoopings it has: edit, export one file per
// hooping) and the hoop template grid (HO-06).

import { useTranslation } from 'react-i18next';
import type { DesignSettings } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { NumberField, Segmented, SwitchRow } from '../components/common/controls';
import { designFitsHoop, enterHoopingMode, previewBastingMargin, setBasting, setBastingMargin, setTemplateGrid, splitOverHoopings, EMPTY_HOOPINGS } from './commands';
import { hoopingExportAvailable } from './export';
import { BASTING_MARGIN_MAX, BASTING_MARGIN_MIN, DEFAULT_BASTING_MARGIN, useHooping } from './state';

type BastingChoice = NonNullable<DesignSettings['basting']>;

export function DesignHoopingSection() {
  const { t } = useTranslation();
  const c = useController();
  const settings = useApp((s) => s.design?.settings);
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const fits = useApp(designFitsHoop);
  const template = useHooping((s) => s.prefs.template);
  if (!settings) return null;
  const basting: BastingChoice = settings.basting ?? 'off';
  const margin = settings.basting_margin ?? DEFAULT_BASTING_MARGIN;
  return (
    <div className="k-hooping-design" role="group" aria-label={t('hooping.design.group')}>
      <div className="k-field">
        <div className="k-field-row stacked">
          <span className="k-field-label">{t('hooping.design.basting')}</span>
          <Segmented<BastingChoice>
            ariaLabel={t('hooping.design.basting')}
            value={basting}
            options={[
              { value: 'off', label: t('hooping.design.bastingOff') },
              { value: 'first', label: t('hooping.design.bastingFirst'), description: t('hooping.design.bastingFirstHint') },
              { value: 'before_first_stop', label: t('hooping.design.bastingStop'), description: t('hooping.design.bastingStopHint') },
            ]}
            onChange={(v) => void setBasting(c, v)}
          />
        </div>
        <div className="k-field-hint">{t('hooping.design.bastingHint')}</div>
      </div>
      {basting !== 'off' && (
        <NumberField
          label={t('hooping.design.bastingMargin')}
          hint={t('hooping.design.bastingMarginHint')}
          value={margin}
          min={BASTING_MARGIN_MIN}
          max={BASTING_MARGIN_MAX}
          step={0.5}
          decimals={1}
          unit={t('units.mm')}
          onPreview={(v) => previewBastingMargin(c, v)}
          onCommit={(v) => void setBastingMargin(c, v)}
          onCancel={() => c.cancelPreview()}
        />
      )}
      {hoopings.length > 0 ? (
        <div className="k-hooping-summary">
          <span>{t('hooping.design.sewnIn', { count: hoopings.length })}</span>
          <span className="k-inline-actions">
            <button type="button" className="k-btn ghost small" onClick={() => enterHoopingMode(c)}>
              {t('hooping.design.edit')}
            </button>
            {hoopingExportAvailable(c) && (
              <button type="button" className="k-btn ghost small" onClick={() => c.openDialog({ kind: 'export' })}>
                {t('hooping.design.export')}
              </button>
            )}
          </span>
        </div>
      ) : (
        hasObjects && (
          <div className={`k-hooping-summary${fits ? '' : ' warn'}`}>
            {!fits && <span>{t('hooping.design.tooBig')}</span>}
            <button type="button" className={`k-btn small${fits ? ' ghost' : ''}`} onClick={() => void splitOverHoopings(c)}>
              {t('hooping.actions.split')}
            </button>
          </div>
        )
      )}
      <SwitchRow label={t('hooping.design.template')} hint={t('hooping.design.templateHint')} checked={template} onChange={(v) => setTemplateGrid(c, v)} />
    </div>
  );
}
