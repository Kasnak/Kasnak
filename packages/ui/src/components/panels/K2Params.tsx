// Wave K2 stitch controls (D-45) with their own UI: run styles and their parameters, satin pull
// compensation per side and push compensation, satin corners, rough edges and gradient density
// (fill / satin), appliqué cover, open-fill patterns, angle lines, "After this object" connector
// and "Remove hidden stitching". Every control works on a multi-selection (SE-14): the common
// value is shown, or "Mixed". Old designs show the legacy value of a missing field and only the
// field the user changes is written (legacy.ts).

import { useTranslation } from 'react-i18next';
import { Link, Unlink, Eraser, PenLine } from 'lucide-react';
import {
  defaultRoughEdge,
  type AppliqueCover,
  type Connector,
  type CornerStyle,
  type DensityProfile,
  type EdgeSides,
  type KObject,
  type OpenPattern,
  type RoughEdge,
  type RunStyle,
  type RunStyleName,
} from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context'; // ui-decor (K5): + useApp
import { cmdLabel } from '../../app/labels';
import { isClosedShape } from '../../lib/objects';
import { FieldRow, NumberField, Section, Segmented, SwitchRow, TileChoice } from '../common/controls';
import { DensityProfileEditor, DENSITY_PRESETS } from './DensityProfileEditor';
import { editList, type EditProps } from './editProps';
import { CORNER_ICONS, COVER_ICONS, OPEN_PATTERN_ICONS, RUN_STYLE_ICONS } from './icons';
import {
  angleLinesOf,
  common,
  connectorOf,
  defaultsVersionOf,
  densityProfileOf,
  removeOverlapsOf,
  roughEdgeOf,
  runStyleOf,
  skipHiddenEdgeRunOf,
  stitchParam,
  withStitchField,
} from './legacy';
import type { Mutator } from './useObjectEdit';

const paramLabel = (key: string) => cmdLabel('cmd.param', { name: `$t:${key}` });

// ----- run styles (OS-04…OS-08, DE-02) ----------------------------------------------------------

export const RUN_STYLES: RunStyleName[] = ['plain', 'back', 'stem', 'blanket', 'alternating', 'handmade'];

/** Default parameters of a run style (like the Rust serde defaults). */
export function defaultRunStyle(name: RunStyleName): RunStyle {
  switch (name) {
    case 'stem':
      return { type: 'stem', width: 1.2 };
    case 'blanket':
      return { type: 'blanket', tooth_length: 2.5, spacing: 2.5, flip: false };
    case 'alternating':
      return { type: 'alternating', every: 2 };
    case 'handmade':
      return { type: 'handmade', randomness: 0.5 };
    case 'back':
      return { type: 'back' };
    default:
      return { type: 'plain' };
  }
}

const setRunStyle = (name: RunStyleName): Mutator => (o) =>
  o.stitch.type !== 'run' || runStyleOf(o).type === name ? o : { ...o, stitch: { ...o.stitch, style: defaultRunStyle(name) } };

const patchRunStyle = (name: RunStyleName, patch: Record<string, number | boolean>): Mutator => (o) => {
  if (o.stitch.type !== 'run') return o;
  const cur = runStyleOf(o);
  if (cur.type !== name) return o;
  return { ...o, stitch: { ...o.stitch, style: { ...cur, ...patch } as RunStyle } };
};

