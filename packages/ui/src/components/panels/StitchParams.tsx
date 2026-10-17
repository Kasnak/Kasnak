// Parameters of the current stitch type, underlay and lock stitches.

import { useTranslation } from 'react-i18next';
import { Plus, Trash2 } from 'lucide-react';
import {
  defaultUnderlayLayer,
  type KObject,
  type LockSettings,
  type StitchKind,
  type Underlay,
  type UnderlayKind,
  type UnderlayLayer,
} from '@kasnak/engine-api';
import { useController } from '../../app/context';
import { isCentreLine, isClosedShape, objectAngle, withAngle } from '../../lib/objects';
import { AngleControl } from './AngleControl';
import { CMD_STITCH, decodeBuffer } from '../../lib/stitchBuffer';
import { Disclosure, FieldRow, NumberField, Section, Segmented, Select, SwitchRow } from '../common/controls';
import { LOCK_STYLES, PARAMS, UNDERLAY_KINDS, type ParamDef } from './paramDefs';
import type { Mutator } from './useObjectEdit';
import { cmdLabel } from '../../app/labels';

interface EditProps {
  obj: KObject;
  preview: (m: Mutator) => void;
  commit: (m: Mutator, label: string) => void;
  cancel: () => void;
}

const unitText = (t: (k: string) => string, unit: string) =>
  unit === 'mm' ? t('units.mm') : unit === 'deg' ? '°' : unit === '%' ? '%' : unit === 'x' ? '×' : '';

function withParam(o: KObject, key: string, value: number | boolean): KObject {
  return { ...o, stitch: { ...o.stitch, [key]: value } as StitchKind };
}

function ParamField({ def, obj, preview, commit, cancel }: EditProps & { def: ParamDef }) {
  const { t } = useTranslation();
  const params = obj.stitch as unknown as Record<string, number | boolean>;
  const label = t(`params.${obj.stitch.type}.${def.key}`, { defaultValue: t(`params.${def.key}`) });
  const hint = t(`paramHints.${obj.stitch.type}.${def.key}`, { defaultValue: t(`paramHints.${def.key}`, { defaultValue: '' }) }) || undefined;
  const undoLabel = cmdLabel('cmd.param', { name: `$t:params.${def.key}` });
  if (def.kind === 'bool') {
    return <SwitchRow label={label} hint={hint} checked={!!params[def.key]} onChange={(v) => commit((o) => withParam(o, def.key, v), undoLabel)} />;
  }
  if (def.kind === 'choice') {
    const cur = Number(params[def.key]);
    return (
      <FieldRow label={label}>
        <Select
          ariaLabel={label}
          value={String(cur)}
          options={def.options.map((v) => ({ value: String(v), label: t(`choices.${def.key}.${v}`, { defaultValue: String(v) }) }))}
          onChange={(v) => commit((o) => withParam(o, def.key, Number(v)), undoLabel)}
        />
      </FieldRow>
    );
  }
  return (
    <NumberField
      label={label}
      hint={hint}
      value={Number(params[def.key])}
      min={def.min}
      max={def.max}
      step={def.step}
      decimals={def.decimals}
      unit={unitText(t, def.unit)}
      slider={def.slider}
      hardMin={def.unit === 'deg' ? -360 : def.min}
      hardMax={def.unit === 'deg' ? 360 : def.max}
      onPreview={(v) => preview((o) => withParam(o, def.key, v))}
      onCommit={(v) => commit((o) => withParam(o, def.key, v), undoLabel)}
      onCancel={cancel}
    />
  );
}

