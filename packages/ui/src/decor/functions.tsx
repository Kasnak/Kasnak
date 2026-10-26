// ui-decor (K5) × ui-fixes (owner report 2026-10-26): the decorative functions that open in the
// function panel (functions/functionPanel.ts):
//   linked copies     – opens after Mirror / Wreath / Array, from the selection bar, and when the
//                       source of a link gets selected (only when no other function is open);
//   motif from a line – "Make motif" / "Make fill pattern" for the selected line;
//   styles            – the style manager (StylesPanel.tsx).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link2, Spline } from 'lucide-react';
import type { KObject, Motif } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { useApp, useController } from '../app/context';
import { functionPanelStore, openFunctionPanel } from '../functions/functionPanel';
import { LinkPanelBody } from './LinkPanel';
import { linkOf } from './linkGeometry';
import { canMakeMotif, makeMotifFromSelection, motifName } from './motifs';
import { MotifPreview } from './MotifPicker';

export const LINKS_FN = 'decor.links';
export const MOTIF_FN = 'decor.motifFromLine';

const hasSelection = (s: AppState) => s.selection.length > 0 && !!s.design?.objects.some((o) => s.selection.includes(o.id));

/** The linked-copies function (follows the selection; closes when nothing is selected). */
export function openLinksPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: LINKS_FN,
    title: (t) => t('decor.link.title'),
    icon: <Link2 size={15} aria-hidden />,
    render: () => <LinkPanelBody />,
    appliesTo: hasSelection,
  });
}

/** Lines a motif can be made from (the selection bar shows the button for these). */
export function isMotifLine(o: KObject): boolean {
  const t = o.stitch.type;
  return canMakeMotif(o) && (t === 'run' || t === 'manual' || t === 'imported' || t === 'motif_run');
}

export function canMakeMotifs(c: Controller): boolean {
  return typeof c.engine.motifFromObject === 'function';
}

export function openMotifPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: MOTIF_FN,
    title: (t) => t('decor.motif.make'),
    icon: <Spline size={15} aria-hidden />,
    render: () => <MotifPanelBody />,
    appliesTo: (s) => s.selection.length === 1,
  });
}

function MotifPanelBody() {
  const { t } = useTranslation();
  const c = useController();
  const obj = useApp((s) => (s.selection.length === 1 ? s.design?.objects.find((o) => o.id === s.selection[0]) : undefined));
  const [made, setMade] = useState<Motif[]>([]);
  const [busy, setBusy] = useState(false);
  const ok = !!obj && canMakeMotif(obj);
  const make = async (kind: 'motif' | 'pattern') => {
    setBusy(true);
    const m = await makeMotifFromSelection(c, kind);
    setBusy(false);
    if (m) setMade((cur) => [m, ...cur.filter((x) => x.id !== m.id)].slice(0, 6));
  };
  return (
    <div className="k-fn-section">
      <p className="k-field-hint">{ok ? t('decor.motif.makeHint') : t('decor.motif.cannotMake')}</p>
      <div className="k-inline-actions">
        <button type="button" className="k-btn small" disabled={!ok || busy} onClick={() => void make('motif')}>
          <Spline size={14} aria-hidden /> {t('decor.motif.makeShort')}
        </button>
        <button type="button" className="k-btn ghost small" disabled={!ok || busy} title={t('decor.motif.makePatternHint')} onClick={() => void make('pattern')}>
          {t('decor.motif.makePattern')}
        </button>
      </div>
      <p className="k-field-hint">{t('decor.motif.makePatternHint')}</p>
      {made.length > 0 && (
        <ul className="k-decor-made" aria-label={t('decor.motif.madeList')}>
          {made.map((m) => (
            <li key={m.id} className="k-decor-design-motif">
              <MotifPreview entry={{ ...m, label: motifName(t, m) }} size={22} />
              <span>{motifName(t, m)}</span>
              <span className="k-muted">{t(m.kind === 'pattern' ? 'decor.design.pattern' : 'decor.design.motif')}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * Selecting the source of a link (one object) shows its linked copies — unless another function
 * is open (it is never replaced by a selection).
 */
export function installLinkAutoOpen(c: Controller): () => void {
  return c.store.subscribe((s, prev) => {
    if (s.selection === prev.selection || s.selection.length !== 1) return;
    if (prev.selection.length === 1 && prev.selection[0] === s.selection[0]) return;
    if (linkOf(s.design, s.selection[0])?.role !== 'source') return;
    if (functionPanelStore(c).getState().current) return;
    openLinksPanel(c);
  });
}