export function RunStyleSection(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'run');
  if (!list.length) return null;
  const kind = common(list, (o) => runStyleOf(o).type);
  const name: RunStyleName | '' = kind.mixed ? '' : kind.value;
  const label = paramLabel('runStyle.title');
  const num = (key: string) => common(list, (o) => Number((runStyleOf(o) as unknown as Record<string, unknown>)[key] ?? 0));
  const field = (key: string, unit: string, min: number, max: number, step: number, decimals: number, scale = 1, extra: { hardMin?: number; hardMax?: number } = {}) => {
    if (!name) return null;
    const v = num(key);
    return (
      <NumberField
        key={key}
        label={t(`runStyle.params.${key}`)}
        hint={t(`runStyle.paramHints.${key}`)}
        value={v.value * scale}
        mixed={v.mixed}
        min={min}
        max={max}
        step={step}
        decimals={decimals}
        unit={unit}
        slider
        {...extra}
        onPreview={(x) => p.preview(patchRunStyle(name, { [key]: x / scale }))}
        onCommit={(x) => p.commit(patchRunStyle(name, { [key]: x / scale }), label)}
        onCancel={p.cancel}
      />
    );
  };
  const flip = common(list, (o) => {
    const s = runStyleOf(o);
    return s.type === 'blanket' ? s.flip : false;
  });
  return (
    <>
      <FieldRow label={t('runStyle.title')} stacked>
        <TileChoice<RunStyleName>
          ariaLabel={t('runStyle.title')}
          value={name}
          options={RUN_STYLES.map((s) => ({ value: s, label: t(`runStyle.${s}`), icon: RUN_STYLE_ICONS[s], description: t(`runStyleHint.${s}`) }))}
          onChange={(s) => p.commit(setRunStyle(s), label)}
        />
      </FieldRow>
      {name ? <p className="k-field-hint">{t(`runStyleHint.${name}`)}</p> : <p className="k-field-hint">{t('props.mixedValues')}</p>}
      {name === 'stem' && field('width', t('units.mm'), 0.5, 4, 0.1, 1)}
      {name === 'blanket' && (
        <>
          {field('tooth_length', t('units.mm'), 0.5, 6, 0.1, 1, 1, { hardMax: 12 })}
          {field('spacing', t('units.mm'), 0.5, 6, 0.1, 1, 1, { hardMax: 12 })}
          <SwitchRow
            label={t('runStyle.params.flip')}
            hint={t('runStyle.paramHints.flip')}
            checked={flip.value}
            mixed={flip.mixed}
            mixedLabel={t('props.mixed')}
            onChange={(v) => p.commit(patchRunStyle('blanket', { flip: v }), label)}
          />
        </>
      )}
      {name === 'alternating' && field('every', '', 2, 6, 1, 0)}
      {name === 'handmade' && field('randomness', '%', 0, 100, 5, 0, 100)}
    </>
  );
}

// ----- satin compensation (EF-07, EF-08) --------------------------------------------------------

