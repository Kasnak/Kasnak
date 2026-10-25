// Properties of one selected object, and the common fields of a multi-selection.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { Eye, EyeOff, Lock, LockOpen, Trash2, CopyPlus, Donut, SquareDashed, TriangleAlert } from 'lucide-react';
import type { KObject, StitchKindName } from '@kasnak/engine-api';
import { useController } from '../../app/context';
import { angleKind, availableStitchKinds, canAddBorder, canAddHole, IMPORTED_SCALE_LIMIT, importedScaleChange, objectAngle, switchStitch, withAngle } from '../../lib/objects';
import { AngleControl } from './AngleControl';
import { Section, TileChoice } from '../common/controls';
import { EntryExitSection, LocksSection, StitchParams, UnderlaySection } from './StitchParams';
import { AfterObjectSection, RemoveOverlapsRow } from './K2Params';
import { STITCH_ICONS } from './icons';
import { TextSection } from './TextSection';
import { TransformSection } from './TransformSection';
import { useObjectEdit } from './useObjectEdit';
import { ObjectIcon } from '../common/ObjectIcon';
import { ThreadPicker } from './ThreadPicker';
import { cmdLabel } from '../../app/labels';
// ui-lettering (K4)
import { LetteringObjectExtras } from '../../lettering/ObjectExtras';
// ui-decor (K5)
import { DecorMultiExtras, DecorObjectExtras } from '../../decor/DecorObjectExtras';