export function StitchParams(props: EditProps & { advancedFeature: boolean }) {
  const { t } = useTranslation();
  const { obj, advancedFeature } = props;
  const defs = (PARAMS[obj.stitch.type] ?? []).filter((d) => {
    if (d.kind !== 'choice' && d.pro && !advancedFeature) return false;
    if (d.kind === 'number' && d.centreLineOnly && !isCentreLine(obj)) return false;
    return true;
  });
  // Satin on a closed path: a border along the outline (centre line) or auto columns filling it.
  const satinMode =
    obj.stitch.type === 'satin' && obj.shape.type === 'path' && isClosedShape(obj.shape) ? (obj.stitch.centre_line ? 'border' : 'fill') : null;
  const hasAngle = obj.stitch.type === 'fill' || obj.stitch.type === 'satin';
  const angle = objectAngle(obj);
  if (!defs.length && !satinMode && !hasAngle && obj.stitch.type !== 'contour') return null;
  const common = defs.filter((d) => !d.advanced);
  const advanced = defs.filter((d) => d.advanced);
  return (
    <>
      {satinMode && (
        <FieldRow label={t('satinMode.label')} stacked>
          <Segmented<'border' | 'fill'>
            ariaLabel={t('satinMode.label')}
            value={satinMode}
            options={[
              { value: 'border', label: t('satinMode.border'), description: t('satinMode.borderHint') },
              { value: 'fill', label: t('satinMode.fill'), description: t('satinMode.fillHint') },
            ]}
            onChange={(m) =>
              props.commit(
                (o) => (o.stitch.type === 'satin' ? { ...o, stitch: { ...o.stitch, centre_line: m === 'border' } } : o),
                cmdLabel(m === 'border' ? 'cmd.satinBorder' : 'cmd.satinFill'),
              )
            }
          />
        </FieldRow>
      )}
      {satinMode && <p className="k-field-hint">{t(satinMode === 'border' ? 'satinMode.borderHint' : 'satinMode.fillHint')}</p>}
      {hasAngle && (
        <AngleControl
          angle={angle ?? null}
          allowAuto={obj.stitch.type === 'satin'}
          hint={
            obj.stitch.type === 'fill' ? t('paramHints.angle_deg') : angle === null ? t('angle.autoHintSatin') : t('angle.handleHint')
          }
          onPreview={(a) => props.preview((o) => withAngle(o, a))}
          onCommit={(a) => props.commit((o) => withAngle(o, a), cmdLabel('cmd.stitchAngle'))}
          onCancel={props.cancel}
        />
      )}
      {obj.stitch.type === 'contour' && <p className="k-field-hint k-angle-none">{t('angle.contourHint')}</p>}
      {common.map((d) => (
        <ParamField key={d.key} def={d} {...props} />
      ))}
      {advanced.length > 0 && (
        <Disclosure title={t('props.advanced')}>
          {advanced.map((d) => (
            <ParamField key={d.key} def={d} {...props} />
          ))}
        </Disclosure>
      )}
    </>
  );
}

// ----- underlay -------------------------------------------------------------------------------

export function UnderlaySection(props: EditProps & { advancedFeature: boolean }) {
  const { t } = useTranslation();
  const { obj, commit, preview, cancel, advancedFeature } = props;
  if (!['satin', 'fill', 'contour', 'applique'].includes(obj.stitch.type) && obj.shape.type !== 'text') return null;
  const u = obj.underlay;
  const label = cmdLabel('cmd.underlay');
  const setUnderlay = (n: Underlay) => (o: KObject): KObject => ({ ...o, underlay: n });
  const modes: { value: Underlay['mode']; label: string }[] = [
    { value: 'auto', label: t('underlay.auto') },
    { value: 'none', label: t('underlay.none') },
  ];
  if (advancedFeature || u.mode === 'manual') modes.push({ value: 'manual', label: t('underlay.manual') });
  const layers = u.mode === 'manual' ? u.layers : [];
  const setLayer = (i: number, patch: Partial<UnderlayLayer>) =>
    setUnderlay({ mode: 'manual', layers: layers.map((l, j) => (j === i ? { ...l, ...patch } : l)) });

  return (
    <Section title={t('underlay.title')}>
      <Segmented
        ariaLabel={t('underlay.title')}
        value={u.mode}
        options={modes}
        onChange={(m) => {
          const next: Underlay = m === 'manual' ? { mode: 'manual', layers: layers.length ? layers : [defaultUnderlayLayer()] } : { mode: m };
          commit(setUnderlay(next), label);
        }}
      />
      <p className="k-field-hint">{t(`underlay.${u.mode}Hint`)}</p>
      {u.mode === 'manual' &&
        layers.map((layer, i) => (
          <div className="k-layer-card" key={i}>
            <div className="k-layer-head">
              <Select
                ariaLabel={t('underlay.kind')}
                value={layer.kind}
                options={UNDERLAY_KINDS.map((k) => ({ value: k, label: t(`underlay.kinds.${k}`) }))}
                onChange={(k) => commit(setLayer(i, { kind: k as UnderlayKind }), label)}
              />
              <button
                type="button"
                className="k-icon-btn small"
                aria-label={t('underlay.removeLayer')}
                title={t('underlay.removeLayer')}
                onClick={() => commit(setUnderlay({ mode: 'manual', layers: layers.filter((_, j) => j !== i) }), label)}
              >
                <Trash2 size={14} />
              </button>
            </div>
            <NumberField
              label={t('params.spacing')}
              value={layer.spacing}
              min={0.5}
              max={6}
              step={0.1}
              decimals={1}
              unit={t('units.mm')}
              onPreview={(v) => preview(setLayer(i, { spacing: v }))}
              onCommit={(v) => commit(setLayer(i, { spacing: v }), label)}
              onCancel={cancel}
            />
            <NumberField
              label={t('params.stitch_length')}
              value={layer.stitch_length}
              min={1}
              max={6}
              step={0.1}
              decimals={1}
              unit={t('units.mm')}
              onPreview={(v) => preview(setLayer(i, { stitch_length: v }))}
              onCommit={(v) => commit(setLayer(i, { stitch_length: v }), label)}
              onCancel={cancel}
            />
            <NumberField
              label={t('underlay.inset')}
              value={layer.inset}
              min={0}
              max={3}
              step={0.05}
              decimals={2}
              unit={t('units.mm')}
              onPreview={(v) => preview(setLayer(i, { inset: v }))}
              onCommit={(v) => commit(setLayer(i, { inset: v }), label)}
              onCancel={cancel}
            />
            <NumberField
              label={t('underlay.angleOffset')}
              value={layer.angle_offset_deg}
              min={-180}
              max={180}
              step={1}
              decimals={0}
              unit="°"
              onPreview={(v) => preview(setLayer(i, { angle_offset_deg: v }))}
              onCommit={(v) => commit(setLayer(i, { angle_offset_deg: v }), label)}
              onCancel={cancel}
            />
          </div>
        ))}
      {u.mode === 'manual' && (
        <button
          type="button"
          className="k-btn ghost small"
          onClick={() => commit(setUnderlay({ mode: 'manual', layers: [...layers, defaultUnderlayLayer()] }), label)}
        >
          <Plus size={14} aria-hidden /> {t('underlay.addLayer')}
        </button>
      )}
    </Section>
  );
}