export function SatinCompensation(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'satin');
  if (!list.length) return null;
  const sides = common(list, (o) => stitchParam(o, 'pull_comp_sides') as [number, number] | null);
  const pull = common(list, (o) => (o.stitch.type === 'satin' ? o.stitch.pull_comp : 0));
  const linked = sides.value === null;
  const pullLabel = paramLabel('params.pull_comp');
  const mm = t('units.mm');
  const setSatin = (key: string, v: unknown): Mutator => (o) => withStitchField(o, 'satin', key, v);
  const setSide = (i: 0 | 1, v: number): Mutator => (o) => {
    if (o.stitch.type !== 'satin') return o;
    const cur = (stitchParam(o, 'pull_comp_sides') as [number, number] | null) ?? [o.stitch.pull_comp, o.stitch.pull_comp];
    const next: [number, number] = i === 0 ? [v, cur[1]] : [cur[0], v];
    return { ...o, stitch: { ...o.stitch, pull_comp_sides: next } };
  };
  const toggleLink = (): Mutator => (o) => {
    if (o.stitch.type !== 'satin') return o;
    if (linked) return { ...o, stitch: { ...o.stitch, pull_comp_sides: [o.stitch.pull_comp, o.stitch.pull_comp] } };
    const s = (stitchParam(o, 'pull_comp_sides') as [number, number] | null) ?? [o.stitch.pull_comp, o.stitch.pull_comp];
    return { ...o, stitch: { ...o.stitch, pull_comp_sides: null, pull_comp: Math.round(((s[0] + s[1]) / 2) * 100) / 100 } };
  };
  const push = common(list, (o) => stitchParam(o, 'push_comp') as number | null);
  const pushMode: 'auto' | 'set' | '' = push.mixed && new Set(list.map((o) => stitchParam(o, 'push_comp') === null)).size > 1 ? '' : push.value === null ? 'auto' : 'set';
  const legacyPush = list.some((o) => o.stitch.type === 'satin' && o.stitch.push_comp === undefined);
  const pushLabel = paramLabel('pushComp.title');
  const sideValue = (i: 0 | 1) => common(list, (o) => ((stitchParam(o, 'pull_comp_sides') as [number, number] | null) ?? [0, 0])[i]);

  return (
    <>
      <div className="k-field-head">
        <span className="k-field-label">{t('params.pull_comp')}</span>
        <button
          type="button"
          className={`k-btn ghost small k-link-toggle${linked ? '' : ' active'}`}
          aria-pressed={!linked}
          title={t('pullSides.toggleHint')}
          onClick={() => p.commit(toggleLink(), pullLabel)}
        >
          {linked ? <Link size={13} aria-hidden /> : <Unlink size={13} aria-hidden />} {t('pullSides.toggle')}
        </button>
      </div>
      {linked ? (
        <NumberField
          label={t('pullSides.both')}
          hint={t('paramHints.pull_comp')}
          value={pull.value}
          mixed={pull.mixed}
          min={0}
          max={1}
          step={0.05}
          decimals={2}
          unit={mm}
          hardMax={3}
          onPreview={(v) => p.preview(setSatin('pull_comp', v))}
          onCommit={(v) => p.commit(setSatin('pull_comp', v), pullLabel)}
          onCancel={p.cancel}
        />
      ) : (
        <div className="k-subfields">
          {([0, 1] as const).map((i) => {
            const v = sideValue(i);
            return (
              <NumberField
                key={i}
                label={t(i === 0 ? 'pullSides.a' : 'pullSides.b')}
                value={v.value}
                mixed={v.mixed}
                min={0}
                max={1}
                step={0.05}
                decimals={2}
                unit={mm}
                hardMax={3}
                onPreview={(x) => p.preview(setSide(i, x))}
                onCommit={(x) => p.commit(setSide(i, x), pullLabel)}
                onCancel={p.cancel}
              />
            );
          })}
        </div>
      )}
      {!linked && <p className="k-field-hint">{t('pullSides.hint')}</p>}
      <FieldRow label={t('pushComp.title')} stacked>
        <Segmented<'auto' | 'set'>
          ariaLabel={t('pushComp.title')}
          value={pushMode as 'auto' | 'set'}
          options={[
            { value: 'auto', label: t('pushComp.auto'), description: t('pushComp.autoHint') },
            { value: 'set', label: t('pushComp.set'), description: t('pushComp.setHint') },
          ]}
          onChange={(m) =>
            p.commit((o) => {
              if (o.stitch.type !== 'satin') return o;
              const cur = stitchParam(o, 'push_comp') as number | null;
              if (m === 'auto') return cur === null ? o : withStitchField(o, 'satin', 'push_comp', null);
              return cur !== null ? o : withStitchField(o, 'satin', 'push_comp', 0.2);
            }, pushLabel)
          }
        />
      </FieldRow>
      {pushMode === 'set' && (
        <NumberField
          label={t('pushComp.amount')}
          value={push.value ?? 0}
          mixed={push.mixed}
          min={0}
          max={1}
          step={0.05}
          decimals={2}
          unit={mm}
          hardMax={3}
          onPreview={(v) => p.preview(setSatin('push_comp', v))}
          onCommit={(v) => p.commit(setSatin('push_comp', v), pushLabel)}
          onCancel={p.cancel}
        />
      )}
      <p className="k-field-hint">{pushMode === 'auto' ? t('pushComp.autoHint') : legacyPush ? t('pushComp.legacyHint') : t('pushComp.setHint')}</p>
    </>
  );
}

// ----- satin corners (EF-14) ---------------------------------------------------------------------

const CORNERS: CornerStyle[] = ['fan', 'mitre', 'cap', 'overlap'];

export function CornerField(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'satin');
  if (!list.length) return null;
  const c = common(list, (o) => stitchParam(o, 'corner') as CornerStyle);
  return (
    <FieldRow label={t('corner.title')} stacked>
      <TileChoice<CornerStyle>
        ariaLabel={t('corner.title')}
        value={c.mixed ? '' : c.value}
        options={CORNERS.map((k) => ({ value: k, label: t(`corner.${k}`), icon: CORNER_ICONS[k], description: t(`cornerHint.${k}`) }))}
        onChange={(k) => p.commit((o) => withStitchField(o, 'satin', 'corner', k), paramLabel('corner.title'))}
      />
    </FieldRow>
  );
}

