// Nothing selected: design-wide settings (name and info, machine, hoop, fabric + stabiliser,
// jumps and trims, start / end point, tracing image, new objects, palette, units).

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../../app/context';
import { currentMachine, documentName, isGenericName } from '../../store/store';
import { Disclosure, NumberField, Section, SwitchRow } from '../common/controls';
import { PaletteEditor } from './PaletteEditor';
import { BackdropSection } from './BackdropSection';
import { NewStitchSection } from './NewStitchPickers';
import { formatInt, formatNum } from '../../lib/format';
import { formatLength } from '../../lib/units';
import { durationText } from '../../app/time';
import { HoopSection } from './HoopSection';
import { FabricSection } from './FabricSection';
import { DesignInfoFields, DesignPointsSection, TravelLengthField } from './DesignPointsSection';
import { UnitsPicker } from './UnitsPicker';
import { DefaultsNotice } from './DefaultsNotice';
import { MachineSection } from './MachineSection';
import { useLengthUnit } from '../common/useLengthUnit';
// ui-production (K3): thread usage (CO-13), needle map summary (CO-14)
import { ThreadUsageSection } from '../../production/ThreadUsageSection';
import { NeedleSummary } from '../../production/NeedleSummary';
// ui-hooping (K5): basting (HO-10), multi-hooping summary, hoop template grid (HO-06)
import { DesignHoopingSection } from '../../hooping/DesignHoopingSection';
// ui-decor (K5): lace mode, motifs, styles
import { DesignDecorSection } from '../../decor/DesignDecorSection';

export function DesignPanel() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const machine = useApp(currentMachine);
  const stats = useApp((s) => s.stats);
  const unit = useLengthUnit();
  // Placeholder names ("Untitled") show as an empty field with the display name as hint.
  const ownName = isGenericName(design?.meta.name, t('app.untitled')) ? '' : (design?.meta.name ?? '');
  const displayName = useApp((s) => documentName(s, t('app.untitled')));
  const [name, setName] = useState(ownName);
  useEffect(() => setName(ownName), [ownName]);
  if (!design) return null;
  const st = design.settings;
  const machineDefaultTrim = machine?.trim_threshold ?? 2;
  const len = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: 1 });
  const hasInfo = !!(design.meta.author || design.meta.notes);
  const hasPoints = (st.start && st.start.type !== 'auto') || (st.end && st.end.type !== 'auto');

  return (
    <div className="k-panel-scroll">
      <div className="k-panel-intro">
        <h2>{t('design.title')}</h2>
        <p>{t('design.intro')}</p>
      </div>
      <DefaultsNotice />
      <Section title={t('design.general')}>
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-design-name">
            {t('design.name')}
          </label>
          <input
            id="k-design-name"
            className="k-input"
            value={name}
            placeholder={displayName}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => name.trim() !== ownName && void c.rename(name.trim())}
            onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
          />
        </div>
        <Disclosure title={t('designInfo.title')} defaultOpen={hasInfo}>
          <DesignInfoFields />
        </Disclosure>
        {stats && stats.object_count > 0 && (
          <dl className="k-stats-grid">
            <dt>{t('status.size')}</dt>
            <dd>
              {len(stats.width_mm)} × {len(stats.height_mm)} {unit === 'mm' ? t('units.mm') : t('units.in')}
            </dd>
            <dt>{t('status.stitches')}</dt>
            <dd>{formatInt(stats.stitch_count, i18n.language)}</dd>
            <dt>{t('status.threads')}</dt>
            <dd>
              {stats.distinct_threads} <span className="k-muted">· {t('counts.colorChanges', { count: stats.color_changes })}</span>
            </dd>
            <dt>{t('status.time')}</dt>
            <dd>{durationText(t, stats.estimated_seconds)}</dd>
          </dl>
        )}
      </Section>
      <Section title={t('machine.title')}>
        <MachineSection />
        {machine && <HoopSection />}
        {/* ui-hooping (K5) */}
        {machine && <DesignHoopingSection />}
        {/* ui-production (K3, CO-14) */}
        {machine && <NeedleSummary />}
        {machine && (
          <p className="k-field-hint">
            {t('machine.summary', {
              formats: machine.formats.map((f) => f.toUpperCase()).join(', '),
              count: machine.needles,
            })}
            {machine.notes ? ` ${machine.notes}` : ''}
          </p>
        )}
      </Section>
      <Section title={t('fabric.title')}>
        <FabricSection />
        <Disclosure title={t('design.connections')}>
          <NumberField
            label={t('design.travel')}
            hint={t('design.travelHint')}
            value={st.travel_threshold}
            min={0}
            max={10}
            step={0.5}
            decimals={1}
            unit={t('units.mm')}
            onCommit={(v) => void c.setSettings({ travel_threshold: v })}
          />
          <SwitchRow
            label={t('design.trimDefault', { value: formatNum(machineDefaultTrim, i18n.language) })}
            checked={st.trim_threshold === null}
            onChange={(v) => void c.setSettings({ trim_threshold: v ? null : machineDefaultTrim })}
          />
          {st.trim_threshold !== null && (
            <NumberField
              label={t('design.trim')}
              hint={t('design.trimHint')}
              value={st.trim_threshold}
              min={0.5}
              max={20}
              step={0.5}
              decimals={1}
              unit={t('units.mm')}
              onCommit={(v) => void c.setSettings({ trim_threshold: v })}
            />
          )}
          <Disclosure title={t('props.advanced')}>
            <TravelLengthField />
          </Disclosure>
        </Disclosure>
        <Disclosure title={t('designPoints.title')} defaultOpen={!!hasPoints}>
          <DesignPointsSection />
        </Disclosure>
      </Section>
      <BackdropSection />
      <NewStitchSection />
      {/* ui-decor (K5): free-standing lace (SP-02), the design's motifs, shared styles */}
      <DesignDecorSection />
      <PaletteEditor />
      {/* ui-production (K3, CO-13) */}
      <ThreadUsageSection />
      <Section title={t('unitsPref.section')}>
        <UnitsPicker />
      </Section>
    </div>
  );
}
