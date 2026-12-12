// Parameters of the current stitch type, underlay and lock stitches — for one object or a
// multi-selection of the same stitch type (SE-14: the common value, or "Mixed").
// Smart defaults first; technical settings behind "Advanced", creative ones behind "Effects".

import { useTranslation } from 'react-i18next';
import { Plus, Trash2 } from 'lucide-react';
import {
  defaultUnderlayLayer,
  type KObject,
  type LockSettings,
  type SatinParams,
  type SatinTop,
  type SatinZigzag,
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
import { cmdLabel } from '../../app/labels';
import { editList, type EditProps } from './editProps';
import { common, stitchParam, withStitchField } from './legacy';
import {
  AngleLinesField,
  AppliqueCoverField,
  CornerField,
  GradientSection,
  HiddenEdgeRunRow,
  OpenPatternField,
  RemoveOverlapsRow,
  RoughEdgeSection,
  RunStyleSection,
  SatinCompensation,
} from './K2Params';
// FS-20 tartan sett, OS-15 multicolour satin lanes
import { SatinLanesEditor, TartanSettEditor } from './MultiColour';
// ui-decor (K5)
import { MotifParams } from '../../decor/MotifParams';
import { DecorStitchExtras } from '../../decor/DecorStitchExtras';

export type { EditProps } from './editProps';

const unitText = (t: (k: string) => string, unit: string) =>
  unit === 'mm' ? t('units.mm') : unit === 'deg' ? '°' : unit === '%' ? '%' : unit === 'x' ? '×' : '';

function ParamField({ def, ...p }: EditProps & { def: ParamDef }) {
  const { t } = useTranslation();
  const list = editList(p);
  const type = p.obj.stitch.type;
  const v = common(list, (o) => stitchParam(o, def.key));
  const label = t(`params.${type}.${def.key}`, { defaultValue: t(`params.${def.key}`) });
  const hint = t(`paramHints.${type}.${def.key}`, { defaultValue: t(`paramHints.${def.key}`, { defaultValue: '' }) }) || undefined;
  const undoLabel = cmdLabel('cmd.param', { name: `$t:params.${def.key}` });
  const set = (value: number | boolean) => (o: KObject) => (stitchParam(o, def.key) === value ? o : withStitchField(o, type, def.key, value));
  if (def.kind === 'bool') {
    return (
      <SwitchRow
        label={label}
        hint={hint}
        checked={!!v.value}
        mixed={v.mixed}
        mixedLabel={t('props.mixed')}
        onChange={(x) => p.commit(set(x), undoLabel)}
      />
    );
  }
  if (def.kind === 'choice') {
    const cur = v.mixed ? '' : String(Number(v.value));
    const options = def.options.map((x) => ({ value: String(x), label: t(`choices.${def.key}.${x}`, { defaultValue: String(x) }) }));
    return (
      <FieldRow label={label}>
        <Select
          ariaLabel={label}
          value={cur}
          options={v.mixed ? [{ value: '', label: t('props.mixed'), disabled: true }, ...options] : options}
          onChange={(x) => x !== '' && p.commit(set(Number(x)), undoLabel)}
        />
      </FieldRow>
    );
  }
  const scale = def.scale ?? 1;
  const integer = def.decimals === 0 && scale === 1;
  const toStored = (x: number) => (integer ? Math.round(x) : x / scale);
  return (
    <NumberField
      label={label}
      hint={hint}
      value={Number(v.value) * scale}
      mixed={v.mixed}
      min={def.min}
      max={def.max}
      step={def.step}
      decimals={def.decimals}
      unit={unitText(t, def.unit)}
      slider={def.slider}
      hardMin={def.hardMin ?? (def.unit === 'deg' ? -360 : def.min)}
      hardMax={def.hardMax ?? (def.unit === 'deg' ? 360 : def.max)}
      onPreview={(x) => p.preview(set(toStored(x)))}
      onCommit={(x) => p.commit(set(toStored(x)), undoLabel)}
      onCancel={p.cancel}
    />
  );
}

/**
 * ui-fixes (owner report 2026-10-26): which parts of the stitch settings exist for this selection —
 * the panel shows "Pull & push / Advanced" and "Effects" as their own fold-away groups.
 */
export function stitchParts(props: EditProps & { advancedFeature: boolean }): { advanced: boolean; effects: boolean; pullPush: boolean } {
  const type = props.obj.stitch.type;
  if (type === 'motif_run' || type === 'motif_fill') return { advanced: false, effects: false, pullPush: false };
  const defs = visibleDefs(props);
  return {
    advanced: defs.some((d) => d.advanced) || type === 'satin',
    effects: type === 'fill' || type === 'satin',
    pullPush: type === 'fill' || type === 'satin',
  };
}

function visibleDefs(props: EditProps & { advancedFeature: boolean }): ParamDef[] {
  const list = editList(props);
  const visible = (d: ParamDef) => {
    if (d.kind !== 'choice' && d.pro && !props.advancedFeature) return false;
    if (d.kind === 'number' && d.centreLineOnly && !list.every(isCentreLine)) return false;
    if (d.when && !list.every(d.when)) return false;
    return true;
  };
  return (PARAMS[props.obj.stitch.type] ?? []).filter(visible);
}

export function StitchParams(
  props: EditProps & {
    advancedFeature: boolean;
    /** Multi-selection: the panel shows the angle itself. */
    hideAngle?: boolean;
    /** ui-fixes (owner report 2026-10-26): one part only (the panel's groups); default: all, with disclosures. */
    part?: 'main' | 'advanced' | 'effects';
  },
) {
  const { t } = useTranslation();
  const { obj, part } = props;
  const list = editList(props);
  const type = obj.stitch.type;
  const defs = visibleDefs(props);
  // Satin on a closed path: a border along the outline (centre line) or auto columns filling it.
  const closedSatin = type === 'satin' && list.every((o) => o.shape.type === 'path' && isClosedShape(o.shape));
  const satinModes = closedSatin ? common(list, (o) => (o.stitch.type === 'satin' && o.stitch.centre_line ? 'border' : 'fill')) : null;
  const satinMode = satinModes ? (satinModes.mixed ? '' : satinModes.value) : null;
  const hasAngle = !props.hideAngle && (type === 'fill' || type === 'satin' || type === 'open_fill' || type === 'tartan');
  const angle = objectAngle(obj);
  const centreLine = type === 'satin' && list.every(isCentreLine);
  const effectsKind = type === 'fill' || type === 'satin';
  // ui-decor (K5): motif run / motif fill and column parameters with the motif picker (OS-09, FS-10, FS-11)
  if (type === 'motif_run' || type === 'motif_fill') return part && part !== 'main' ? null : <MotifParams {...props} />;
  if (!defs.length && satinMode === null && !hasAngle && type !== 'contour') return null;
  const common_ = defs.filter((d) => !d.advanced && !d.effects);
  const advanced = defs.filter((d) => d.advanced);
  const effects = defs.filter((d) => d.effects);
  const field = (d: ParamDef) => <ParamField key={d.key} def={d} {...props} />;
  // ui-fixes (owner report 2026-10-26): the panel's "Pull & push / Advanced" and "Effects" groups
  const advancedPart = (
    <>
      {type === 'satin' && <SatinCompensation {...props} />}
      {advanced.map(field)}
      {centreLine && <CornerField {...props} />}
    </>
  );
  const effectsPart = (
    <>
      {effects.map(field)}
      {type === 'satin' && props.advancedFeature && <SatinLanesEditor {...props} />}
      <RoughEdgeSection {...props} />
      <GradientSection {...props} />
    </>
  );
  if (part === 'advanced') return advanced.length > 0 || type === 'satin' ? advancedPart : null;
  if (part === 'effects') return effectsKind ? effectsPart : null;
  return (
    <>
      {type === 'applique' && <AppliqueCoverField {...props} />}
      {type === 'open_fill' && <OpenPatternField {...props} />}
      {type === 'tartan' && <TartanSettEditor {...props} />}
      {satinMode !== null && (
        <FieldRow label={t('satinMode.label')} stacked>
          <Segmented<'border' | 'fill'>
            ariaLabel={t('satinMode.label')}
            value={satinMode as 'border' | 'fill'}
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
      {/* wave Z (D-66): lean, zig-zag stepping, top pattern */}
      {type === 'satin' && <SatinOptions {...props} />}
      {hasAngle && (
        <AngleControl
          angle={angle ?? null}
          allowAuto={type === 'satin'}
          hint={type !== 'satin' ? t('paramHints.angle_deg') : angle === null ? t('angle.autoHintSatin') : t('angle.handleHint')}
          onPreview={(a) => props.preview((o) => withAngle(o, a))}
          onCommit={(a) => props.commit((o) => withAngle(o, a), cmdLabel('cmd.stitchAngle'))}
          onCancel={props.cancel}
        />
      )}
      {type === 'contour' && <p className="k-field-hint k-angle-none">{t('angle.contourHint')}</p>}
      {type === 'run' ? (
        <>
          {common_.filter((d) => d.key === 'length').map(field)}
          <RunStyleSection {...props} />
          {common_.filter((d) => d.key !== 'length').map(field)}
        </>
      ) : (
        common_.map(field)
      )}
      {(type === 'fill' || type === 'satin' || type === 'contour') && <AngleLinesField {...props} canDraw />}
      <RemoveOverlapsRow {...props} />
      <HiddenEdgeRunRow {...props} />
      {/* ui-decor (K5): radial / guides / texture / stamps / split lines (FS-05…09), blend (FS-18), appliqué fabric (AP-07) */}
      <DecorStitchExtras {...props} />
      {!part && (advanced.length > 0 || type === 'satin') && <Disclosure title={t('props.advanced')}>{advancedPart}</Disclosure>}
      {!part && effectsKind && <Disclosure title={t('props.effects')}>{effectsPart}</Disclosure>}
    </>
  );
}

// ----- satin options (wave Z, D-66) ------------------------------------------------------------
// Missing fields sew as before: lean 0, zig-zag auto, plain top.

function SatinOptions(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'satin');
  if (!list.length) return null;
  const get = <K extends 'lean_deg' | 'zigzag' | 'top'>(key: K, missing: NonNullable<SatinParams[K]>) => common(list, (o) => (o.stitch.type === 'satin' ? (o.stitch[key] ?? missing) : missing));
  const lean = get('lean_deg', 0);
  const zigzag = get('zigzag', 'auto');
  const top = get('top', 'plain');
  const set = (key: string, v: unknown) => (o: KObject) => withStitchField(o, 'satin', key, v);
  const label = (key: string) => cmdLabel('cmd.param', { name: `$t:satinOpts.${key}` });
  const zz: { value: SatinZigzag; key: string }[] = [
    { value: 'auto', key: 'auto' },
    { value: 'even', key: 'even' },
    { value: 'straight', key: 'straight' },
  ];
  const tops: { value: SatinTop; key: string }[] = [
    { value: 'plain', key: 'plain' },
    { value: 's_stitch', key: 'sStitch' },
    { value: 'zigzag', key: 'openZigzag' },
  ];
  const zzKey = zz.find((x) => x.value === zigzag.value)?.key ?? 'auto';
  const topKey = tops.find((x) => x.value === top.value)?.key ?? 'plain';
  return (
    <>
      <NumberField
        label={t('satinOpts.lean')}
        hint={t('satinOpts.leanHint')}
        value={lean.value}
        mixed={lean.mixed}
        min={-30}
        max={30}
        hardMin={-60}
        hardMax={60}
        step={1}
        decimals={0}
        unit="°"
        onPreview={(v) => p.preview(set('lean_deg', v))}
        onCommit={(v) => p.commit(set('lean_deg', v), label('lean'))}
        onCancel={p.cancel}
      />
      <FieldRow label={t('satinOpts.zigzag')} stacked>
        <Segmented<SatinZigzag>
          ariaLabel={t('satinOpts.zigzag')}
          value={zigzag.mixed ? ('' as SatinZigzag) : zigzag.value}
          options={zz.map((x) => ({ value: x.value, label: t(`satinOpts.${x.key}`), description: t(`satinOpts.${x.key}Hint`) }))}
          onChange={(v) => p.commit(set('zigzag', v), label('zigzag'))}
        />
      </FieldRow>
      {!zigzag.mixed && <p className="k-field-hint">{t(`satinOpts.${zzKey}Hint`)}</p>}
      <FieldRow label={t('satinOpts.top')} stacked>
        <Segmented<SatinTop>
          ariaLabel={t('satinOpts.top')}
          value={top.mixed ? ('' as SatinTop) : top.value}
          options={tops.map((x) => ({ value: x.value, label: t(`satinOpts.${x.key}`), description: t(`satinOpts.${x.key}Hint`) }))}
          onChange={(v) => p.commit(set('top', v), label('top'))}
        />
      </FieldRow>
      {!top.mixed && <p className="k-field-hint">{t(`satinOpts.${topKey}Hint`)}</p>}
    </>
  );
}

// ----- underlay -------------------------------------------------------------------------------

/** Objects with underlay settings (ui-fixes, owner report 2026-10-26: exported for the panel's groups). */
export const takesUnderlay = (o: KObject) => ['satin', 'fill', 'contour', 'applique', 'tartan'].includes(o.stitch.type) || o.shape.type === 'text';

export function UnderlaySection(props: EditProps & { advancedFeature: boolean }) {
  const { t } = useTranslation();
  const { obj, commit, preview, cancel, advancedFeature } = props;
  const list = editList(props);
  if (!list.every(takesUnderlay)) return null;
  const shared = common(list, (o) => o.underlay);
  const modeC = common(list, (o) => o.underlay.mode);
  const u = shared.mixed ? null : obj.underlay;
  const label = cmdLabel('cmd.underlay');
  const setUnderlay = (n: Underlay) => (o: KObject): KObject => ({ ...o, underlay: n });
  const modes: { value: Underlay['mode']; label: string }[] = [
    { value: 'auto', label: t('underlay.auto') },
    { value: 'none', label: t('underlay.none') },
  ];
  if (advancedFeature || list.some((o) => o.underlay.mode === 'manual')) modes.push({ value: 'manual', label: t('underlay.manual') });
  const layers = u?.mode === 'manual' ? u.layers : [];
  const setLayer = (i: number, patch: Partial<UnderlayLayer>) =>
    setUnderlay({ mode: 'manual', layers: layers.map((l, j) => (j === i ? { ...l, ...patch } : l)) });

  return (
    <Section title={t('underlay.title')}>
      <Segmented
        ariaLabel={t('underlay.title')}
        value={(modeC.mixed ? '' : modeC.value) as Underlay['mode']}
        options={modes}
        onChange={(m) => {
          const next: Underlay = m === 'manual' ? { mode: 'manual', layers: layers.length ? layers : [defaultUnderlayLayer()] } : { mode: m };
          commit(setUnderlay(next), label);
        }}
      />
      <p className="k-field-hint">{modeC.mixed ? t('props.mixedValues') : u ? t(`underlay.${u.mode}Hint`) : t('underlay.manualMixed')}</p>
      {u?.mode === 'manual' &&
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
      {u?.mode === 'manual' && (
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
  const { commit, preview, cancel } = props;
  const list = editList(props).filter((o) => o.shape.type !== 'stitches');
  if (!list.length) return null;
  const label = cmdLabel('cmd.locks');
  const get = <K extends keyof LockSettings>(k: K) => common(list, (o) => o.locks[k]);
  const tieIn = get('tie_in');
  const tieOff = get('tie_off');
  const style = get('style');
  const length = get('length');
  const count = get('count');
  const set = (patch: Partial<LockSettings>) => (o: KObject): KObject => (o.shape.type === 'stitches' ? o : { ...o, locks: { ...o.locks, ...patch } });
  return (
    <Section title={t('locks.title')}>
      <SwitchRow label={t('locks.tieIn')} checked={tieIn.value} mixed={tieIn.mixed} mixedLabel={t('props.mixed')} onChange={(v) => commit(set({ tie_in: v }), label)} />
      <SwitchRow label={t('locks.tieOff')} checked={tieOff.value} mixed={tieOff.mixed} mixedLabel={t('props.mixed')} onChange={(v) => commit(set({ tie_off: v }), label)} />
      <Disclosure title={t('props.advanced')}>
        <FieldRow label={t('locks.style')}>
          <Select
            ariaLabel={t('locks.style')}
            value={style.mixed ? '' : style.value}
            options={[
              ...(style.mixed ? [{ value: '', label: t('props.mixed'), disabled: true }] : []),
              ...LOCK_STYLES.map((s) => ({ value: s, label: t(`locks.styles.${s}`) })),
            ]}
            onChange={(v) => v !== '' && commit(set({ style: v as LockSettings['style'] }), label)}
          />
        </FieldRow>
        <NumberField
          label={t('locks.length')}
          value={length.value}
          mixed={length.mixed}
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
          value={count.value}
          mixed={count.mixed}
          min={1}
          max={8}
          step={1}
          decimals={0}
          onPreview={(v) => preview(set({ count: Math.round(v) }))}
          onCommit={(v) => commit(set({ count: Math.round(v) }), label)}
          onCancel={cancel}
        />
      </Disclosure>
      {(tieOff.value || tieOff.mixed) && <TieOffFields {...props} list={list} />}
    </Section>
  );
}

/** Own tie-off style / length / count (D-48); missing or null = same as the tie-in. */
const hasOwnTieOff = (o: KObject) => o.locks.tie_off_style != null || o.locks.tie_off_length != null || o.locks.tie_off_count != null;

function TieOffFields(props: EditProps & { list: KObject[] }) {
  const { t } = useTranslation();
  const { commit, preview, cancel, list } = props;
  const label = cmdLabel('cmd.locks');
  const own = common(list, hasOwnTieOff);
  const ownCount = list.filter(hasOwnTieOff).length;
  // effective values (tie-off field, else the tie-in one)
  const style = common(list, (o) => o.locks.tie_off_style ?? o.locks.style);
  const length = common(list, (o) => o.locks.tie_off_length ?? o.locks.length);
  const count = common(list, (o) => o.locks.tie_off_count ?? o.locks.count);
  const set = (patch: Partial<LockSettings>) => (o: KObject): KObject => (o.shape.type === 'stitches' ? o : { ...o, locks: { ...o.locks, ...patch } });
  const toggle = (on: boolean) => (o: KObject): KObject => {
    if (o.shape.type === 'stitches' || hasOwnTieOff(o) === on) return o;
    const locks = { ...o.locks };
    if (on) {
      // the recommended small tie-off (defaults v2): one 0.5 mm stitch out and back
      locks.tie_off_style = 'back_and_forth';
      locks.tie_off_length = 0.5;
      locks.tie_off_count = 2;
    } else {
      delete locks.tie_off_style;
      delete locks.tie_off_length;
      delete locks.tie_off_count;
    }
    return { ...o, locks };
  };
  return (
    <Disclosure title={t('locks.tieOffDiffers')} defaultOpen={ownCount > 0}>
      <SwitchRow
        label={t('locks.tieOffOwn')}
        hint={t('locks.tieOffHint')}
        checked={own.value}
        mixed={own.mixed}
        mixedLabel={t('props.mixed')}
        onChange={(v) => commit(toggle(v), label)}
      />
      {ownCount > 0 && (
        <div className="k-subfields">
          <FieldRow label={t('locks.tieOffStyle')}>
            <Select
              ariaLabel={t('locks.tieOffStyle')}
              value={style.mixed ? '' : style.value}
              options={[
                ...(style.mixed ? [{ value: '', label: t('props.mixed'), disabled: true }] : []),
                ...LOCK_STYLES.map((s) => ({ value: s, label: t(`locks.styles.${s}`) })),
              ]}
              onChange={(v) => v !== '' && commit(set({ tie_off_style: v as LockSettings['style'] }), label)}
            />
          </FieldRow>
          <NumberField
            label={t('locks.tieOffLength')}
            value={length.value}
            mixed={length.mixed}
            min={0.3}
            max={2}
            step={0.05}
            decimals={2}
            unit={t('units.mm')}
            onPreview={(v) => preview(set({ tie_off_length: v }))}
            onCommit={(v) => commit(set({ tie_off_length: v }), label)}
            onCancel={cancel}
          />
          <NumberField
            label={t('locks.tieOffCount')}
            value={count.value}
            mixed={count.mixed}
            min={1}
            max={8}
            step={1}
            decimals={0}
            onPreview={(v) => preview(set({ tie_off_count: Math.round(v) }))}
            onCommit={(v) => commit(set({ tie_off_count: Math.round(v) }), label)}
            onCancel={cancel}
          />
        </div>
      )}
    </Disclosure>
  );
}

/**
 * Entry/exit points: automatic (chosen by the planner) or pinned. "Pin" fixes the current
 * automatic point (first / last stitch of the object); pinned points can be dragged on canvas.
 */
export function EntryExitSection({ obj, commit, inline }: EditProps & { /** ui-fixes (owner report 2026-10-26): one compact line (sewing-order strip). */ inline?: boolean }) {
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
    if (inline) {
      return (
        <span className="k-pin-inline" title={t('entry.hint')}>
          <span className={`k-pin-dot ${which}`} aria-hidden />
          <span className="k-pin-label">{t(`entry.${which}`)}</span>
          <button
            type="button"
            className={`k-btn ghost small${pinned ? ' active' : ''}`}
            aria-pressed={pinned}
            aria-label={`${t(`entry.${which}`)}: ${pinned ? t('entry.unpin') : t('entry.pin')}`}
            onClick={() => (pinned ? commit((o) => ({ ...o, [which]: undefined }), cmdLabel('cmd.entry')) : void pin(which))}
          >
            {pinned ? t('entry.pinned') : t('entry.automatic')}
          </button>
        </span>
      );
    }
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
  if (inline) {
    return (
      <span className="k-seq-details-item" role="group" aria-label={t('entry.title')}>
        {row('entry')}
        {row('exit')}
      </span>
    );
  }
  return (
    <Disclosure title={t('entry.title')}>
      {row('entry')}
      {row('exit')}
      <p className="k-field-hint">{t('entry.hint')}</p>
    </Disclosure>
  );
}
