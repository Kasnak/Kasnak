// Objects sewn in several threads: the tartan sett (FS-20) and multicolour satin lanes (OS-15).
// Each stripe / lane is a card with its thread and width, like the manual underlay layers; a bar
// on top previews the colours in proportion. Every change commits one undo step.

import { useTranslation } from 'react-i18next';
import { Plus, Trash2 } from 'lucide-react';
import type { KObject, SatinLane, TartanStripe } from '@kasnak/engine-api';
import { useApp } from '../../app/context';
import { cmdLabel } from '../../app/labels';
import { viewPalette } from '../../production/colorways';
import { ThreadSwatches } from '../../lettering/controls';
import { NumberField, SwitchRow } from '../common/controls';
import { editList, type EditProps } from './editProps';
import { common, withStitchField } from './legacy';

/** Most stripes in a sett (as the assistant tools accept). */
export const MAX_STRIPES = 24;
/** Lanes of a multicolour satin (the generator ignores more than 4). */
export const MIN_LANES = 2;
export const MAX_LANES = 4;

/** Proportional colour bar of stripes / lanes. */
function ColourBar({ parts }: { parts: { share: number; thread: number }[] }) {
  const { t } = useTranslation();
  const palette = useApp(viewPalette);
  return (
    <div className="k-colour-bar" role="img" aria-label={t('multiColour.preview')}>
      {parts.map((p, i) => (
        <span key={i} style={{ flexGrow: Math.max(p.share, 0.01), background: palette[p.thread]?.color ?? '#000000' }} />
      ))}
    </div>
  );
}

/** The next palette slot after `t` (wrapping). */
const nextThread = (t: number, n: number) => (t + 1) % Math.max(1, n);

/** FS-20: the stripes of a tartan, the mirror switch. A multi-selection gets the first object's sett. */
export function TartanSettEditor(p: EditProps) {
  const { t } = useTranslation();
  const palette = useApp(viewPalette);
  const list = editList(p).filter((o) => o.stitch.type === 'tartan');
  const first = list[0];
  if (!first || first.stitch.type !== 'tartan') return null;
  const sett = first.stitch.sett;
  const mixed = common(list, (o) => (o.stitch.type === 'tartan' ? o.stitch.sett : null)).mixed;
  const mirror = common(list, (o) => o.stitch.type === 'tartan' && o.stitch.mirror);
  const label = cmdLabel('cmd.param', { name: '$t:multiColour.sett' });
  const setSett = (next: TartanStripe[]) => (o: KObject) => withStitchField(o, 'tartan', 'sett', next);
  const patch = (i: number, part: Partial<TartanStripe>) => setSett(sett.map((s, j) => (j === i ? { ...s, ...part } : s)));
  const last = sett[sett.length - 1];
  return (
    <>
      <p className="k-field-hint">{mixed ? t('props.mixedValues') : t('multiColour.settHint')}</p>
      <ColourBar parts={sett.map((s) => ({ share: s.width, thread: s.thread }))} />
      <div role="list" aria-label={t('multiColour.stripes')}>
        {sett.map((s, i) => (
          <div className="k-layer-card" role="listitem" key={i}>
            <div className="k-layer-head">
              <span className="k-lt-alt-n">{i + 1}</span>
              <ThreadSwatches value={s.thread} label={t('multiColour.stripeThread', { n: i + 1 })} onChange={(v) => v !== null && p.commit(patch(i, { thread: v }), label)} />
              {sett.length > 1 && (
                <button
                  type="button"
                  className="k-icon-btn small"
                  aria-label={t('multiColour.removeStripe', { n: i + 1 })}
                  title={t('multiColour.removeStripe', { n: i + 1 })}
                  onClick={() => p.commit(setSett(sett.filter((_, j) => j !== i)), label)}
                >
                  <Trash2 size={14} aria-hidden />
                </button>
              )}
            </div>
            <NumberField
              label={t('multiColour.width')}
              value={s.width}
              min={0.5}
              max={20}
              hardMin={0.5}
              hardMax={100}
              step={0.5}
              decimals={1}
              unit={t('units.mm')}
              onPreview={(v) => p.preview(patch(i, { width: v }))}
              onCommit={(v) => p.commit(patch(i, { width: v }), label)}
              onCancel={p.cancel}
            />
          </div>
        ))}
      </div>
      {sett.length < MAX_STRIPES && (
        <button
          type="button"
          className="k-btn ghost small"
          onClick={() => p.commit(setSett([...sett, { width: 2, thread: last ? nextThread(last.thread, palette.length) : first.thread }]), label)}
        >
          <Plus size={14} aria-hidden /> {t('multiColour.addStripe')}
        </button>
      )}
      <SwitchRow
        label={t('multiColour.mirror')}
        hint={t('multiColour.mirrorHint')}
        checked={mirror.value}
        mixed={mirror.mixed}
        mixedLabel={t('props.mixed')}
        onChange={(v) => p.commit((o) => withStitchField(o, 'tartan', 'mirror', v), cmdLabel('cmd.param', { name: '$t:multiColour.mirror' }))}
      />
    </>
  );
}

