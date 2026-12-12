// Machine choice in the Design panel (OU-03, D-44): built-in machines, "My machines" and the
// design's own copy; "Save as my machine" / "Edit my machine" with an Advanced editor (formats,
// needles, trimmer, colour change, trim mode, stitch limits, trim threshold, hoops incl. my
// hoops, notes); the My machines list with use / export / remove and import (`.kasmachine`).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, Save, Trash2, Upload } from 'lucide-react';
import type { CheckLimits, ColorChangeMode, Hoop, MachineProfile, TrimMode } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { machineLabel } from '../../app/labels';
import { currentMachine } from '../../store/store';
import { errorMessage } from '../../lib/format';
import {
  chooseMachine,
  exportMachine,
  importMachine,
  isUserMachineId,
  machineInputErrors,
  makeUserMachine,
  MACHINE_FORMATS,
  MAX_JUMP_RANGE,
  MAX_STITCH_RANGE,
  NEEDLES_RANGE,
  removeUserMachine,
  saveUserMachine,
  TRIM_THRESHOLD_RANGE,
} from '../../lib/userMachines';
import { Disclosure, FieldRow, NumberField, Segmented, Select, SwitchRow } from '../common/controls';
import { CheckLimitsGroup } from '../../issues/CheckLimits'; // wave Z (D-66)

/** Display name of a machine (user machines: brand + model). */
export function machineName(t: Parameters<typeof machineLabel>[0], m: MachineProfile): string {
  return isUserMachineId(m.id) ? [m.brand, m.model].filter(Boolean).join(' ') : machineLabel(t, m);
}

export function MachineSection() {
  const { t } = useTranslation();
  const c = useController();
  const machines = useApp((s) => s.machines);
  const mine = useApp((s) => s.userMachines);
  const machine = useApp(currentMachine);
  const machineId = useApp((s) => s.design?.settings.machine ?? '');
  const custom = useApp((s) => s.design?.settings.custom_machine ?? null);
  const [editing, setEditing] = useState(false);
  const fromDesign = custom && !mine.some((m) => m.id === custom.id) && !machines.some((m) => m.id === custom.id) ? custom : null;
  const find = (id: string): MachineProfile | undefined => machines.find((m) => m.id === id) ?? mine.find((m) => m.id === id) ?? (custom?.id === id ? custom : undefined);
  const mineCurrent = machine ? mine.find((m) => m.id === machine.id) : undefined;
  const use = (m: MachineProfile) => (machines.some((b) => b.id === m.id) ? void c.setMachine(m.id) : void chooseMachine(c, m));
  const doImport = async () => {
    try {
      const m = await importMachine(c, t('myMachines.import'));
      if (m) c.toast('success', t('myMachines.imported', { name: machineName(t, m) }));
    } catch (e) {
      const msg = errorMessage(e);
      c.toast('error', msg.startsWith('myMachines.') ? t(msg) : t('errors.open', { message: msg }));
    }
  };
  const doExport = async (m: MachineProfile) => {
    try {
      await exportMachine(c, m, t('myMachines.export'));
    } catch (e) {
      c.toast('error', t('errors.save', { message: errorMessage(e) }));
    }
  };

  return (
    <>
      <FieldRow label={t('machine.machine')} htmlFor="k-machine">
        <Select
          id="k-machine"
          ariaLabel={t('machine.machine')}
          value={machineId}
          options={[
            ...machines.map((m) => ({ value: m.id, label: machineLabel(t, m) })),
            ...mine.map((m) => ({ value: m.id, label: machineName(t, m), group: t('myMachines.title') })),
            ...(fromDesign ? [{ value: fromDesign.id, label: machineName(t, fromDesign), group: t('myMachines.fromDesign') }] : []),
          ]}
          onChange={(v) => {
            const m = find(v);
            if (m) use(m);
          }}
        />
      </FieldRow>
      {editing && machine ? (
        <MachineForm
          base={mineCurrent ?? machine}
          update={!!mineCurrent}
          onCancel={() => setEditing(false)}
          onSave={(m) => {
            saveUserMachine(c, m);
            setEditing(false);
            void chooseMachine(c, m);
            c.toast('success', t('myMachines.saved', { name: machineName(t, m) }));
          }}
        />
      ) : (
        <div className="k-inline-actions">
          {machine && (
            <button type="button" className="k-btn ghost small" onClick={() => setEditing(true)}>
              <Save size={14} aria-hidden /> {mineCurrent ? t('myMachines.edit') : t('myMachines.saveAs')}
            </button>
          )}
          <button type="button" className="k-btn ghost small" onClick={() => void doImport()}>
            <Upload size={14} aria-hidden /> {t('myMachines.import')}
          </button>
        </div>
      )}
      {mine.length > 0 && (
        <Disclosure title={t('myMachines.listTitle', { count: mine.length })}>
          <ul className="k-mini-list" aria-label={t('myMachines.title')}>
            {mine.map((m) => (
              <li key={m.id} className={m.id === machineId ? 'current' : undefined}>
                <span className="k-mini-main">
                  {machineName(t, m)}
                  <span className="k-muted"> · {m.formats.map((f) => f.toUpperCase()).join(', ')}</span>
                </span>
                <button type="button" className="k-btn ghost small" disabled={m.id === machineId} onClick={() => void chooseMachine(c, m)}>
                  {t('myMachines.use')}
                </button>
                <button
                  type="button"
                  className="k-icon-btn small"
                  aria-label={t('myMachines.exportNamed', { name: machineName(t, m) })}
                  title={t('myMachines.export')}
                  onClick={() => void doExport(m)}
                >
                  <Download size={13} />
                </button>
                <button
                  type="button"
                  className="k-icon-btn small"
                  aria-label={t('myMachines.removeNamed', { name: machineName(t, m) })}
                  title={t('myMachines.remove')}
                  onClick={() => removeUserMachine(c, m.id)}
                >
                  <Trash2 size={13} />
                </button>
              </li>
            ))}
          </ul>
          <p className="k-field-hint">{t('myMachines.listHint')}</p>
        </Disclosure>
      )}
    </>
  );
}