// ----- locks --------------------------------------------------------------------------------------

export function LocksSection(props: EditProps) {
  const { t } = useTranslation();
  const { obj, commit, preview, cancel } = props;
  const l = obj.locks;
  const label = cmdLabel('cmd.locks');
  const set = (patch: Partial<LockSettings>) => (o: KObject): KObject => ({ ...o, locks: { ...o.locks, ...patch } });
  return (
    <Section title={t('locks.title')}>
      <SwitchRow label={t('locks.tieIn')} checked={l.tie_in} onChange={(v) => commit(set({ tie_in: v }), label)} />
      <SwitchRow label={t('locks.tieOff')} checked={l.tie_off} onChange={(v) => commit(set({ tie_off: v }), label)} />
      <Disclosure title={t('props.advanced')}>
        <FieldRow label={t('locks.style')}>
          <Select
            ariaLabel={t('locks.style')}
            value={l.style}
            options={LOCK_STYLES.map((s) => ({ value: s, label: t(`locks.styles.${s}`) }))}
            onChange={(v) => commit(set({ style: v }), label)}
          />
        </FieldRow>
        <NumberField
          label={t('locks.length')}
          value={l.length}
          min={0.3}
          max={2}
          step={0.05}
          decimals={2}
          unit={t('units.mm')}
          onPreview={(v) => preview(set({ length: v }))}
          onCommit={(v) => commit(set({ length: v }), label)}
          onCancel={cancel}
        />
        <NumberField
          label={t('locks.count')}
          value={l.count}
          min={1}
          max={8}
          step={1}
          decimals={0}
          onPreview={(v) => preview(set({ count: Math.round(v) }))}
          onCommit={(v) => commit(set({ count: Math.round(v) }), label)}
          onCancel={cancel}
        />
      </Disclosure>
    </Section>
  );
}

/**
 * Entry/exit points: automatic (chosen by the planner) or pinned. "Pin" fixes the current
 * automatic point (first / last stitch of the object); pinned points can be dragged on canvas.
 */
export function EntryExitSection({ obj, commit }: EditProps) {
  const { t } = useTranslation();
  const c = useController();
  if (obj.shape.type === 'stitches') return null;
  const pin = async (which: 'entry' | 'exit') => {
    const buf = await c.engine.objectStitches(obj.id).catch(() => null);
    if (!buf || buf.byteLength < 12) return;
    const d = decodeBuffer(buf);
    let idx = -1;
    if (which === 'entry') {
      for (let i = 0; i < d.count; i++) if (d.kind[i] === CMD_STITCH) { idx = i; break; }
    } else {
      for (let i = d.count - 1; i >= 0; i--) if (d.kind[i] === CMD_STITCH) { idx = i; break; }
    }
    if (idx < 0) return;
    const p = { x: d.x[idx], y: d.y[idx] };
    commit((o) => ({ ...o, [which]: p }), cmdLabel('cmd.entry'));
  };
  const row = (which: 'entry' | 'exit') => {
    const pinned = !!obj[which];
    return (
      <div className="k-pin-row">
        <span className={`k-pin-dot ${which}`} aria-hidden />
        <span className="k-pin-label">{t(`entry.${which}`)}</span>
        <span className="k-pin-state">{pinned ? t('entry.pinned') : t('entry.automatic')}</span>
        {pinned ? (
          <button type="button" className="k-btn ghost small" onClick={() => commit((o) => ({ ...o, [which]: undefined }), cmdLabel('cmd.entry'))}>
            {t('entry.unpin')}
          </button>
        ) : (
          <button type="button" className="k-btn ghost small" onClick={() => void pin(which)}>
            {t('entry.pin')}
          </button>
        )}
      </div>
    );
  };
  return (
    <Disclosure title={t('entry.title')}>
      {row('entry')}
      {row('exit')}
      <p className="k-field-hint">{t('entry.hint')}</p>
    </Disclosure>
  );
}
