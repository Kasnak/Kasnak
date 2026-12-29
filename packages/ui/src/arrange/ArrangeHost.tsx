// ui-arrange (K1): everything the arrange commands need around the canvas, mounted once by the
// sewing-order panel:
//   - store / window hooks: colour solo (CV-11), "rotate to fit" (HO-04) and knockdown (FS-16)
//     suggestions, image paste (IO-10), Tab / Shift+Tab on the canvas (SE-05), click-order keys;
//   - a layer over the canvas (portal into `.k-canvas-wrap`, pointer-events: none except its
//     controls): click-order badges and bar (SQ-03) and the entered-group chip (AR-08).
// The shaping commands with live preview (offset, divide, simplify, fill hole, step and repeat)
// open in the function panel (ArrangePanels.tsx; ui-fn (arrange/digitize)).

import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../app/context';
import { rectCenter } from '../lib/geometry';
import { worldToScreen } from '../lib/view';
import type { Controller } from '../store/controller';
import { exitGroup, groupById } from './groups';
import { applyClickOrder, cancelClickOrder, undoLastClick } from './order';
import { walkSelection } from './selection';
import { installColorSolo } from './threads';
import { installRotateSuggestion } from './hoop';
import { installImagePaste } from './clipboardImage';
import { addKnockdown, isPileFabric } from './shaping';

function isTyping(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el?.tagName) return false;
  return el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName);
}

/** Suggest a knockdown base when the fabric becomes towel / fleece (FS-16). */
export function installKnockdownSuggestion(c: Controller): () => void {
  return c.store.subscribe((s, prev) => {
    const fabric = s.design?.settings.fabric;
    if (!s.ready || !prev.design || fabric === prev.design.settings.fabric || !isPileFabric(fabric) || !c.engine.geometry) return;
    if (!s.design?.objects.length || s.design.objects.some((o) => o.stitch.type === 'open_fill' && o.stitch.pattern === 'grid')) return;
    c.toast('info', c.t('arr.knockdown.suggest'), { label: c.t('arr.knockdown.add'), run: () => void addKnockdown(c) });
  });
}

/** Keys of the arrange commands that must not go through the action registry. */
export function installArrangeKeys(c: Controller): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || isTyping(e.target)) return;
    const s = c.store.getState();
    if (s.dialog) return;
    const consume = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    // "Sew in click order": Enter applies, Esc cancels, Backspace takes the last click back.
    if (s.arrangeDoc.clickOrder) {
      if (e.key === 'Enter') {
        consume();
        void applyClickOrder(c);
        return;
      }
      if (e.key === 'Escape') {
        consume();
        cancelClickOrder(c);
        return;
      }
      if (e.key === 'Backspace') {
        consume();
        undoLastClick(c);
        return;
      }
    }
    // Tab / Shift+Tab on the canvas walk the sewing order (SE-05). Elsewhere Tab moves focus.
    if (e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey && (e.target as HTMLElement | null)?.classList?.contains('k-canvas')) {
      if (s.simulator.open) return;
      consume();
      walkSelection(c, e.shiftKey ? -1 : 1);
    }
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}

/** Install every store / window hook of the arrange commands (tests call this without React). */
export function installArrange(c: Controller): () => void {
  const off = [installColorSolo(c), installRotateSuggestion(c), installKnockdownSuggestion(c)];
  if (typeof window !== 'undefined') off.push(installImagePaste(c), installArrangeKeys(c));
  return () => off.forEach((f) => f());
}

/** Numbered badges at the clicked objects (subscribes to the view only while the mode is on). */
function ClickOrderBadges({ order }: { order: string[] }) {
  const bounds = useApp((s) => s.bounds);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  // Objects with the same centre (a ring and its text…) get stacked badges, not one on top of the other.
  const placed: { x: number; y: number }[] = [];
  return (
    <div className="k-arr-badges" aria-hidden>
      {order.map((id, i) => {
        const b = bounds[id];
        if (!b) return null;
        const p = worldToScreen(view, viewport, rectCenter(b));
        while (placed.some((q) => Math.abs(q.x - p.x) < 24 && Math.abs(q.y - p.y) < 24)) p.y += 26;
        placed.push(p);
        return (
          <span key={id} className="k-arr-badge" style={{ left: p.x, top: p.y }}>
            {i + 1}
          </span>
        );
      })}
    </div>
  );
}

function ClickOrderLayer() {
  const { t } = useTranslation();
  const c = useController();
  const order = useApp((s) => s.arrangeDoc.clickOrder);
  const hasKeyboard = useApp((s) => s.hasKeyboard);
  if (!order) return null;
  return (
    <>
      <ClickOrderBadges order={order} />
      <div className="k-arr-bar" role="region" aria-label={t('arr.actions.clickOrder')}>
        <span className="k-arr-bar-text" role="status">
          {!hasKeyboard ? t('arr.clickOrder.hint_touch') : order.length ? t('arr.clickOrder.status', { count: order.length }) : t('arr.clickOrder.hint')}
        </span>
        <button type="button" className="k-btn ghost small" disabled={!order.length} onClick={() => undoLastClick(c)} title="⌫">
          {t('arr.clickOrder.undo')}
        </button>
        <button type="button" className="k-btn primary small" disabled={!order.length} onClick={() => void applyClickOrder(c)} title="Enter">
          {t('arr.clickOrder.apply')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => cancelClickOrder(c)} title="Esc">
          {t('common.cancel')}
        </button>
      </div>
    </>
  );
}

function EnteredGroupChip() {
  const { t } = useTranslation();
  const c = useController();
  const name = useApp((s) => {
    const g = s.design && s.arrangeDoc.enteredGroup ? groupById(s.design, s.arrangeDoc.enteredGroup) : undefined;
    return g ? g.name || t('arr.groups.defaultName') : null;
  });
  const clickMode = useApp((s) => !!s.arrangeDoc.clickOrder);
  if (name === null || clickMode) return null;
  return (
    <div className="k-arr-bar k-arr-group-chip" role="status">
      <span className="k-arr-bar-text">{t('arr.groups.inside', { name })}</span>
      <button type="button" className="k-btn ghost small" onClick={() => exitGroup(c)}>
        {t('arr.groups.exit')}
      </button>
    </div>
  );
}

export function ArrangeHost() {
  const c = useController();
  const anchor = useRef<HTMLSpanElement>(null);
  const [host, setHost] = useState<HTMLElement | null>(null);

  useEffect(() => installArrange(c), [c]);

  // The canvas area of this app instance (several apps may share a page in tests).
  useEffect(() => {
    const el = anchor.current?.closest('.kasnak-app')?.querySelector<HTMLElement>('.k-canvas-wrap') ?? null;
    setHost(el);
  }, []);

  return (
    <span ref={anchor} className="k-arr-anchor" hidden>
      {host &&
        createPortal(
          <div className="k-arr-layer">
            <ClickOrderLayer />
            <EnteredGroupChip />
          </div>,
          host,
        )}
    </span>
  );
}