// ----- rough edges (DE-01) ------------------------------------------------------------------------

export function RoughEdgeSection(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'fill' || o.stitch.type === 'satin');
  if (!list.length) return null;
  const type = list[0].stitch.type as 'fill' | 'satin';
  const re = common(list, roughEdgeOf);
  const onCount = list.filter((o) => roughEdgeOf(o) !== null).length;
  const label = paramLabel('roughEdge.title');
  const set = (v: RoughEdge | null): Mutator => (o) => withStitchField(o, o.stitch.type, 'rough_edge', v);
  const patch = (patchV: Partial<RoughEdge>): Mutator => (o) => {
    const cur = roughEdgeOf(o);
    return cur ? withStitchField(o, o.stitch.type, 'rough_edge', { ...cur, ...patchV }) : o;
  };
  const first = list.map(roughEdgeOf).find((x) => x !== null) ?? null;
  const val = <K extends keyof RoughEdge>(k: K) => common(list.filter((o) => roughEdgeOf(o) !== null), (o) => roughEdgeOf(o)![k]);
  return (
    <>
      <SwitchRow
        label={t('roughEdge.title')}
        hint={t('roughEdge.hint')}
        checked={re.value !== null}
        mixed={onCount > 0 && onCount < list.length}
        mixedLabel={t('props.mixed')}
        onChange={(v) => p.commit(v ? (o) => (roughEdgeOf(o) ? o : set(defaultRoughEdge())(o)) : set(null), label)}
      />
      {first && (
        <div className="k-subfields">
          <NumberField
            label={t('roughEdge.amount')}
            hint={t('roughEdge.amountHint')}
            value={first.amount}
            mixed={val('amount').mixed}
            min={0.2}
            max={5}
            step={0.1}
            decimals={1}
            unit={t('units.mm')}
            slider
            hardMax={10}
            onPreview={(v) => p.preview(patch({ amount: v }))}
            onCommit={(v) => p.commit(patch({ amount: v }), label)}
            onCancel={p.cancel}
          />
          <NumberField
            label={t('roughEdge.randomness')}
            hint={t('roughEdge.randomnessHint')}
            value={Math.round(first.randomness * 100)}
            mixed={val('randomness').mixed}
            min={0}
            max={100}
            step={5}
            decimals={0}
            unit="%"
            slider
            onPreview={(v) => p.preview(patch({ randomness: v / 100 }))}
            onCommit={(v) => p.commit(patch({ randomness: v / 100 }), label)}
            onCancel={p.cancel}
          />
          <FieldRow label={t('roughEdge.sides')} stacked>
            <Segmented<EdgeSides>
              ariaLabel={t('roughEdge.sides')}
              value={(val('sides').mixed ? '' : first.sides) as EdgeSides}
              options={(['both', 'a', 'b'] as EdgeSides[]).map((s) => ({ value: s, label: t(`roughEdge.${type}.${s}`) }))}
              onChange={(s) => p.commit(patch({ sides: s }), label)}
            />
          </FieldRow>
        </div>
      )}
    </>
  );
}

// ----- gradient density (FS-17) -------------------------------------------------------------------

export function GradientSection(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'fill' || o.stitch.type === 'satin');
  if (!list.length) return null;
  const dp = common(list, densityProfileOf);
  const onCount = list.filter((o) => densityProfileOf(o) !== null).length;
  const first = list.map(densityProfileOf).find((x) => x !== null) ?? null;
  const label = paramLabel('densityProfile.title');
  const set = (v: DensityProfile | null): Mutator => (o) => withStitchField(o, o.stitch.type, 'density_profile', v);
  return (
    <>
      <SwitchRow
        label={t('densityProfile.title')}
        hint={t(list[0].stitch.type === 'satin' ? 'densityProfile.satinHint' : 'densityProfile.fillHint')}
        checked={dp.value !== null}
        mixed={onCount > 0 && onCount < list.length}
        mixedLabel={t('props.mixed')}
        onChange={(v) => p.commit(v ? (o) => (densityProfileOf(o) ? o : set(DENSITY_PRESETS[0].profile)(o)) : set(null), label)}
      />
      {first && (
        <DensityProfileEditor
          profile={first}
          mixed={dp.mixed}
          onPreview={(prof) => p.preview(set(prof))}
          onCommit={(prof) => p.commit(set(prof), label)}
          onCancel={p.cancel}
        />
      )}
    </>
  );
}

