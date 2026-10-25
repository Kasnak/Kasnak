// ui-decor (K5): the decorative sections of the properties panel.
//   one object   – linked copies (AR-18 … AR-20), branch / redwork unit (SQ-09, SQ-10), machine
//                  functions pinned to the stitching (SM-03), "Make motif from this line" (D-60),
//                  named styles (CU-07)
//   several      – make linked copies of each, branch / redwork / remove branching, batch
//                  appliqués (AP-06), styles

import { useTranslation } from 'react-i18next';
import { GitBranch, Layers, Route, Scissors, Spline, Trash2, Unlink } from 'lucide-react';
import type { FunctionPin, KObject } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Section } from '../components/common/controls';
import { batchAppliques, canBatch } from './applique';
import { branchOf, branchSelection, isRedworkLine, removeBranching, selectUnit } from './branches';
import { LinkIcons } from './icons';
import { createLinks, type LinkType } from './links';
import { LinkSection } from './LinkSection';
import { canMakeMotif, makeMotifFromSelection } from './motifs';
import { removeAllPins, removePin } from './pins';
import { StylesSection } from './StylesSection';
import { badgeColor } from './colors';

export function DecorObjectExtras({ obj }: { obj: KObject }) {
  return (
    <>
      <LinkSection obj={obj} />
      <BranchInfo obj={obj} />
      <PinsSection obj={obj} />
      <MotifFromLine obj={obj} />
      <StylesSection objects={[obj]} />
    </>
  );
}

export function DecorMultiExtras({ objects }: { objects: KObject[] }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const inUnit = objects.some((o) => branchOf(design, o.id));
  const runs = objects.filter(isRedworkLine).length;
  return (
    <>
      <Section title={t('decor.multi.title')}>
        <div className="k-decor-link-make" role="group" aria-label={t('decor.link.make')}>
          {(['mirror', 'wreath', 'array'] as LinkType[]).map((ty) => (
            <button key={ty} type="button" className="k-btn small" title={t(`decor.link.${ty}Hint`)} onClick={() => void createLinks(c, ty)}>
              {LinkIcons[ty]} {t(`decor.link.${ty}`)}
            </button>
          ))}
        </div>
        <div className="k-inline-actions">
          <button type="button" className="k-btn ghost small" onClick={() => void branchSelection(c, false)} title={t('decor.branch.branchHint')}>
            <GitBranch size={14} aria-hidden /> {t('decor.branch.branch')}
          </button>
          <button type="button" className="k-btn ghost small" disabled={!runs} onClick={() => void branchSelection(c, true)} title={t('decor.branch.redworkHint')}>
            <Route size={14} aria-hidden /> {t('decor.branch.redwork')}
          </button>
          {inUnit && (
            <button type="button" className="k-btn ghost small" onClick={() => void removeBranching(c)}>
              <Unlink size={14} aria-hidden /> {t('decor.branch.remove')}
            </button>
          )}
          {canBatch(c, objects) && (
            <button type="button" className="k-btn ghost small" onClick={() => void batchAppliques(c)} title={t('decor.applique.batchHint')}>
              <Layers size={14} aria-hidden /> {t('decor.applique.batch')}
            </button>
          )}
        </div>
      </Section>
      <StylesSection objects={objects} />
    </>
  );
}

function BranchInfo({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const info = branchOf(design, obj.id);
  if (!info) return null;
  const { unit, n } = info;
  return (
    <Section title={t(unit.redwork ? 'decor.branch.redworkTitle' : 'decor.branch.title')}>
      <p className="k-field-hint">
        <span className="k-decor-unit-dot" style={{ background: badgeColor(n - 1) }} aria-hidden /> {t(unit.redwork ? 'decor.branch.inRedwork' : 'decor.branch.inUnit', { n, count: unit.members.length })}
      </p>
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={() => selectUnit(c, unit.id)}>
          {t('decor.branch.selectUnit')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => void removeBranching(c, [obj.id])}>
          <Unlink size={14} aria-hidden /> {t('decor.branch.leave')}
        </button>
      </div>
    </Section>
  );
}

const PIN_ICON: Record<FunctionPin['kind'], React.ReactNode> = {
  trim: <Scissors size={13} aria-hidden />,
  stop: <span className="k-decor-pin-glyph" aria-hidden>▮▮</span>,
  tie_off: <span className="k-decor-pin-glyph" aria-hidden>⌒</span>,
};

function PinsSection({ obj }: { obj: KObject }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const pins = obj.pins ?? [];
  if (!pins.length) return null;
  const fmt = (v: number) => v.toLocaleString(i18n.language, { maximumFractionDigits: 1 });
  return (
    <Section title={t('decor.pin.title')}>
      <ul className="k-decor-pin-list">
        {pins.map((p, i) => (
          <li key={i} className="k-decor-pin-row">
            <span className={`k-decor-pin-kind ${p.kind}`}>{PIN_ICON[p.kind]}</span>
            <span>{t(`decor.pin.kinds.${p.kind}`)}</span>
            <span className="k-muted">
              {fmt(p.at.x)}, {fmt(p.at.y)} {t('units.mm')}
            </span>
            <button type="button" className="k-icon-btn small" aria-label={t('decor.pin.remove', { kind: t(`decor.pin.kinds.${p.kind}`) })} title={t('decor.pin.remove', { kind: t(`decor.pin.kinds.${p.kind}`) })} onClick={() => void removePin(c, obj.id, i)}>
              <Trash2 size={13} />
            </button>
          </li>
        ))}
      </ul>
      {pins.length > 1 && (
        <button type="button" className="k-link-btn" onClick={() => void removeAllPins(c, [obj.id])}>
          {t('decor.pin.removeAll')}
        </button>
      )}
      <p className="k-field-hint">{t('decor.pin.hint')}</p>
    </Section>
  );
}

function MotifFromLine({ obj }: { obj: KObject }) {
  const { t } = useTranslation();
  const c = useController();
  if (!c.engine.motifFromObject || !canMakeMotif(obj)) return null;
  const line = obj.stitch.type === 'run' || obj.stitch.type === 'manual' || obj.stitch.type === 'imported' || obj.stitch.type === 'motif_run';
  if (!line) return null;
  return (
    <div className="k-decor-row">
      <button type="button" className="k-btn ghost small" title={t('decor.motif.makeHint')} onClick={() => void makeMotifFromSelection(c, 'motif')}>
        <Spline size={14} aria-hidden /> {t('decor.motif.make')}
      </button>
      <button type="button" className="k-btn ghost small" title={t('decor.motif.makePatternHint')} onClick={() => void makeMotifFromSelection(c, 'pattern')}>
        {t('decor.motif.makePattern')}
      </button>
    </div>
  );
}
