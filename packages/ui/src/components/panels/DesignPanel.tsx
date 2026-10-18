// Nothing selected: design-wide settings (name, machine, hoop, fabric, thresholds, palette).

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../../app/context';
import { cmdLabel, fabricLabel, machineLabel } from '../../app/labels';
import { currentFabric, currentMachine, documentName, isGenericName } from '../../store/store';
import { Disclosure, FieldRow, NumberField, Section, Select, SwitchRow } from '../common/controls';
import { PaletteEditor } from './PaletteEditor';
import { BackdropSection } from './BackdropSection';
import { NewStitchSection } from './NewStitchPickers';
import { formatInt, formatNum } from '../../lib/format';
import { durationText } from '../../app/time';

export function DesignPanel() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const machines = useApp((s) => s.machines);
  const fabrics = useApp((s) => s.fabrics);
  const machine = useApp(currentMachine);
  const fabric = useApp(currentFabric);
  const stats = useApp((s) => s.stats);
  // Placeholder names ("Untitled") show as an empty field with the display name as hint.
  const ownName = isGenericName(design?.meta.name, t('app.untitled')) ? '' : (design?.meta.name ?? '');
  const displayName = useApp((s) => documentName(s, t('app.untitled')));
  const [name, setName] = useState(ownName);
  useEffect(() => setName(ownName), [ownName]);
  if (!design) return null;
  const st = design.settings;
  const machineDefaultTrim = machine?.trim_threshold ?? 2;

  return (
    <div className="k-panel-scroll">
      <div className="k-panel-intro">
        <h2>{t('design.title')}</h2>
        <p>{t('design.intro')}</p>
      </div>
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
        {stats && stats.object_count > 0 && (
          <dl className="k-stats-grid">
            <dt>{t('status.size')}</dt>
            <dd>
              {formatNum(stats.width_mm, i18n.language)} × {formatNum(stats.height_mm, i18n.language)} {t('units.mm')}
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
        <FieldRow label={t('machine.machine')} htmlFor="k-machine">
          <Select
            id="k-machine"
            ariaLabel={t('machine.machine')}
            value={st.machine}
            options={machines.map((m) => ({ value: m.id, label: machineLabel(t, m) }))}
            onChange={(v) => void c.setMachine(v)}
          />
        </FieldRow>
        {machine && (
          <FieldRow label={t('machine.hoop')} htmlFor="k-hoop">
            <Select
              id="k-hoop"
              ariaLabel={t('machine.hoop')}
              value={st.hoop ?? machine.hoops[0]?.id ?? ''}
              options={machine.hoops.map((h) => ({ value: h.id, label: h.name }))}
              onChange={(v) => void c.setSettings({ hoop: v }, cmdLabel('cmd.hoop'))}
            />
          </FieldRow>
        )}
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
        <FieldRow label={t('fabric.fabric')} htmlFor="k-fabric">
          <Select
            id="k-fabric"
            ariaLabel={t('fabric.fabric')}
            value={st.fabric}
            options={fabrics.map((f) => ({ value: f.id, label: fabricLabel(t, f).name }))}
            onChange={(v) => void c.setSettings({ fabric: v }, cmdLabel('cmd.fabric'))}
          />
        </FieldRow>
        {fabric && (
          <div className="k-fabric-notes">
            <p>{fabricLabel(t, fabric).notes}</p>
            <p className="k-muted">
              {t('fabric.adjust', {
                density: formatNum(fabric.spacing_factor, i18n.language, 2),
                pull: formatNum(fabric.pull_comp_add, i18n.language, 2),
                underlay: t(`fabric.underlay.${fabric.underlay}`),
              })}
            </p>
          </div>
        )}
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
        </Disclosure>
      </Section>
      <BackdropSection />
      <NewStitchSection />
      <PaletteEditor />
    </div>
  );
}