const lanesOf = (o: KObject): SatinLane[] => (o.stitch.type === 'satin' ? (o.stitch.lanes ?? []) : []);

/** The satin with `lanes` (fewer than 2 = the field removed: one colour, as older files). */
function withLanes(o: KObject, lanes: SatinLane[]): KObject {
  if (o.stitch.type !== 'satin') return o;
  const stitch = { ...o.stitch };
  if (lanes.length >= MIN_LANES) stitch.lanes = lanes;
  else delete stitch.lanes;
  return { ...o, stitch };
}

/** Equal lanes in `threads`. */
const equalLanes = (threads: number[]): SatinLane[] => threads.map((thread) => ({ thread, fraction: Math.round((1 / threads.length) * 1000) / 1000 }));

/** OS-15: multicolour satin, 2–4 lanes across the column. A multi-selection gets the first object's lanes. */
export function SatinLanesEditor(p: EditProps) {
  const { t } = useTranslation();
  const palette = useApp(viewPalette);
  const list = editList(p).filter((o) => o.stitch.type === 'satin');
  if (!list.length) return null;
  const first = list[0];
  const lanes = lanesOf(first);
  const on = common(list, (o) => lanesOf(o).length >= MIN_LANES);
  const label = cmdLabel('cmd.param', { name: '$t:multiColour.lanes' });
  const set = (next: SatinLane[]) => (o: KObject) => withLanes(o, next);
  const total = lanes.reduce((s, l) => s + Math.max(0, l.fraction), 0) || 1;
  // A lane's share changes; the others keep their proportions in the rest of the width.
  const setShare = (i: number, percent: number) => {
    const f = Math.min(0.95, Math.max(0.05, percent / 100));
    const rest = lanes.reduce((s, l, j) => (j === i ? s : s + Math.max(0, l.fraction)), 0);
    return set(lanes.map((l, j) => ({ ...l, fraction: j === i ? f : rest > 0 ? (Math.max(0, l.fraction) / rest) * (1 - f) : (1 - f) / (lanes.length - 1) })));
  };
  return (
    <>
      <SwitchRow
        label={t('multiColour.lanes')}
        hint={t('multiColour.lanesHint')}
        checked={on.value}
        mixed={on.mixed}
        mixedLabel={t('props.mixed')}
        onChange={(v) => p.commit(v ? (o) => (lanesOf(o).length >= MIN_LANES ? o : withLanes(o, equalLanes([o.thread, nextThread(o.thread, palette.length)]))) : set([]), label)}
      />
      {on.value && !on.mixed && lanes.length >= MIN_LANES && (
        <>
          <ColourBar parts={lanes.map((l) => ({ share: l.fraction, thread: l.thread }))} />
          <div role="list" aria-label={t('multiColour.laneList')}>
            {lanes.map((l, i) => (
              <div className="k-layer-card" role="listitem" key={i}>
                <div className="k-layer-head">
                  <span className="k-lt-alt-n">{i + 1}</span>
                  <ThreadSwatches value={l.thread} label={t('multiColour.laneThread', { n: i + 1 })} onChange={(v) => v !== null && p.commit(set(lanes.map((x, j) => (j === i ? { ...x, thread: v } : x))), label)} />
                  {lanes.length > MIN_LANES && (
                    <button
                      type="button"
                      className="k-icon-btn small"
                      aria-label={t('multiColour.removeLane', { n: i + 1 })}
                      title={t('multiColour.removeLane', { n: i + 1 })}
                      onClick={() => p.commit(set(equalLanes(lanes.filter((_, j) => j !== i).map((x) => x.thread))), label)}
                    >
                      <Trash2 size={14} aria-hidden />
                    </button>
                  )}
                </div>
                <NumberField
                  label={t('multiColour.share')}
                  value={Math.round((Math.max(0, l.fraction) / total) * 100)}
                  min={5}
                  max={95}
                  step={5}
                  decimals={0}
                  unit="%"
                  onPreview={(v) => p.preview(setShare(i, v))}
                  onCommit={(v) => p.commit(setShare(i, v), label)}
                  onCancel={p.cancel}
                />
              </div>
            ))}
          </div>
          {lanes.length < MAX_LANES && (
            <button
              type="button"
              className="k-btn ghost small"
              onClick={() => p.commit(set(equalLanes([...lanes.map((x) => x.thread), nextThread(lanes[lanes.length - 1].thread, palette.length)])), label)}
            >
              <Plus size={14} aria-hidden /> {t('multiColour.addLane')}
            </button>
          )}
        </>
      )}
    </>
  );
}
