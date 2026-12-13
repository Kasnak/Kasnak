// MA-15: UI errors outside React (window.onerror, unhandled rejections) go to the crash log; after a
// run that closed unexpectedly a notice offers Report a problem / Show logs (a toast: never blocks).

import type { CrashStatus } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { crashesOf, recordError } from './report';
import { openReportPanel, revealLogs } from './ReportPanel';

export function showCrashNotice(c: Controller, status: CrashStatus): void {
  const id = -Date.now(); // apart from the controller's own (positive) toast ids; no timer: stays until used
  const showLogs = c.root.host.revealPath && status.folder ? [{ label: c.t('crash.notice.showLogs'), run: () => revealLogs(c, status) }] : [];
  c.store.setState((s) => ({
    toasts: [
      ...s.toasts,
      {
        id,
        kind: 'warning' as const,
        message: c.t('crash.notice.text'),
        action: { label: c.t('crash.report.title'), run: () => openReportPanel(c) },
        actions: showLogs,
      },
    ],
  }));
}

export function installCrash(c: Controller): () => void {
  const host = c.root.host;
  const onError = (e: ErrorEvent) => recordError(host, 'UI error', e.error ?? e.message);
  const onRejection = (e: PromiseRejectionEvent) => recordError(host, 'Unhandled rejection', e.reason);
  window.addEventListener('error', onError);
  window.addEventListener('unhandledrejection', onRejection);
  // The notice waits for the app (and the user's language).
  let checked = false;
  const check = () => {
    if (checked || !c.store.getState().ready) return;
    checked = true;
    unsubscribe();
    void crashesOf(host)
      .status()
      .then((s) => {
        if (s.uncleanExit) showCrashNotice(c, s);
      })
      .catch(() => undefined);
  };
  const unsubscribe = c.store.subscribe(check);
  check();
  return () => {
    checked = true;
    unsubscribe();
    window.removeEventListener('error', onError);
    window.removeEventListener('unhandledrejection', onRejection);
  };
}