export function ObjectPanel({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const adv = c.engine.features.advancedStitches;
  const { preview, commit, cancel } = useObjectEdit([obj.id]);
  const [name, setName] = useState(obj.name);
  useEffect(() => setName(obj.name), [obj.name, obj.id]);
  const kinds = availableStitchKinds(obj, adv);
  const edit = { obj, preview, commit, cancel };

  return (
    <div className="k-panel-scroll">
      <div className="k-object-top">
      <div className="k-object-header">
        <span className="k-object-icon">
          <ObjectIcon obj={obj} size={18} />
        </span>
        <input
          className="k-name-input"
          aria-label={t('props.name')}
          value={name}
          placeholder={t('props.unnamed')}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name !== obj.name && commit((o) => ({ ...o, name }), cmdLabel('cmd.rename'))}
          onKeyDown={(e) => {
            if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
            if (e.key === 'Escape') setName(obj.name);
          }}
        />
        <button
          type="button"
          className="k-icon-btn small"
          aria-pressed={!obj.visible}
          aria-label={obj.visible ? t('props.hide') : t('props.show')}
          title={obj.visible ? t('props.hide') : t('props.show')}
          onClick={() => commit((o) => ({ ...o, visible: !o.visible }), cmdLabel('cmd.visibility'))}
        >
          {obj.visible ? <Eye size={15} /> : <EyeOff size={15} />}
        </button>
        <button
          type="button"
          className={`k-icon-btn small${obj.locked ? ' active' : ''}`}
          aria-pressed={obj.locked}
          aria-label={obj.locked ? t('props.unlock') : t('props.lock')}
          title={obj.locked ? t('props.unlock') : t('props.lock')}
          onClick={() => commit((o) => ({ ...o, locked: !o.locked }), cmdLabel('cmd.lock'))}
        >
          {obj.locked ? <Lock size={15} /> : <LockOpen size={15} />}
        </button>
      </div>
      {/* UX F2: the object's actions right under its header (sticky, wrapping) */}
      <div className="k-object-actions" role="group" aria-label={t('props.actions')}>
        {canAddBorder(obj) && (
          <button type="button" className="k-btn small" onClick={() => void c.addSatinBorder()} title={t('menu.addBorderHint')}>
            <SquareDashed size={14} aria-hidden /> {t('menu.addBorder')}
          </button>
        )}
        {canAddHole(obj) && (
          <button type="button" className="k-btn small" onClick={() => c.setTool('hole')} title={t('menu.addHoleHint')}>
            <Donut size={14} aria-hidden /> {t('menu.addHole')}
          </button>
        )}
        <button type="button" className="k-btn ghost small" onClick={() => void c.duplicateSelection()}>
          <CopyPlus size={14} aria-hidden /> {t('menu.duplicate')}
        </button>
        <button type="button" className="k-btn ghost small danger" onClick={() => void c.deleteObjects([obj.id])}>
          <Trash2 size={14} aria-hidden /> {t('menu.delete')}
        </button>
      </div>
      </div>
      {obj.locked && <p className="k-banner info">{t('props.lockedHint')}</p>}
      {(importedScaleChange(obj) ?? 0) > IMPORTED_SCALE_LIMIT && (
        <p className="k-banner warning" role="note">
          <TriangleAlert size={14} aria-hidden className="sev-warning" />
          {t('props.importedScaled', { percent: Math.round((importedScaleChange(obj) ?? 0) * 100) })}
        </p>
      )}

      <Section title={t('props.thread')}>
        <ThreadPicker value={obj.thread} onChange={(i) => commit((o) => ({ ...o, thread: i }), cmdLabel('cmd.thread'))} />
      </Section>

      {obj.shape.type === 'text' && <TextSection {...edit} />}

      {kinds.length > 1 && (
        <Section title={t('props.stitchType')}>
          <TileChoice<StitchKindName>
            ariaLabel={t('props.stitchType')}
            value={obj.stitch.type}
            options={stitchTiles(t, kinds)}
            onChange={(k) => commit((o) => switchStitch(o, k), cmdLabel('cmd.stitchType', { type: `$t:stitch.${k}` }))}
          />
          <p className="k-field-hint">{t(`stitchHint.${obj.stitch.type}`)}</p>
          <StitchParams {...edit} advancedFeature={adv} />
        </Section>
      )}
      {kinds.length === 1 && obj.shape.type !== 'text' && (
        <Section title={t(`stitch.${obj.stitch.type}`)}>
          <p className="k-field-hint">{t(`stitchHint.${obj.stitch.type}`)}</p>
          <StitchParams {...edit} advancedFeature={adv} />
        </Section>
      )}

      <UnderlaySection {...edit} advancedFeature={adv} />
      {obj.shape.type !== 'stitches' && <LocksSection {...edit} />}
      <AfterObjectSection {...edit} />
      {/* ui-lettering (K4): envelope (LT-11, AR-21), guide object (OS-13) */}
      <LetteringObjectExtras {...edit} />
      {/* ui-decor (K5): linked copies, branch unit, machine functions, motif from this line, styles */}
      <DecorObjectExtras obj={obj} />
      <TransformSection objects={[obj]} />
      <EntryExitSection {...edit} />
    </div>
  );
}

