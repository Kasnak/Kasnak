// ui-fixes (owner report 2026-10-26): the small bar above the selection where design functions
// start — Mirror · Wreath · Array (linked copies; the active kind pressed), "Linked copy" on a copy,
// Motif (from a line), Envelope; for several objects also Branch, Redwork, Unbranch and Batch
// appliqués. Only what applies to the selection is shown; the bar hides while dragging, during a
// marquee, in the simulator and with other tools.
//
// It follows the selection on pan, zoom and edits by writing a CSS transform on its element from a
// store subscription (no React render, no re-layout per frame): centred above the selection's
// rotate knob, below the selection when there is no room above, never under the function panel.

import { useLayoutEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { GitBranch, Layers, Link2, Rainbow, Route, Spline, Unlink } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import type { AppState } from '../store/store';
import { useApp, useAppShallow, useAppStore, useController } from '../app/context';
import { ROTATE_OFFSET_PX, selectionBox } from '../tools/handles';
import { worldToScreen } from '../lib/view';
import { linkOf } from '../decor/linkGeometry';
import { canLink, createLinks, defaultLinkKind, setLinkKind } from '../decor/links';
import { LinkKindButtons } from '../decor/LinkPanel';
import { canMakeMotifs, isMotifLine, openLinksPanel, openMotifPanel } from '../decor/functions';
import { useDecor } from '../decor/state';
import { branchSelection, isRedworkLine, removeBranching, selectionInUnit } from '../decor/branches';
import { batchAppliques, canBatch } from '../decor/applique';
import { canEnvelope } from '../lettering/envelope';
import { openEnvelopePanel } from '../lettering/EnvelopePanel';
import { useFunctionPanel } from './functionPanel';

/** Gap between the bar and the selection's handles (screen px). */
const GAP = 10;
const EDGE = 8;

/** Where the bar goes for a selection box `a..z` (screen px), or null when it cannot be shown. */
export function barPosition(a: { x: number; y: number }, z: { x: number; y: number }, bar: { w: number; h: number }, view: { width: number; height: number }, rightInset = 0): { x: number; y: number } {
  const right = view.width - rightInset;
  const x = Math.max(EDGE, Math.min(right - bar.w - EDGE, (a.x + z.x) / 2 - bar.w / 2));
  let y = a.y - ROTATE_OFFSET_PX - GAP - bar.h;
  if (y < EDGE) y = z.y + GAP + 6; // no room above: below the selection
  if (y + bar.h > view.height - EDGE) y = EDGE; // no room either: the top edge
  return { x: Math.round(x), y: Math.round(y) };
}

export function SelectionBar() {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const tool = useApp((s) => s.tool);
  const sim = useApp((s) => s.simulator.open);
  const busy = useApp((s) => s.dragTransform !== null || s.toolPreview !== null || s.pointPick !== null);
  const design = useApp((s) => s.design);
  const objects = useAppShallow((s) => (s.design ? s.design.objects.filter((o) => s.selection.includes(o.id)) : []));
  const decorDrag = useDecor((s) => s.drag !== null);
  const inset = useFunctionPanel((s) => (s.current && !s.collapsed ? s.width : 0));
  const ref = useRef<HTMLDivElement>(null);
  const size = useRef({ w: 0, h: 0 });

  const items = barItems(c, design, objects);
  const show = tool === 'select' && !sim && !busy && !decorDrag && objects.length > 0 && items.length > 0;
  const key = items.join(',');

  useLayoutEffect(() => {
    const el = ref.current;
    if (!show || !el) return;
    size.current = { w: el.offsetWidth, h: el.offsetHeight };
    const place = (s: AppState) => {
      const b = selectionBox(s);
      if (!b) {
        el.style.visibility = 'hidden';
        return;
      }
      const p = barPosition(worldToScreen(s.view, s.viewport, b.min), worldToScreen(s.view, s.viewport, b.max), size.current, s.viewport, inset);
      el.style.transform = `translate(${p.x}px, ${p.y}px)`;
      el.style.visibility = '';
    };
    place(store.getState());
    return store.subscribe((s, prev) => {
      if (s.view !== prev.view || s.viewport !== prev.viewport || s.bounds !== prev.bounds || s.selection !== prev.selection) place(s);
    });
  }, [show, store, inset, key, t]);

  if (!show) return null;
  const single = objects.length === 1 ? objects[0] : null;
  const info = single ? linkOf(design, single.id) : null;
  const linkable = objects.filter((o) => canLink(o, design));
  const kinds = new Set(linkable.map((o) => linkOf(design, o.id)?.link.kind.type ?? null));
  const activeKind = kinds.size === 1 ? [...kinds][0] : null;
  const runs = objects.filter(isRedworkLine).length;

  return (
    <div
      ref={ref}
      className="k-selbar"
      role="toolbar"
      aria-label={t('layout.bar.label')}
      style={{ visibility: 'hidden' }}
      onPointerDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        // toolbar keys: ← / → move between the buttons
        if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
        const btns = [...(ref.current?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];
        const i = btns.indexOf(document.activeElement as HTMLButtonElement);
        if (i < 0) return;
        e.preventDefault();
        e.stopPropagation();
        btns[(i + (e.key === 'ArrowRight' ? 1 : btns.length - 1)) % btns.length]?.focus();
      }}
    >
      {items.includes('links') && (
        <LinkKindButtons
          compact
          active={activeKind}
          onActive={() => openLinksPanel(c)}
          onPick={(ty) => {
            if (single && info?.role === 'source') {
              const b = c.store.getState().bounds[single.id] ?? null;
              void setLinkKind(c, info.link.id, defaultLinkKind(ty, b)).then(() => openLinksPanel(c));
            } else void createLinks(c, ty);
          }}
        />
      )}
      {items.includes('copy') && (
        <button type="button" className="k-btn ghost small" title={t('layout.bar.linkedHint')} onClick={() => openLinksPanel(c)}>
          <Link2 size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.linked')}</span>
        </button>
      )}
      {items.includes('motif') && (
        <button type="button" className="k-btn ghost small" title={t('decor.motif.makeHint')} onClick={() => openMotifPanel(c)}>
          <Spline size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.motif')}</span>
        </button>
      )}
      {items.includes('envelope') && (
        <button
          type="button"
          className="k-btn ghost small"
          title={t('layout.bar.envelopeHint')}
          onClick={() => {
            // the envelope's points on the canvas, its shapes in the function panel
            c.setTool('envelope');
            openEnvelopePanel(c);
          }}
        >
          <Rainbow size={14} aria-hidden /> <span className="k-btn-label">{t('layout.bar.envelope')}</span>
        </button>
      )}
      {items.includes('branch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.branch.branchHint')} onClick={() => void branchSelection(c, false)}>
          <GitBranch size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.branch')}</span>
        </button>
      )}
      {items.includes('redwork') && (
        <button type="button" className="k-btn ghost small" disabled={!runs} title={t('decor.branch.redworkHint')} onClick={() => void branchSelection(c, true)}>
          <Route size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.redwork')}</span>
        </button>
      )}
      {items.includes('unbranch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.branch.remove')} onClick={() => void removeBranching(c)}>
          <Unlink size={14} aria-hidden /> <span className="k-btn-label">{t('decor.branch.remove')}</span>
        </button>
      )}
      {items.includes('batch') && (
        <button type="button" className="k-btn ghost small" title={t('decor.applique.batchHint')} onClick={() => void batchAppliques(c)}>
          <Layers size={14} aria-hidden /> <span className="k-btn-label">{t('decor.applique.batch')}</span>
        </button>
      )}
    </div>
  );
}

export type BarItem = 'links' | 'copy' | 'motif' | 'envelope' | 'branch' | 'redwork' | 'unbranch' | 'batch';

/** The buttons the bar shows for a selection. */
export function barItems(c: Parameters<typeof canBatch>[0], design: AppState['design'], objects: KObject[]): BarItem[] {
  const out: BarItem[] = [];
  if (!objects.length) return out;
  const single = objects.length === 1 ? objects[0] : null;
  const info = single ? linkOf(design, single.id) : null;
  if (info?.role === 'copy') out.push('copy');
  else if (objects.some((o) => canLink(o, design))) out.push('links');
  if (single && !single.locked && isMotifLine(single) && canMakeMotifs(c)) out.push('motif');
  if (single && !single.locked && canEnvelope(single)) out.push('envelope');
  if (objects.length > 1) {
    out.push('branch');
    if (objects.some(isRedworkLine)) out.push('redwork');
  }
  if (selectionInUnit(design, objects.map((o) => o.id)) && objects.length > 1) out.push('unbranch');
  if (objects.length > 1 && canBatch(c, objects)) out.push('batch');
  return out;
}
