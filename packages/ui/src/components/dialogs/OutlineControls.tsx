// Contour options of image → embroidery and "Digitize region": colour (Auto = the darkest line
// colour, or a thread from the palette / thread chart / any colour) and stitch (running, triple,
// satin + width). Bound to the remembered digitize choices.

import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { useApp, useController } from '../../app/context';
import { EMPTY_THREADS } from '../../store/store';
import type { DigitizePrefs } from '../../lib/digitizePrefs';
import { NumberInput } from '../common/NumberInput';
import { FieldRow, Select } from '../common/controls';

export function OutlineColorPicker({ value, onChange }: { value: string | null; onChange: (v: string | null) => void }) {
  const { t } = useTranslation();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const chartId = useApp((s) => s.design?.settings.thread_chart ?? null);
  const chart = useApp((s) => s.charts.find((x) => x.id === chartId) ?? null);
  const label = value ? value.toUpperCase() : t('digitize.outlineAuto');
  return (
    <Popover.Root>
      <Popover.Trigger className="k-btn small k-outline-color" aria-label={`${t('digitize.outlineColor')}: ${label}`}>
        {value ? <span className="k-swatch small" style={{ background: value }} aria-hidden /> : null}
        {label}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-outline-popover" sideOffset={6} collisionPadding={8}>
          <Popover.Close asChild>
            <button type="button" className={`k-btn small${value === null ? ' primary' : ''}`} onClick={() => onChange(null)}>
              {t('digitize.outlineAuto')}
            </button>
          </Popover.Close>
          <p className="k-field-hint">{t('digitize.outlineAutoHint')}</p>
          <div className="k-outline-swatches" role="listbox" aria-label={t('digitize.outlinePalette')}>
            {palette.map((th, i) => (
              <Popover.Close asChild key={`p${i}`}>
                <button type="button" role="option" aria-selected={value === th.color.toLowerCase()} className="k-outline-swatch" style={{ background: th.color }} title={th.name} aria-label={th.name} onClick={() => onChange(th.color.toLowerCase())} />
              </Popover.Close>
            ))}
          </div>
          {chart && chart.threads.length > 0 && (
            <>
              <div className="k-preview-label">{chart.name}</div>
              <div className="k-outline-swatches chart" role="listbox" aria-label={chart.name}>
                {chart.threads.slice(0, 60).map((th, i) => (
                  <Popover.Close asChild key={`c${i}`}>
                    <button
                      type="button"
                      role="option"
                      aria-selected={value === th.color.toLowerCase()}
                      className="k-outline-swatch"
                      style={{ background: th.color }}
                      title={`${th.name}${th.code ? ` ${th.code}` : ''}`}
                      aria-label={th.name}
                      onClick={() => onChange(th.color.toLowerCase())}
                    />
                  </Popover.Close>
                ))}
              </div>
            </>
          )}
          <label className="k-inline-field">
            {t('digitize.outlineCustom')}
            <input type="color" aria-label={t('digitize.outlineCustom')} value={value ?? '#1b1b1b'} onChange={(e) => onChange(e.target.value.toLowerCase())} />
          </label>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** Contour colour + stitch (+ width for satin), as field rows (dialog) or inline (tool chip). */
export function OutlineControls({ inline = false }: { inline?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const p = useApp((s) => s.digitizePrefs);
  const styles = (['run', 'bean', 'satin'] as const).map((v) => ({ value: v, label: t(`digitize.outlineStyles.${v}`) }));
  const color = <OutlineColorPicker value={p.outline_color} onChange={(v) => c.setDigitizePrefs({ outline_color: v })} />;
  const style = (
    <Select<DigitizePrefs['outline_style']> ariaLabel={t('digitize.outlineStyle')} value={p.outline_style} options={styles} onChange={(v) => c.setDigitizePrefs({ outline_style: v })} />
  );
  const width = (
    <NumberInput value={p.outline_width_mm} min={0.3} max={10} step={0.1} decimals={1} unit={t('units.mm')} ariaLabel={t('digitize.outlineWidth')} onCommit={(v) => c.setDigitizePrefs({ outline_width_mm: v })} />
  );
  if (inline) {
    return (
      <>
        {color}
        {style}
        {p.outline_style === 'satin' && width}
      </>
    );
  }
  return (
    <div className="k-outline-controls">
      <FieldRow label={t('digitize.outlineColor')}>{color}</FieldRow>
      <FieldRow label={t('digitize.outlineStyle')}>{style}</FieldRow>
      {p.outline_style === 'satin' && <FieldRow label={t('digitize.outlineWidth')}>{width}</FieldRow>}
    </div>
  );
}
