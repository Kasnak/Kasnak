// Properties of one selected object, and the common fields of a multi-selection.
// ui-fixes (owner report 2026-10-26): the panel keeps only stitch settings, in named fold-away
// groups (PanelGroup: "Lettering" for text, "Thread & stitch", "Underlay", "Pull & push" /
// "Advanced", "Effects", "Tie-in & tie-off"). The header holds the name, eye, lock, the guide
// toggle, the Style dropdown and the hide button. Decorating moved to the selection bar and the
// function panel (functions/), position and size to the transform bar under the canvas, and entry /
// exit, "after this object", machine functions and the branch unit to the sewing-order strip.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { Eye, EyeOff, Lock, LockOpen, Trash2, CopyPlus, Donut, SquareDashed, TriangleAlert, PencilRuler } from 'lucide-react';
import type { KObject, StitchKindName } from '@kasnak/engine-api';
import { useController } from '../../app/context';
import { angleKind, availableStitchKinds, canAddBorder, canAddHole, IMPORTED_SCALE_LIMIT, importedScaleChange, objectAngle, switchStitch, withAngle } from '../../lib/objects';
import { AngleControl } from './AngleControl';
import { Section, TileChoice } from '../common/controls';
import { LocksSection, StitchParams, stitchParts, takesUnderlay, UnderlaySection } from './StitchParams';
import { HiddenEdgeRunRow, RemoveOverlapsRow } from './K2Params';
import { STITCH_ICONS } from './icons';
import { TextSection } from './TextSection';
import { useObjectEdit } from './useObjectEdit';
import { ObjectIcon } from '../common/ObjectIcon';
import { ThreadPicker } from './ThreadPicker';
import { cmdLabel } from '../../app/labels';
import { PanelGroup } from './PanelGroup';
// ui-lettering (K4): guide objects (OS-13)
import { toggleGuide } from '../../lettering/commands';
// ui-decor (K5): named styles (CU-07)
import { StyleMenu } from '../../decor/StylesPanel';
// ui-fixes (owner report 2026-10-26)
import { PropsCollapseButton } from '../../functions/PropsToggle';
import { convertible, openConvertPanel } from '../../convert/ConvertPanel';

