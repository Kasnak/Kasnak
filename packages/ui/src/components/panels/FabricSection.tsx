// Fabric in the Design panel: the fabric picker (built-in, "My fabrics", the design's own), what
// the fabric changes, a clear backing / topping recommendation (EF-19), "Save as my fabric" with
// edited density factor / pull compensation / underlay strength / notes, and the My fabrics list
// with import / export as `.kasfabric` (EF-18, D-44).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, Layers, Droplets, Lightbulb, Save, Trash2, Upload } from 'lucide-react';
import type { FabricProfile, UnderlayStrength } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { fabricLabel } from '../../app/labels';
import { currentFabric } from '../../store/store';
import { formatNum, errorMessage } from '../../lib/format';
import { stabiliserAdvice } from '../../lib/stabiliser';
import {
  chooseFabric,
  exportFabric,
  importFabric,
  isUserFabricId,
  makeUserFabric,
  PULL_COMP_RANGE,
  removeUserFabric,
  saveUserFabric,
  SPACING_FACTOR_RANGE,
  type UserFabric,
} from '../../lib/userFabrics';
import { Disclosure, FieldRow, NumberField, Segmented, Select } from '../common/controls';

export function FabricSection() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const fabrics = useApp((s) => s.fabrics);
  const mine = useApp((s) => s.userFabrics);
  const fabric = useApp(currentFabric);
  const fabricId = useApp((s) => s.design?.settings.fabric ?? '');
  const custom = useApp((s) => s.design?.settings.custom_fabric ?? null);
  const [editing, setEditing] = useState(false);
  const fromDesign = custom && !mine.some((f) => f.id === custom.id) && !fabrics.some((f) => f.id === custom.id) ? custom : null;
  const options = [
    ...fabrics.map((f) => ({ value: f.id, label: fabricLabel(t, f).name })),
    ...mine.map((f) => ({ value: f.id, label: f.name, group: t('myFabrics.title') })),
    ...(fromDesign ? [{ value: fromDesign.id, label: fromDesign.name, group: t('myFabrics.fromDesign') }] : []),
  ];
  const find = (id: string): FabricProfile | undefined => fabrics.find((f) => f.id === id) ?? mine.find((f) => f.id === id) ?? (custom?.id === id ? custom : undefined);
  const mineCurrent = fabric ? mine.find((f) => f.id === fabric.id) : undefined;
  const advice = fabric ? stabiliserAdvice(mineCurrent ?? fabric) : null;
  const doImport = async () => {
    try {
      const f = await importFabric(c, t('myFabrics.import'));
      if (f) c.toast('success', t('myFabrics.imported', { name: f.name }));
    } catch (e) {
      const m = errorMessage(e);
      c.toast('error', m.startsWith('myFabrics.') ? t(m) : t('errors.open', { message: m }));
    }
  };
  const doExport = async (f: FabricProfile) => {
    try {
      await exportFabric(c, f, t('myFabrics.export'));
    } catch (e) {
      c.toast('error', t('errors.save', { message: errorMessage(e) }));
    }
  };

  return (
    <>
      <FieldRow label={t('fabric.fabric')} htmlFor="k-fabric">
        <Select
          id="k-fabric"
          ariaLabel={t('fabric.fabric')}
          value={fabricId}
          options={options}
          onChange={(v) => {
            const f = find(v);
            if (f) void chooseFabric(c, f);
          }}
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
      {advice && (
        <div className="k-stabiliser" role="note" aria-label={t('stabiliser.title')}>
          <h4>{t('stabiliser.title')}</h4>
          <p>
            <Layers size={14} aria-hidden /> <strong>{t('stabiliser.backing')}</strong> {t(`stabiliser.backings.${advice.backing}`)}
          </p>
          <p>
            <Droplets size={14} aria-hidden /> <strong>{t('stabiliser.topping')}</strong> {t(`stabiliser.toppings.${advice.topping}`)}
          </p>
          {advice.tip && (
            <p className="k-muted">
              <Lightbulb size={14} aria-hidden /> {t(`stabiliser.tips.${advice.tip}`)}
            </p>
          )}
        </div>
      )}
      {editing && fabric ? (
        <SaveFabricForm
          base={mineCurrent ?? fabric}
          update={!!mineCurrent}
          onCancel={() => setEditing(false)}
          onSave={(f) => {
            saveUserFabric(c, f);
            setEditing(false);
            void chooseFabric(c, f);
            c.toast('success', t('myFabrics.saved', { name: f.name }));
          }}
        />
      ) : (
        <div className="k-inline-actions">
          {fabric && (
            <button type="button" className="k-btn ghost small" onClick={() => setEditing(true)}>
              <Save size={14} aria-hidden /> {mineCurrent ? t('myFabrics.edit') : t('myFabrics.saveAs')}
            </button>
          )}
          <button type="button" className="k-btn ghost small" onClick={() => void doImport()}>
            <Upload size={14} aria-hidden /> {t('myFabrics.import')}
          </button>
        </div>
      )}
      {mine.length > 0 && (
        <Disclosure title={t('myFabrics.listTitle', { count: mine.length })}>
          <ul className="k-mini-list" aria-label={t('myFabrics.title')}>
            {mine.map((f) => (
              <li key={f.id} className={f.id === fabricId ? 'current' : undefined}>
                <span className="k-mini-main">
                  {f.name}
                  <span className="k-muted"> · ×{formatNum(f.spacing_factor, i18n.language, 2)}</span>
                </span>
                <button type="button" className="k-btn ghost small" disabled={f.id === fabricId} onClick={() => void chooseFabric(c, f)}>
                  {t('myFabrics.use')}
                </button>
                <button
                  type="button"
                  className="k-icon-btn small"
                  aria-label={t('myFabrics.exportNamed', { name: f.name })}
                  title={t('myFabrics.export')}
                  onClick={() => void doExport(f)}
                >
                  <Download size={13} />
                </button>
                <button
                  type="button"
                  className="k-icon-btn small"
                  aria-label={t('myFabrics.removeNamed', { name: f.name })}
                  title={t('myFabrics.remove')}
                  onClick={() => removeUserFabric(c, f.id)}
                >
                  <Trash2 size={13} />
                </button>
              </li>
            ))}
          </ul>
          <p className="k-field-hint">{t('myFabrics.listHint')}</p>
        </Disclosure>
      )}
    </>
  );
}