export function MultiPanel({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const adv = c.engine.features.advancedStitches;
  const ids = objects.map((o) => o.id);
  const { commit, preview, cancel } = useObjectEdit(ids);
  // Stitch angle of every fill / satin / text object in the selection, edited as one batch.
  const angled = objects.filter((o) => angleKind(o) !== null);
  const angleValues = new Set(angled.map((o) => objectAngle(o) ?? null));
  const multiAngle: number | null | 'mixed' = angleValues.size === 1 ? ([...angleValues][0] as number | null) : 'mixed';
  const threads = new Set(objects.map((o) => o.thread));
  const commonThread = threads.size === 1 ? objects[0].thread : -1;
  // Stitch types every selected object supports.
  const kindSets = objects.map((o) => new Set(availableStitchKinds(o, adv)));
  const common = [...(kindSets[0] ?? [])].filter((k) => kindSets.every((s) => s.has(k)));
  const types = new Set(objects.map((o) => o.stitch.type));
  const curType = types.size === 1 ? objects[0].stitch.type : null;
  const allVisible = objects.every((o) => o.visible);
  const allLocked = objects.every((o) => o.locked);
  // SE-14: every common parameter, editable on all selected objects at once (one undo step)
  const edit = { obj: objects[0], objs: objects, preview, commit, cancel };

  return (
    <div className="k-panel-scroll">
      <div className="k-object-header">
        <span className="k-multi-count">{t('props.multi', { count: objects.length })}</span>
        <button
          type="button"
          className="k-icon-btn small"
          aria-label={allVisible ? t('props.hide') : t('props.show')}
          title={allVisible ? t('props.hide') : t('props.show')}
          onClick={() => commit((o) => ({ ...o, visible: !allVisible }), cmdLabel('cmd.visibility'))}
        >
          {allVisible ? <Eye size={15} /> : <EyeOff size={15} />}
        </button>
        <button
          type="button"
          className={`k-icon-btn small${allLocked ? ' active' : ''}`}
          aria-label={allLocked ? t('props.unlock') : t('props.lock')}
          title={allLocked ? t('props.unlock') : t('props.lock')}
          onClick={() => commit((o) => ({ ...o, locked: !allLocked }), cmdLabel('cmd.lock'))}
        >
          {allLocked ? <Lock size={15} /> : <LockOpen size={15} />}
        </button>
      </div>
      <Section title={t('props.thread')}>
        <ThreadPicker value={commonThread} onChange={(i) => commit((o) => ({ ...o, thread: i }), cmdLabel('cmd.thread'))} />
      </Section>
      {common.length > 1 && (
        <Section title={t('props.stitchType')}>
          <TileChoice<StitchKindName>
            ariaLabel={t('props.stitchType')}
            value={curType ?? ''}
            options={stitchTiles(t, common)}
            onChange={(k) => commit((o) => switchStitch(o, k), cmdLabel('cmd.stitchType', { type: `$t:stitch.${k}` }))}
          />
          {!curType && <p className="k-field-hint">{t('props.mixedTypes')}</p>}
          {curType && <StitchParams {...edit} advancedFeature={adv} hideAngle />}
          {!curType && <RemoveOverlapsRow {...edit} />}
        </Section>
      )}
      {common.length <= 1 && curType && (
        <Section title={t(`stitch.${curType}`)}>
          <StitchParams {...edit} advancedFeature={adv} hideAngle />
        </Section>
      )}
      {angled.length > 0 && (
        <Section title={t('angle.label')}>
          <AngleControl
            angle={multiAngle}
            hideLabel
            allowAuto={angled.some((o) => angleKind(o) !== 'fill')}
            hint={t('angle.multiHint', { count: angled.length })}
            onPreview={(a) => preview((o) => withAngle(o, a))}
            onCommit={(a) => commit((o) => withAngle(o, a), cmdLabel('cmd.stitchAngle'))}
            onCancel={cancel}
          />
        </Section>
      )}
      <UnderlaySection {...edit} advancedFeature={adv} />
      <LocksSection {...edit} />
      <AfterObjectSection {...edit} />
      {/* ui-decor (K5): linked copies of each, branching / redwork, batch appliqués, styles */}
      <DecorMultiExtras objects={objects} />
      <TransformSection objects={objects} />
      <div className="k-panel-actions k-wrap">
        <button type="button" className="k-btn ghost small" onClick={() => void c.duplicateSelection()}>
          <CopyPlus size={14} aria-hidden /> {t('menu.duplicate')}
        </button>
        <button type="button" className="k-btn ghost small danger" onClick={() => void c.deleteSelection()}>
          <Trash2 size={14} aria-hidden /> {t('menu.delete')}
        </button>
      </div>
    </div>
  );
}

/** Stitch type tiles (icon + name, the hint as description). */
function stitchTiles(t: TFunction, kinds: StitchKindName[]) {
  return kinds.map((k) => ({ value: k, label: t(`stitch.${k}`), icon: STITCH_ICONS[k], description: t(`stitchHint.${k}`) }));
}