// ----- appliqué cover (AP-03) ---------------------------------------------------------------------

const COVERS: AppliqueCover[] = ['satin', 'blanket', 'triple_run', 'none'];

export function AppliqueCoverField(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p).filter((o) => o.stitch.type === 'applique');
  if (!list.length) return null;
  const c = common(list, (o) => stitchParam(o, 'cover') as AppliqueCover);
  return (
    <>
      <FieldRow label={t('cover.title')} stacked>
        <TileChoice<AppliqueCover>
          ariaLabel={t('cover.title')}
          value={c.mixed ? '' : c.value}
          options={COVERS.map((k) => ({ value: k, label: t(`cover.${k}`), icon: COVER_ICONS[k], description: t(`coverHint.${k}`) }))}
          onChange={(k) => p.commit((o) => withStitchField(o, 'applique', 'cover', k), paramLabel('cover.title'))}
        />
      </FieldRow>
      {!c.mixed && <p className="k-field-hint">{t(`coverHint.${c.value}`)}</p>}
    </>
  );
}

// ----- open fill pattern (FS-14) ------------------------------------------------------------------

export const OPEN_PATTERNS: OpenPattern[] = ['zigzag', 'comb', 'parallel', 'grid', 'coil', 'concentric', 'string'];

export function OpenPatternField(p: EditProps) {
  const { t } = useTranslation();
  const lace = useApp((s) => s.design?.settings.lace === true); // ui-decor (K5)
  const list = editList(p).filter((o) => o.stitch.type === 'open_fill');
  if (!list.length) return null;
  const c = common(list, (o) => (o.stitch.type === 'open_fill' ? o.stitch.pattern : 'zigzag'));
  // ui-decor (K5, SP-02): the lace lattice tile in lace mode or when an object already uses it
  const patterns = lace || list.some((o) => o.stitch.type === 'open_fill' && o.stitch.pattern === 'lattice') ? [...OPEN_PATTERNS, 'lattice' as OpenPattern] : OPEN_PATTERNS;
  return (
    <>
      <FieldRow label={t('openPattern.title')} stacked>
        <TileChoice<OpenPattern>
          ariaLabel={t('openPattern.title')}
          value={c.mixed ? '' : c.value}
          options={patterns.map((k) => ({ value: k, label: t(`openPattern.${k}`), icon: OPEN_PATTERN_ICONS[k], description: t(`openPatternHint.${k}`) }))}
          onChange={(k) => p.commit((o) => withStitchField(o, 'open_fill', 'pattern', k), paramLabel('openPattern.title'))}
        />
      </FieldRow>
      {!c.mixed && <p className="k-field-hint">{t(`openPatternHint.${c.value}`)}</p>}
    </>
  );
}

// ----- angle lines (IN-09) --------------------------------------------------------------------------

/** Closed fills / satins / contours and satin columns take angle lines (the angleLines tool's rule). */
export function takesAngleLines(o: KObject): boolean {
  if (o.shape.type === 'column') return o.stitch.type === 'satin';
  return (o.stitch.type === 'fill' || o.stitch.type === 'satin' || o.stitch.type === 'contour') && o.shape.type === 'path' && isClosedShape(o.shape);
}

