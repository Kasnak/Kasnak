// Toast notifications (aria-live) and the busy overlay for long operations.

import { useTranslation } from 'react-i18next';
import { CircleCheck, Info, LoaderCircle, OctagonAlert, TriangleAlert, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';

export function Toasts() {
  const { t } = useTranslation();
  const c = useController();
  const toasts = useApp((s) => s.toasts);
  return (
    <div className="k-toasts" role="status" aria-live="polite">
      {toasts.map((toast) => {
        const Icon = toast.kind === 'error' ? OctagonAlert : toast.kind === 'warning' ? TriangleAlert : toast.kind === 'success' ? CircleCheck : Info;
        return (
          <div key={toast.id} className={`k-toast ${toast.kind}`}>
            <Icon size={16} aria-hidden className={`sev-${toast.kind === 'success' ? 'ok' : toast.kind}`} />
            <span className="k-toast-msg">{toast.message}</span>
            {toast.action && (
              <button
                type="button"
                className="k-link-btn"
                onClick={() => {
                  toast.action!.run();
                  c.dismissToast(toast.id);
                }}
              >
                {toast.action.label}
              </button>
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