type TrimKind = TrimMode['type'];

function MachineForm({ base, update, onSave, onCancel }: { base: MachineProfile; update: boolean; onSave: (m: MachineProfile) => void; onCancel: () => void }) {
  const { t } = useTranslation();
  const myHoops = useApp((s) => s.hoopPrefs.mine);
  const user = isUserMachineId(base.id);
  const [brand, setBrand] = useState(user ? base.brand : base.brand === 'Generic' ? '' : base.brand);
  const [model, setModel] = useState(user ? base.model : t('myMachines.defaultName', { name: base.brand === 'Generic' ? machineLabel(t, base) : base.model }));
  const [formats, setFormats] = useState<string[]>(base.formats.filter((f) => MACHINE_FORMATS.includes(f)));
  const [needles, setNeedles] = useState(base.needles);
  const [trimmer, setTrimmer] = useState(base.trimmer);
  const [colorChange, setColorChange] = useState<ColorChangeMode>(base.color_change);
  const [trimKind, setTrimKind] = useState<TrimKind>(base.trim_mode.type);
  const [trimJumps, setTrimJumps] = useState(base.trim_mode.type === 'jumps' ? base.trim_mode.count : 3);
  const [maxStitch, setMaxStitch] = useState(base.max_stitch);
  const [minStitch, setMinStitch] = useState(base.min_stitch);
  const [maxJump, setMaxJump] = useState(base.max_jump);
  const [trimThreshold, setTrimThreshold] = useState(base.trim_threshold);
  // hoops: the machine's own plus my hoops
  const allHoops: Hoop[] = [...base.hoops, ...myHoops.filter((h) => !base.hoops.some((b) => b.id === h.id))];
  const [hoopIds, setHoopIds] = useState<string[]>(base.hoops.map((h) => h.id));
  const [notes, setNotes] = useState(base.notes);
  const [limits, setLimits] = useState<CheckLimits | null>(base.check_limits ?? null);
  const [tried, setTried] = useState(false);
  const hoops = allHoops.filter((h) => hoopIds.includes(h.id));
  const errors = machineInputErrors({ brand, model, formats, hoops });
  const toggleFormat = (f: string) => setFormats(formats.includes(f) ? formats.filter((x) => x !== f) : [...formats, f]);
  const toggleHoop = (id: string) => setHoopIds(hoopIds.includes(id) ? hoopIds.filter((x) => x !== id) : [...hoopIds, id]);
  const preferred = formats[0] ?? '';
  const trimMode: TrimMode = trimKind === 'jumps' ? { type: 'jumps', count: trimJumps } : { type: trimKind };
  const title = update ? t('myMachines.edit') : t('myMachines.saveAs');

  return (
    <form
      className="k-inline-form"
      aria-label={title}
      onSubmit={(e) => {
        e.preventDefault();
        setTried(true);
        if (errors.length) return;
        const m = makeUserMachine(
          base,
          {
            brand,
            model,
            formats,
            needles,
            trimmer,
            color_change: colorChange,
            trim_mode: trimMode,
            max_stitch: maxStitch,
            min_stitch: minStitch,
            max_jump: maxJump,
            trim_threshold: trimThreshold,
            hoops,
            notes,
            check_limits: limits,
          },
          update ? base.id : undefined,
        );
        if (m) onSave(m);
      }}
    >
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-my-machine-brand">
          {t('myMachines.brand')}
        </label>
        <input id="k-my-machine-brand" className="k-input" value={brand} maxLength={60} onChange={(e) => setBrand(e.target.value)} autoFocus />
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-my-machine-model">
          {t('myMachines.model')}
        </label>
        <input id="k-my-machine-model" className="k-input" value={model} maxLength={60} onChange={(e) => setModel(e.target.value)} />
      </div>
      <FieldRow label={t('myMachines.formats')} stacked>
        <div className="k-chip-list" role="group" aria-label={t('myMachines.formats')}>
          {MACHINE_FORMATS.map((f) => (
            <button key={f} type="button" className={`k-chip small${formats.includes(f) ? ' selected' : ''}`} aria-pressed={formats.includes(f)} onClick={() => toggleFormat(f)}>
              {f.toUpperCase()}
            </button>
          ))}
        </div>
      </FieldRow>
      {formats.length > 1 && (
        <FieldRow label={t('myMachines.preferred')}>
          <Select
            ariaLabel={t('myMachines.preferred')}
            value={preferred}
            options={formats.map((f) => ({ value: f, label: f.toUpperCase() }))}
            onChange={(f) => setFormats([f, ...formats.filter((x) => x !== f)])}
          />
        </FieldRow>
      )}
      <NumberField label={t('myMachines.needles')} value={needles} min={NEEDLES_RANGE[0]} max={NEEDLES_RANGE[1]} step={1} decimals={0} onCommit={setNeedles} />
      <Disclosure title={t('props.advanced')}>
        <SwitchRow label={t('myMachines.trimmer')} hint={t('myMachines.trimmerHint')} checked={trimmer} onChange={setTrimmer} />
        <FieldRow label={t('myMachines.colorChange')} stacked>
          <Segmented<ColorChangeMode>
            ariaLabel={t('myMachines.colorChange')}
            value={colorChange}
            options={[
              { value: 'stop', label: t('myMachines.colorStop'), description: t('myMachines.colorStopHint') },
              { value: 'needle_change', label: t('myMachines.colorNeedle'), description: t('myMachines.colorNeedleHint') },
            ]}
            onChange={setColorChange}
          />
        </FieldRow>
        <FieldRow label={t('myMachines.trimMode')} stacked>
          <Segmented<TrimKind>
            ariaLabel={t('myMachines.trimMode')}
            value={trimKind}
            options={[
              { value: 'command', label: t('myMachines.trimCommand'), description: t('myMachines.trimCommandHint') },
              { value: 'jumps', label: t('myMachines.trimJumps'), description: t('myMachines.trimJumpsHint') },
              { value: 'none', label: t('myMachines.trimNone'), description: t('myMachines.trimNoneHint') },
            ]}
            onChange={setTrimKind}
          />
        </FieldRow>
        {trimKind === 'jumps' && (
          <NumberField label={t('myMachines.trimJumpCount')} value={trimJumps} min={1} max={9} step={1} decimals={0} onCommit={setTrimJumps} />
        )}
        <NumberField
          label={t('myMachines.maxStitch')}
          hint={t('myMachines.maxStitchHint')}
          value={maxStitch}
          min={MAX_STITCH_RANGE[0]}
          max={15}
          hardMax={MAX_STITCH_RANGE[1]}
          step={0.1}
          decimals={1}
          unit={t('units.mm')}
          onCommit={(v) => {
            setMaxStitch(v);
            if (minStitch > v / 4) setMinStitch(Math.round((v / 4) * 100) / 100);
          }}
        />
        <NumberField
          label={t('myMachines.minStitch')}
          hint={t('myMachines.minStitchHint')}
          value={minStitch}
          min={0}
          max={Math.max(0.05, maxStitch / 4)}
          step={0.05}
          decimals={2}
          unit={t('units.mm')}
          onCommit={setMinStitch}
        />
        <NumberField
          label={t('myMachines.maxJump')}
          hint={t('myMachines.maxJumpHint')}
          value={maxJump}
          min={MAX_JUMP_RANGE[0]}
          max={50}
          hardMax={MAX_JUMP_RANGE[1]}
          step={0.1}
          decimals={1}
          unit={t('units.mm')}
          onCommit={setMaxJump}
        />
        <NumberField
          label={t('myMachines.trimThreshold')}
          hint={t('myMachines.trimThresholdHint')}
          value={trimThreshold}
          min={TRIM_THRESHOLD_RANGE[0]}
          max={20}
          hardMax={TRIM_THRESHOLD_RANGE[1]}
          step={0.5}
          decimals={1}
          unit={t('units.mm')}
          onCommit={setTrimThreshold}
        />
        <FieldRow label={t('myMachines.hoops')} stacked>
          <div className="k-chip-list" role="group" aria-label={t('myMachines.hoops')}>
            {allHoops.map((h) => (
              <button
                key={h.id}
                type="button"
                className={`k-chip small${hoopIds.includes(h.id) ? ' selected' : ''}`}
                aria-pressed={hoopIds.includes(h.id)}
                onClick={() => toggleHoop(h.id)}
              >
                {h.name}
              </button>
            ))}
          </div>
        </FieldRow>
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-my-machine-notes">
            {t('myMachines.notes')}
          </label>
          <textarea id="k-my-machine-notes" className="k-input k-textarea" rows={2} value={notes} maxLength={1000} onChange={(e) => setNotes(e.target.value)} />
        </div>
      </Disclosure>
      <CheckLimitsGroup value={limits} onChange={setLimits} />
      {tried && errors.length > 0 && (
        <p className="k-field-error" role="alert">
          {errors.map((e) => t(e)).join(' ')}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="submit" className="k-btn small primary">
          {update ? t('myMachines.update') : t('myMachines.saveAndUse')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={onCancel}>
          {t('common.cancel')}
        </button>
      </div>
    </form>
  );
}
