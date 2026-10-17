// Position (bbox centre), size and rotation numerics. Edits become world-space transforms
// applied after the object's own transform.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { FlipHorizontal2, FlipVertical2, Link, Unlink } from 'lucide-react';
import type { Affine, KObject, ObjectId, Rect } from '@kasnak/engine-api';
import { affineRotationDeg, composeLinear, decomposeAffine, invert, multiply, rectCenter, rotation, scaling, skewing, translation, unionRects } from '../../lib/geometry';
import { withWorldTransform } from '../../lib/objects';
import { useApp } from '../../app/context';
import { NumberField, Section } from '../common/controls';
import { useObjectEdit } from './useObjectEdit';
import { cmdLabel } from '../../app/labels';

export function TransformSection({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const ids: ObjectId[] = objects.filter((o) => !o.locked).map((o) => o.id);
  const bounds = useApp((s) => s.bounds);
  const { previewTransform, commitTransform, cancel } = useObjectEdit(ids);
  const [lock, setLock] = useState(true);
  const box: Rect | null = unionRects(objects.map((o) => bounds[o.id]).filter(Boolean));
  if (!box || ids.length === 0) return null;
  const c = rectCenter(box);
  const w = box.max.x - box.min.x;
  const h = box.max.y - box.min.y;
  const rot = objects.length === 1 ? affineRotationDeg(objects[0].transform) : 0;
  // Skew: one object → its own horizontal skew (absolute, in its frame); several → a world skew
  // of the whole selection around its centre (the field then starts at 0).
  const single = objects.length === 1 ? decomposeAffine(objects[0].transform) : null;
  const skew = single ? Math.round(single.skew * 10) / 10 : 0;
  const skewMatrix = (deg: number): Affine => {
    const v = Math.max(-80, Math.min(80, deg));
    if (!single) return skewing(v, 0, c);
    const old = objects[0].transform ?? [1, 0, 0, 1, 0, 0];
    const next = composeLinear(single.rotation, v, single.sx, single.sy);
    const inv = invert([old[0], old[1], old[2], old[3], 0, 0]) ?? [1, 0, 0, 1, 0, 0];
    const lin = multiply(next, inv);
    return multiply(translation(c.x, c.y), multiply(lin, translation(-c.x, -c.y)));
  };
  const mm = t('units.mm');

  const preview = (m: Affine) => previewTransform(m, (o) => withWorldTransform(o, m));
  const commit = (m: Affine, label: string) => void commitTransform((o) => withWorldTransform(o, m), label);
  const scaleM = (nw: number | null, nh: number | null): Affine => {
    const sx = nw !== null ? (w > 1e-6 ? nw / w : 1) : nh !== null && lock ? (h > 1e-6 ? nh / h : 1) : 1;
    const sy = nh !== null ? (h > 1e-6 ? nh / h : 1) : nw !== null && lock ? (w > 1e-6 ? nw / w : 1) : 1;
    return scaling(sx, sy, c);
  };

  return (
    <Section
      title={t('transform.title')}
      actions={
        <div className="k-section-actions">
          <button type="button" className="k-icon-btn small" title={t('transform.flipH')} aria-label={t('transform.flipH')} onClick={() => commit(scaling(-1, 1, c), cmdLabel('cmd.flip'))}>
            <FlipHorizontal2 size={14} />
          </button>
          <button type="button" className="k-icon-btn small" title={t('transform.flipV')} aria-label={t('transform.flipV')} onClick={() => commit(scaling(1, -1, c), cmdLabel('cmd.flip'))}>
            <FlipVertical2 size={14} />
          </button>
        </div>
      }
    >
      <div className="k-grid-2">
        <NumberField
          label="X"
          value={c.x}
          min={-500}
          max={500}
          step={0.5}
          decimals={1}
          unit={mm}
          onPreview={(v) => preview(translation(v - c.x, 0))}
          onCommit={(v) => commit(translation(v - c.x, 0), cmdLabel('cmd.move'))}
          onCancel={cancel}
        />
        <NumberField
          label="Y"
          value={c.y}
          min={-500}
          max={500}
          step={0.5}
          decimals={1}
          unit={mm}
          onPreview={(v) => preview(translation(0, v - c.y))}
          onCommit={(v) => commit(translation(0, v - c.y), cmdLabel('cmd.move'))}
          onCancel={cancel}
        />
      </div>
      {/* UX F28: the keep-proportions link sits between width and height */}
      <div className="k-size-row">
        <NumberField
          label={t('transform.w')}
          value={w}
          min={0.5}
          max={1000}
          step={0.5}
          decimals={1}
          unit={mm}
          onPreview={(v) => preview(scaleM(v, null))}
          onCommit={(v) => commit(scaleM(v, null), cmdLabel('cmd.scale'))}
          onCancel={cancel}
        />
        <button
          type="button"
          className={`k-icon-btn small k-size-link${lock ? ' active' : ''}`}
          aria-pressed={lock}
          title={t('transform.lockAspect')}
          aria-label={t('transform.lockAspect')}
          onClick={() => setLock(!lock)}
        >
          {lock ? <Link size={14} /> : <Unlink size={14} />}
        </button>
        <NumberField
          label={t('transform.h')}
          value={h}
          min={0.5}
          max={1000}
          step={0.5}
          decimals={1}
          unit={mm}
          onPreview={(v) => preview(scaleM(null, v))}
          onCommit={(v) => commit(scaleM(null, v), cmdLabel('cmd.scale'))}
          onCancel={cancel}
        />
      </div>
      <div className="k-transform-extra">
        <div className="k-grow">
          <NumberField
            label={t('transform.rotation')}
            value={rot}
            min={-180}
            max={180}
            step={1}
            decimals={1}
            unit="°"
            onPreview={(v) => preview(rotation(v - rot, c))}
            onCommit={(v) => commit(rotation(v - rot, c), cmdLabel('cmd.rotate'))}
            onCancel={cancel}
          />
        </div>
      </div>
      <NumberField
        label={t('transform.skew')}
        hint={t('transform.skewHint')}
        value={skew}
        min={-60}
        max={60}
        step={1}
        decimals={1}
        unit="°"
        onPreview={(v) => preview(skewMatrix(v))}
        onCommit={(v) => commit(skewMatrix(v), cmdLabel('cmd.skew'))}
        onCancel={cancel}
      />
    </Section>
  );
}
