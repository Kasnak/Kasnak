// Toast notifications (aria-live) and the busy overlay for long operations.

import { useLayoutEffect, useRef, type RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleCheck, Info, LoaderCircle, OctagonAlert, TriangleAlert, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';

/**
 * ui-fn (arrange/digitize), audit: toasts sit at the bottom of the canvas area — above the sewing
 * order strip (whose cards they used to cover) and above the canvas options bar — centred on the
 * canvas. Measured when toasts appear and whenever the canvas area changes size (strip folded,
 * simulator opened, window resized); without a canvas area the stylesheet's place is used.
 */
function usePlaceAboveStrip(ref: RefObject<HTMLDivElement | null>, active: boolean, count: number) {
  useLayoutEffect(() => {
    const el = ref.current;
    const wrap = el?.closest('.kasnak-app')?.querySelector<HTMLElement>('.k-canvas-wrap');
    if (!el || !wrap || !active) return;
    const place = () => {
      const r = wrap.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) {
        el.style.removeProperty('--k-toast-bottom');
        el.style.removeProperty('--k-toast-x');
        return;
      }
      let top = r.bottom;
      const bar = wrap.querySelector<HTMLElement>('.k-tool-options');
      const b = bar?.getBoundingClientRect();
      if (b && b.height > 0 && b.top > r.top + r.height / 2) top = Math.min(top, b.top);
      el.style.setProperty('--k-toast-bottom', `${Math.round(Math.max(8, window.innerHeight - top + 10))}px`);
      el.style.setProperty('--k-toast-x', `${Math.round(r.left + r.width / 2)}px`);
    };
    place();
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(place) : null;
    ro?.observe(wrap);
    window.addEventListener('resize', place);
    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', place);
    };
  }, [ref, active, count]);
}

export function Toasts() {
  const { t } = useTranslation();
  const c = useController();
  const toasts = useApp((s) => s.toasts);
  const ref = useRef<HTMLDivElement>(null);
  usePlaceAboveStrip(ref, toasts.length > 0, toasts.length);
  return (
    <div ref={ref} className="k-toasts" role="status" aria-live="polite">
      {toasts.map((toast) => {
        const Icon = toast.kind === 'error' ? OctagonAlert : toast.kind === 'warning' ? TriangleAlert : toast.kind === 'success' ? CircleCheck : Info;
        return (
          <div key={toast.id} className={`k-toast ${toast.kind}`}>
            <Icon size={16} aria-hidden className={`sev-${toast.kind === 'success' ? 'ok' : toast.kind}`} />
            <span className="k-toast-msg">{toast.message}</span>
            {[toast.action, ...(toast.actions ?? [])].map(
              (action) =>
                action && (
                  <button
                    key={action.label}
                    type="button"
                    className="k-link-btn"
                    onClick={() => {
                      action.run();
                      c.dismissToast(toast.id);
                    }}
                  >
                    {action.label}
                  </button>
                ),
            )}
            <button type="button" className="k-icon-btn small" aria-label={t('common.dismiss')} onClick={() => c.dismissToast(toast.id)}>
              <X size={13} />
            </button>
          </div>
        );
      })}
    </div>
  );
}

export function BusyOverlay() {
  const busy = useApp((s) => s.busy);
  const dialog = useApp((s) => s.dialog);
  if (!busy || dialog) return null;
  return (
    <div className="k-busy" role="alert" aria-busy="true">
      <div className="k-busy-card">
        <LoaderCircle size={20} className="k-spin" aria-hidden />
        <span>{busy}</span>
      </div>
    </div>
  );
}