function SaveFabricForm({ base, update, onSave, onCancel }: { base: FabricProfile; update: boolean; onSave: (f: UserFabric) => void; onCancel: () => void }) {
  const { t } = useTranslation();
  const baseName = isUserFabricId(base.id) ? base.name : t('myFabrics.defaultName', { name: fabricLabel(t, base).name });
  const [name, setName] = useState(baseName);
  const [factor, setFactor] = useState(base.spacing_factor);
  const [pull, setPull] = useState(base.pull_comp_add);
  const [underlay, setUnderlay] = useState<UnderlayStrength>(base.underlay);
  const [notes, setNotes] = useState(isUserFabricId(base.id) ? base.notes : fabricLabel(t, base).notes);
  const [tried, setTried] = useState(false);
  const bad = !name.trim();
  return (
    <form
      className="k-inline-form"
      aria-label={update ? t('myFabrics.edit') : t('myFabrics.saveAs')}
      onSubmit={(e) => {
        e.preventDefault();
        setTried(true);
        if (bad) return;
        onSave(makeUserFabric(base, { name, spacing_factor: factor, pull_comp_add: pull, underlay, notes }, update ? base.id : undefined));
      }}
    >
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-my-fabric-name">
          {t('myFabrics.name')}
        </label>
        <input id="k-my-fabric-name" className="k-input" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
      </div>
      <NumberField
        label={t('myFabrics.factor')}
        hint={t('myFabrics.factorHint')}
        value={factor}
        min={SPACING_FACTOR_RANGE[0]}
        max={SPACING_FACTOR_RANGE[1]}
        step={0.05}
        decimals={2}
        unit="×"
        slider
        onPreview={setFactor}
        onCommit={setFactor}
      />
      <NumberField
        label={t('myFabrics.pull')}
        hint={t('myFabrics.pullHint')}
        value={pull}
        min={PULL_COMP_RANGE[0]}
        max={PULL_COMP_RANGE[1]}
        step={0.05}
        decimals={2}
        unit={t('units.mm')}
        slider
        onPreview={setPull}
        onCommit={setPull}
      />
      <FieldRow label={t('myFabrics.underlay')} stacked>
        <Segmented<UnderlayStrength>
          ariaLabel={t('myFabrics.underlay')}
          value={underlay}
          options={(['light', 'standard', 'strong'] as UnderlayStrength[]).map((u) => ({ value: u, label: t(`myFabrics.underlays.${u}`) }))}
          onChange={setUnderlay}
        />
      </FieldRow>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-my-fabric-notes">
          {t('myFabrics.notes')}
        </label>
        <textarea id="k-my-fabric-notes" className="k-input k-textarea" rows={3} value={notes} onChange={(e) => setNotes(e.target.value)} />
      </div>
      {tried && bad && (
        <p className="k-field-error" role="alert">
          {t('myFabrics.errorName')}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="submit" className="k-btn small primary">
          {update ? t('myFabrics.update') : t('myFabrics.saveAndUse')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={onCancel}>
          {t('common.cancel')}
        </button>
      </div>
    </form>
  );
}
