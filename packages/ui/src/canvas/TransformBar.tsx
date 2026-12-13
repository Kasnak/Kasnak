// ui-fixes (owner report 2026-10-26): position, size and rotation of the selection in the canvas
// bar, next to Scale / Skew and Snap (they used to be the "Position and size" section of the
// properties panel): X, Y (centre), W, keep-proportions lock, H, rotation, flip left–right /
// top–bottom, and the skew angle while the Skew handles are chosen. Every field previews live and
// commits one undo step; edits are world-space transforms after the object's own transform.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { FlipHorizontal2, FlipVertical2, Link, Unlink } from 'lucide-react';
import type { Affine, KObject, ObjectId, Rect } from '@kasnak/engine-api';
import { affineRotationDeg, composeLinear, decomposeAffine, invert, multiply, rectCenter, rotation, scaling, skewing, translation, unionRects } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { useApp, useAppShallow, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { NumberInput } from '../components/common/NumberInput';
import { useObjectEdit } from '../components/panels/useObjectEdit';
import { rememberTransform } from '../builders/transform'; // Transform again

export function TransformBar() {
  const { t } = useTranslation();
  const ctl = useController();
  const objects = useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
  const bounds = useApp((s) => s.bounds);
  const handleMode = useApp((s) => s.handleMode);
  const ids: ObjectId[] = objects.filter((o) => !o.locked).map((o) => o.id);
  const { previewTransform, commitTransform, cancel } = useObjectEdit(ids);
  const [lock, setLock] = useState(true);
  const box: Rect | null = unionRects(objects.map((o) => bounds[o.id]).filter(Boolean));
  if (!box || ids.length === 0) return null;
  const c = rectCenter(box);
  const w = box.max.x - box.min.x;
  const h = box.max.y - box.min.y;
  const rot = objects.length === 1 ? affineRotationDeg(objects[0].transform) : 0;
  const mm = t('units.mm');
  const preview = (m: Affine) => previewTransform(m, (o) => withWorldTransform(o, m));
  const commit = (m: Affine, label: string) => {
    rememberTransform(ctl, m, box, c, false);
    void commitTransform((o) => withWorldTransform(o, m), label);
  };
  const scaleM = (nw: number | null, nh: number | null): Affine => {
    const sx = nw !== null ? (w > 1e-6 ? nw / w : 1) : nh !== null && lock ? (h > 1e-6 ? nh / h : 1) : 1;
    const sy = nh !== null ? (h > 1e-6 ? nh / h : 1) : nw !== null && lock ? (w > 1e-6 ? nw / w : 1) : 1;
    return scaling(sx, sy, c);
  };
  const field = (label: string, aria: string, value: number, o: { min: number; max: number; step: number; decimals: number; unit: string }, onPreview: (v: number) => void, onCommit: (v: number) => void) => (
    <label className="k-inline-field k-tf-field" title={aria}>
      <span className="k-tf-label">{label}</span>
      <NumberInput value={value} min={o.min} max={o.max} step={o.step} decimals={o.decimals} unit={o.unit} ariaLabel={aria} onPreview={onPreview} onCommit={onCommit} onCancel={cancel} />
    </label>
  );
  return (
    <div className="k-tf-bar" role="group" aria-label={t('layout.transform.label')}>
      {field('X', t('layout.transform.x'), c.x, { min: -500, max: 500, step: 0.5, decimals: 1, unit: mm }, (v) => preview(translation(v - c.x, 0)), (v) => commit(translation(v - c.x, 0), cmdLabel('cmd.move')))}
      {field('Y', t('layout.transform.y'), c.y, { min: -500, max: 500, step: 0.5, decimals: 1, unit: mm }, (v) => preview(translation(0, v - c.y)), (v) => commit(translation(0, v - c.y), cmdLabel('cmd.move')))}
      {field(t('layout.transform.wShort'), t('transform.w'), w, { min: 0.5, max: 1000, step: 0.5, decimals: 1, unit: mm }, (v) => preview(scaleM(v, null)), (v) => commit(scaleM(v, null), cmdLabel('cmd.scale')))}
      <button type="button" className={`k-icon-btn small k-size-link${lock ? ' active' : ''}`} aria-pressed={lock} title={t('transform.lockAspect')} aria-label={t('transform.lockAspect')} onClick={() => setLock(!lock)}>
        {lock ? <Link size={14} /> : <Unlink size={14} />}
      </button>
      {field(t('layout.transform.hShort'), t('transform.h'), h, { min: 0.5, max: 1000, step: 0.5, decimals: 1, unit: mm }, (v) => preview(scaleM(null, v)), (v) => commit(scaleM(null, v), cmdLabel('cmd.scale')))}
      {field('⟳', t('transform.rotation'), rot, { min: -180, max: 180, step: 1, decimals: 1, unit: '°' }, (v) => preview(rotation(v - rot, c)), (v) => commit(rotation(v - rot, c), cmdLabel('cmd.rotate')))}
      {handleMode === 'skew' && <SkewField objects={objects} centre={c} preview={preview} commit={commit} />}
      <span className="k-tf-flips">
        <button type="button" className="k-icon-btn small" title={t('transform.flipH')} aria-label={t('transform.flipH')} onClick={() => commit(scaling(-1, 1, c), cmdLabel('cmd.flip'))}>
          <FlipHorizontal2 size={14} />
        </button>
        <button type="button" className="k-icon-btn small" title={t('transform.flipV')} aria-label={t('transform.flipV')} onClick={() => commit(scaling(1, -1, c), cmdLabel('cmd.flip'))}>
          <FlipVertical2 size={14} />
        </button>
      </span>
    </div>
  );
}

/** Skew: one object → its own horizontal skew (absolute); several → a world skew from 0. */
function SkewField({ objects, centre, preview, commit }: { objects: KObject[]; centre: { x: number; y: number }; preview: (m: Affine) => void; commit: (m: Affine, label: string) => void }) {
  const { t } = useTranslation();
  const single = objects.length === 1 ? decomposeAffine(objects[0].transform) : null;
  const skew = single ? Math.round(single.skew * 10) / 10 : 0;
  const skewMatrix = (deg: number): Affine => {
    const v = Math.max(-80, Math.min(80, deg));
    if (!single) return skewing(v, 0, centre);
    const old = objects[0].transform ?? [1, 0, 0, 1, 0, 0];
    const next = composeLinear(single.rotation, v, single.sx, single.sy);
    const inv = invert([old[0], old[1], old[2], old[3], 0, 0]) ?? [1, 0, 0, 1, 0, 0];
    const lin = multiply(next, inv);
    return multiply(translation(centre.x, centre.y), multiply(lin, translation(-centre.x, -centre.y)));
  };
  return (
    <label className="k-inline-field k-tf-field" title={t('transform.skewHint')}>
      <span className="k-tf-label">⧄</span>
      <NumberInput value={skew} min={-60} max={60} step={1} decimals={1} unit="°" ariaLabel={t('transform.skew')} onPreview={(v) => preview(skewMatrix(v))} onCommit={(v) => commit(skewMatrix(v), cmdLabel('cmd.skew'))} />
    </label>
  );
}
