// ui-decor (K5): parameters of the motif stitch kinds — motif run (OS-09) and motif fill / motif
// column (FS-10, FS-11). The motif comes from the visual picker (live preview while pointing);
// size, spacing, offset and angle preview live while dragged and commit one undo step on release.
// A motif from My motifs is copied into the design in the same step.

import { useTranslation } from 'react-i18next';
import { Undo2 } from 'lucide-react';
import type { Command, KObject, StitchKindName } from '@kasnak/engine-api';
import { switchStitch } from '../lib/objects';
import { useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { FieldRow, NumberField, Segmented, SwitchRow } from '../components/common/controls';
import { AngleControl } from '../components/panels/AngleControl';
import { editList, type EditProps } from '../components/panels/editProps';
import { common } from '../components/panels/legacy';
import type { Controller } from '../store/controller';
import { MotifPicker } from './MotifPicker';
import { ensureMotifInDesign } from './motifs';

const param = (key: string) => cmdLabel('decor.cmd.motifParam', { name: `$t:decor.motifParams.${key}` });

/** Commands setting the motif of `ids` (plus the design copy of a "mine" motif). */
function motifCommands(c: Controller, d: Parameters<Parameters<Controller['exec']>[0]>[0], ids: string[], id: string): Command[] {
  const ups: Command[] = [];
  for (const oid of ids) {
    const o = d.objects.find((x) => x.id === oid);
    if (!o || (o.stitch.type !== 'motif_run' && o.stitch.type !== 'motif_fill') || o.stitch.motif === id) continue;
    ups.push({ type: 'update_object', object: { ...o, stitch: { ...o.stitch, motif: id } } as KObject });
  }
  return ups.length ? [...ensureMotifInDesign(c, d, id), ...ups] : [];
}

export function MotifParams(p: EditProps) {
  const { t } = useTranslation();
  const c = useController();
  const list = editList(p).filter((o) => o.stitch.type === 'motif_run' || o.stitch.type === 'motif_fill');
  if (!list.length) return null;
  const type = list[0].stitch.type;
  const same = list.filter((o) => o.stitch.type === type);
  const ids = same.map((o) => o.id);
  const get = (k: string) => common(same, (o) => (o.stitch as unknown as Record<string, unknown>)[k]);
  const motif = get('motif');
  const set = (k: string, v: unknown) => (o: KObject): KObject => (o.stitch.type === type ? ({ ...o, stitch: { ...o.stitch, [k]: v } } as KObject) : o);
  const num = (k: string, min: number, max: number, step: number, decimals: number, extra: { hardMin?: number; hardMax?: number; scale?: number; slider?: boolean; unit?: string } = {}) => {
    const v = get(k);
    const scale = extra.scale ?? 1;
    return (
      <NumberField
        key={k}
        label={t(`decor.motifParams.${k}`)}
        hint={t(`decor.motifParams.${k}Hint`, { defaultValue: '' }) || undefined}
        value={Number(v.value) * scale}
        mixed={v.mixed}
        min={min}
        max={max}
        step={step}
        decimals={decimals}
        unit={extra.unit ?? t('units.mm')}
        slider={extra.slider ?? true}
        hardMin={extra.hardMin}
        hardMax={extra.hardMax}
        onPreview={(x) => p.preview(set(k, x / scale))}
        onCommit={(x) => p.commit(set(k, x / scale), param(k))}
        onCancel={p.cancel}
      />
    );
  };
  const pick = (id: string | null) => {
    if (!id) return;
    void c.exec((d) => c.batch(motifCommands(c, d, ids, id), cmdLabel('decor.cmd.motif')), {});
  };
  const preview = (id: string | null) => {
    if (id === null) {
      p.cancel();
      return;
    }
    c.previewBuild((d) => {
      const cmds = motifCommands(c, d, ids, id);
      return cmds.length ? { type: 'batch', commands: cmds, label: '' } : null;
    });
  };
  const repeats = get('repeats');
  // ui-fn (arrange/digitize), owner report 2026-10-27: the way out — back to the plain stitch
  const plain = (o: KObject): StitchKindName => (o.stitch.type === 'motif_run' ? 'run' : o.shape.type === 'column' ? 'satin' : 'fill');
  const plainKind = plain(same[0]);
  const toPlain = () => p.commit((o) => (o.stitch.type === 'motif_run' || o.stitch.type === 'motif_fill' ? switchStitch(o, plain(o)) : o), cmdLabel('cmd.stitchType', { type: `$t:stitch.${plainKind}` }));
  return (
    <div className="k-decor-motif-params">
      <div className="k-inline-actions k-decor-backout">
        <button type="button" className="k-btn small" title={t('decor.backOut.toPlainHint')} onClick={toPlain}>
          <Undo2 size={14} aria-hidden /> {t(plainKind === 'run' ? 'decor.backOut.toPlainRun' : plainKind === 'satin' ? 'decor.backOut.toPlainSatin' : 'decor.backOut.toPlainFill')}
        </button>
      </div>
      <FieldRow label={t(type === 'motif_run' ? 'decor.motifParams.motif' : 'decor.motifParams.fillMotif')} stacked>
        <MotifPicker kind="motif" value={motif.mixed ? '' : String(motif.value)} onPick={pick} onPreview={preview} label={t('decor.motifParams.motif')} />
      </FieldRow>
      {num('size', 2, 30, 0.5, 1, { hardMin: 1, hardMax: 500 })}
      {type === 'motif_run' ? (
        <>
          {num('spacing', 0, 10, 0.1, 1, { hardMax: 100 })}
          <SwitchRow label={t('decor.motifParams.flip')} hint={t('decor.motifParams.flipHint')} checked={!!get('flip').value} mixed={get('flip').mixed} mixedLabel={t('props.mixed')} onChange={(v) => p.commit(set('flip', v), param('flip'))} />
          <SwitchRow label={t('decor.motifParams.alternate')} hint={t('decor.motifParams.alternateHint')} checked={!!get('alternate').value} mixed={get('alternate').mixed} mixedLabel={t('props.mixed')} onChange={(v) => p.commit(set('alternate', v), param('alternate'))} />
        </>
      ) : (
        <>
          {num('spacing_x', 2, 40, 0.5, 1, { hardMin: 0.5, hardMax: 500 })}
          {num('spacing_y', 2, 40, 0.5, 1, { hardMin: 0.5, hardMax: 500 })}
          {num('row_offset', 0, 100, 5, 0, { scale: 100, unit: '%' })}
          {list.length === 1 && (
            <AngleControl
              angle={Number(get('angle_deg').value)}
              allowAuto={false}
              hint={t('decor.motifParams.angleHint')}
              onPreview={(a) => p.preview(set('angle_deg', a ?? 0))}
              onCommit={(a) => p.commit(set('angle_deg', a ?? 0), param('angle_deg'))}
              onCancel={p.cancel}
            />
          )}
        </>
      )}
      <FieldRow label={t('decor.motifParams.repeats')}>
        <Segmented<string>
          ariaLabel={t('decor.motifParams.repeats')}
          value={repeats.mixed ? '' : String(repeats.value)}
          options={[
            { value: '1', label: t('decor.motifParams.single') },
            { value: '3', label: t('decor.motifParams.triple') },
          ]}
          onChange={(v) => p.commit(set('repeats', Number(v)), param('repeats'))}
        />
      </FieldRow>
      {type === 'motif_fill' && same.some((o) => o.shape.type === 'column') && <p className="k-field-hint">{t('decor.motifParams.columnHint')}</p>}
    </div>
  );
}
