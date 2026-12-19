// ui-fixes (owner report 2026-10-26): when the selection (or its handles) lies under the function
// panel, offer to pan the view just enough to bring it beside the panel — only on request, the
// view never moves by itself.

import { useTranslation } from 'react-i18next';
import { MoveLeft } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { selectionBox, ROTATE_OFFSET_PX } from '../tools/handles';
import { panBy, worldToScreen } from '../lib/view';
import { languageDir } from '../i18n';

/** Margin kept between the selection's handles and the panel / the canvas edge (screen px). */
const GAP = 24;

/** Horizontal pan (screen px, negative = left) that clears `x0..x1` from a panel `w` px wide on the right (`rtl`: on the left). */
export function nudgeFor(x0: number, x1: number, viewportW: number, w: number, rtl = false): number {
  if (rtl) return -nudgeFor(viewportW - x1, viewportW - x0, viewportW, w) || 0; // D-116: mirror, solve, mirror back
  const free = viewportW - w;
  if (x1 + GAP <= free) return 0;
  if (x1 - x0 + 2 * GAP > free) return Math.round(free / 2 - (x0 + x1) / 2); // too wide: centre it
  return Math.round(free - GAP - x1);
}

export function SelectionUnderPanel({ width }: { width: number }) {
  const { t } = useTranslation();
  const c = useController();
  const dx = useApp((s) => {
    if (s.dragTransform || s.simulator.open) return 0;
    const b = selectionBox(s);
    if (!b) return 0;
    const a = worldToScreen(s.view, s.viewport, b.min);
    const z = worldToScreen(s.view, s.viewport, b.max);
    // handles stick out a little (and the rotate knob above)
    if (z.y + GAP < 0 || a.y - ROTATE_OFFSET_PX > s.viewport.height) return 0;
    return nudgeFor(a.x - 8, z.x + 8, s.viewport.width, width, languageDir(s.language) === 'rtl');
  });
  if (!dx) return null;
  return (
    <div className="k-fn-nudge" role="note">
      <span>{t('layout.fn.underPanel')}</span>
      <button type="button" className="k-btn ghost small" onClick={() => c.setView(panBy(c.store.getState().view, dx, 0))}>
        <MoveLeft size={14} aria-hidden /> {t('layout.fn.moveView')}
      </button>
    </div>
  );
}