/** The guide toggle of the header (OS-13: shown and printed, never stitched). */
function GuideToggle({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const editable = objects.filter((o) => !o.locked);
  const on = editable.length > 0 && editable.every((o) => o.guide);
  return (
    <button
      type="button"
      className={`k-icon-btn small${on ? ' active' : ''}`}
      aria-pressed={on}
      disabled={!editable.length}
      aria-label={t('lettering.guide.title')}
      title={on ? t('layout.header.guideOff') : t('layout.header.guide')}
      onClick={() => void toggleGuide(c)}
    >
      <PencilRuler size={15} />
    </button>
  );
}

/** "Pull & push" (fill / satin) or "Advanced" and "Effects": groups only where they exist. */
function MoreStitchGroups(edit: Parameters<typeof StitchParams>[0]) {
  const { t } = useTranslation();
  const parts = stitchParts(edit);
  return (
    <>
      {parts.advanced && (
        <PanelGroup id="advanced" title={t(parts.pullPush ? 'layout.groups.pullPush' : 'layout.groups.advanced')}>
          <StitchParams {...edit} part="advanced" />
        </PanelGroup>
      )}
      {parts.effects && (
        <PanelGroup id="effects" title={t('layout.groups.effects')}>
          <StitchParams {...edit} part="effects" />
        </PanelGroup>
      )}
    </>
  );
}

export function ObjectPanel({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const adv = c.engine.features.advancedStitches;
  const { preview, commit, cancel } = useObjectEdit([obj.id]);
  const [name, setName] = useState(obj.name);
  useEffect(() => setName(obj.name), [obj.name, obj.id]);
  const kinds = availableStitchKinds(obj, adv);
  const edit = { obj, preview, commit, cancel };
  const text = obj.shape.type === 'text';

  return (
    <div className="k-object-panel">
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
        <GuideToggle objects={[obj]} />
        <StyleMenu objects={[obj]} />
        <PropsCollapseButton />
      </div>
      {/* UX F2: the object's actions right under its header (sticky, wrapping) */}
      <div className="k-object-actions" role="group" aria-label={t('props.actions')}>
        {canAddBorder(obj) && (
          <button type="button" className="k-btn small" data-lesson="add-border" onClick={() => void c.addSatinBorder()} title={t('menu.addBorderHint')}>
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
      {obj.guide && <p className="k-banner info">{t('lettering.guide.hint')}</p>}
      {(importedScaleChange(obj) ?? 0) > IMPORTED_SCALE_LIMIT && (
        <p className="k-banner warning" role="note">
          <TriangleAlert size={14} aria-hidden className="sev-warning" />
          {t('props.importedScaled', { percent: Math.round((importedScaleChange(obj) ?? 0) * 100) })}
        </p>
      )}

      {text && (
        <PanelGroup id="text" title={t('text.title')}>
          <TextSection {...edit} />
        </PanelGroup>
      )}

      <PanelGroup id="stitch" title={t('layout.groups.stitch')}>
        <Section title={t('props.thread')}>
          <ThreadPicker value={obj.thread} onChange={(i) => commit((o) => ({ ...o, thread: i }), cmdLabel('cmd.thread'))} />
        </Section>
        {kinds.length > 1 && (
          <Section title={t('props.stitchType')}>
            <TileChoice<StitchKindName>
              ariaLabel={t('props.stitchType')}
              value={obj.stitch.type}
              options={stitchTiles(t, kinds)}
              onChange={(k) => commit((o) => switchStitch(o, k), cmdLabel('cmd.stitchType', { type: `$t:stitch.${k}` }))}
            />
            <p className="k-field-hint">{t(`stitchHint.${obj.stitch.type}`)}</p>
            <StitchParams {...edit} advancedFeature={adv} part="main" />
          </Section>
        )}
        {kinds.length === 1 && !text && (
          <Section title={t(`stitch.${obj.stitch.type}`)}>
            <p className="k-field-hint">{t(`stitchHint.${obj.stitch.type}`)}</p>
            {/* D-118: stitches from a machine file become satin, fill and running objects */}
            {c.engine.convertStitches && convertible(obj) && (
              <div className="k-inline-actions">
                <button type="button" className="k-btn small" onClick={() => openConvertPanel(c)}>
                  {t('convert.action')}
                </button>
              </div>
            )}
            <StitchParams {...edit} advancedFeature={adv} part="main" />
          </Section>
        )}
      </PanelGroup>

      {takesUnderlay(obj) && (
        <PanelGroup id="underlay" title={t('underlay.title')} summary={t(`underlay.${obj.underlay.mode}`)}>
          <UnderlaySection {...edit} advancedFeature={adv} />
        </PanelGroup>
      )}
      {kinds.length >= 1 && !text && <MoreStitchGroups {...edit} advancedFeature={adv} />}
      {obj.shape.type !== 'stitches' && (
        <PanelGroup id="locks" title={t('layout.groups.locks')} flat={[t('locks.title')]}>
          <LocksSection {...edit} />
        </PanelGroup>
      )}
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
    <div className="k-object-panel">
      <div className="k-object-top">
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
        <GuideToggle objects={objects} />
        <StyleMenu objects={objects} />
        <PropsCollapseButton />
      </div>
      <div className="k-object-actions" role="group" aria-label={t('props.actions')}>
        <button type="button" className="k-btn ghost small" onClick={() => void c.duplicateSelection()}>
          <CopyPlus size={14} aria-hidden /> {t('menu.duplicate')}
        </button>
        <button type="button" className="k-btn ghost small danger" onClick={() => void c.deleteSelection()}>
          <Trash2 size={14} aria-hidden /> {t('menu.delete')}
        </button>
      </div>
      </div>
      <PanelGroup id="stitch" title={t('layout.groups.stitch')}>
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
            {curType && <StitchParams {...edit} advancedFeature={adv} hideAngle part="main" />}
            {!curType && <RemoveOverlapsRow {...edit} />}
            {!curType && <HiddenEdgeRunRow {...edit} />}
          </Section>
        )}
        {common.length <= 1 && curType && (
          <Section title={t(`stitch.${curType}`)}>
            <StitchParams {...edit} advancedFeature={adv} hideAngle part="main" />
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
      </PanelGroup>
      {objects.every(takesUnderlay) && (
        <PanelGroup id="underlay" title={t('underlay.title')}>
          <UnderlaySection {...edit} advancedFeature={adv} />
        </PanelGroup>
      )}
      {curType && <MoreStitchGroups {...edit} advancedFeature={adv} />}
      {objects.some((o) => o.shape.type !== 'stitches') && (
        <PanelGroup id="locks" title={t('layout.groups.locks')} flat={[t('locks.title')]}>
          <LocksSection {...edit} />
        </PanelGroup>
      )}
    </div>
  );
}

/** Stitch type tiles (icon + name, the hint as description). */
function stitchTiles(t: TFunction, kinds: StitchKindName[]) {
  return kinds.map((k) => ({ value: k, label: t(`stitch.${k}`), icon: STITCH_ICONS[k], description: t(`stitchHint.${k}`) }));
}