export function AngleLinesField(p: EditProps & { canDraw?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const list = editList(p).filter(takesAngleLines);
  if (!list.length) return null;
  const total = list.reduce((n, o) => n + angleLinesOf(o).length, 0);
  return (
    <div className="k-angle-lines">
      <div className="k-field-row">
        <span className="k-field-label">{t('angleLines.title')}</span>
        <span className="k-angle-lines-count" aria-live="polite">
          {total ? t('angleLines.count', { count: total }) : t('angleLines.none')}
        </span>
      </div>
      <div className="k-inline-actions">
        {p.canDraw && list.length === 1 && (
          <button type="button" className="k-btn ghost small" onClick={() => c.setTool('angleLines')}>
            <PenLine size={14} aria-hidden /> {t('angleLines.draw')}
          </button>
        )}
        {total > 0 && (
          <button
            type="button"
            className="k-btn ghost small"
            onClick={() =>
              p.commit((o) => {
                if (!o.angle_lines) return o;
                const n = { ...o };
                delete n.angle_lines;
                return n;
              }, cmdLabel('cmd.clearAngleLines'))
            }
          >
            <Eraser size={14} aria-hidden /> {t('angleLines.clear')}
          </button>
        )}
      </div>
      <p className="k-field-hint">{t('angleLines.hint')}</p>
    </div>
  );
}

// ----- after this object (SQ-06) and remove hidden stitching (EF-20) --------------------------------

const CONNECTORS: Connector[] = ['auto', 'trim', 'travel', 'stop'];

export function ConnectorField(p: EditProps) {
  const { t } = useTranslation();
  const list = editList(p);
  const c = common(list, connectorOf);
  return (
    <>
      <Segmented<Connector>
        ariaLabel={t('connector.title')}
        value={(c.mixed ? '' : c.value) as Connector}
        options={CONNECTORS.map((k) => ({ value: k, label: t(`connector.${k}`), description: t(`connectorHint.${k}`) }))}
        onChange={(k) =>
          p.commit((o) => {
            if (connectorOf(o) === k) return o;
            return { ...o, connector: k };
          }, cmdLabel('cmd.connector'))
        }
      />
      <p className="k-field-hint">{c.mixed ? t('props.mixedValues') : t(`connectorHint.${c.value}`)}</p>
    </>
  );
}

/** Objects whose hidden parts can be cut away (area stitches and text). */
export function takesOverlapRemoval(o: KObject): boolean {
  return ['fill', 'satin', 'contour', 'applique', 'stipple', 'cross', 'open_fill', 'tartan', 'ripple'].includes(o.stitch.type) || o.shape.type === 'text';
}

export function RemoveOverlapsRow(p: EditProps) {
  const { t } = useTranslation();
  const version = useApp(defaultsVersionOf);
  const list = editList(p).filter(takesOverlapRemoval);
  if (!list.length) return null;
  const v = common(list, (o) => removeOverlapsOf(o, version));
  return (
    <SwitchRow
      label={t('overlaps.title')}
      hint={t('overlaps.hint')}
      checked={v.value}
      mixed={v.mixed}
      mixedLabel={t('props.mixed')}
      onChange={(on) =>
        p.commit((o) => (!takesOverlapRemoval(o) || removeOverlapsOf(o, version) === on ? o : { ...o, remove_overlaps: on }), cmdLabel('cmd.removeOverlaps'))
      }
    />
  );
}

/** Fills whose edge-run underlay can skip the outlines that later objects cover. */
export function takesHiddenEdgeRun(o: KObject): boolean {
  return o.stitch.type === 'fill' && o.shape.type !== 'text';
}

export function HiddenEdgeRunRow(p: EditProps) {
  const { t } = useTranslation();
  const version = useApp(defaultsVersionOf);
  const list = editList(p).filter(takesHiddenEdgeRun);
  if (!list.length) return null;
  const v = common(list, (o) => skipHiddenEdgeRunOf(o, version));
  return (
    <SwitchRow
      label={t('edgeRun.title')}
      hint={t('edgeRun.hint')}
      checked={v.value}
      mixed={v.mixed}
      mixedLabel={t('props.mixed')}
      onChange={(on) =>
        p.commit(
          (o) => (!takesHiddenEdgeRun(o) || skipHiddenEdgeRunOf(o, version) === on ? o : { ...o, skip_hidden_edge_run: on }),
          cmdLabel('cmd.skipHiddenEdgeRun'),
        )
      }
    />
  );
}

/** "After this object" section (connector chip) for the object panel. */
export function AfterObjectSection(p: EditProps) {
  const { t } = useTranslation();
  return (
    <Section title={t('connector.title')}>
      <ConnectorField {...p} />
    </Section>
  );
}
